use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout},
    time::timeout,
};

const MAX_FRAME: usize = 1024 * 1024;
const MAX_ANSWER: usize = 65536;

pub(super) struct Acp {
    child: Child,
    reader: BufReader<ChildStdout>,
    writer: ChildStdin,
    session: String,
    sequence: u64,
}

impl Acp {
    pub(super) async fn new(
        provider: &str,
        home: &Path,
        workspace: &Path,
        id: &str,
    ) -> Result<Self> {
        let cwd = workspace.to_str().context("non-UTF-8 workspace")?;
        let mut cmd = super::command(provider, home, workspace, id)?;
        if provider == "copilot" {
            cmd.args(["--acp", "--stdio"]);
        } else {
            cmd.arg("acp");
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("could not start {provider} ACP server"))?;
        let mut reader = BufReader::new(child.stdout.take().context("missing ACP stdout")?);
        let mut writer = child.stdin.take().context("missing ACP stdin")?;
        let session = timeout(Duration::from_secs(30), async {
            let (init, _) = request(
                &mut reader,
                &mut writer,
                1,
                "initialize",
                json!({"protocolVersion":1,"clientCapabilities":{}}),
            )
            .await?;
            ensure!(
                init["protocolVersion"] == 1,
                "ACP protocol version 1 required"
            );
            let (created, _) = request(
                &mut reader,
                &mut writer,
                2,
                "session/new",
                json!({"cwd":cwd, "mcpServers":[]}),
            )
            .await?;
            Ok::<_, anyhow::Error>(
                created["sessionId"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty() && s.len() <= 4096)
                    .context("missing or invalid ACP session ID")?
                    .to_owned(),
            )
        })
        .await
        .context("ACP startup timed out")??;
        Ok(Self {
            child,
            reader,
            writer,
            session,
            sequence: 2,
        })
    }

    pub(super) fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    pub(super) async fn exited(&mut self) -> Result<()> {
        let status = self.child.wait().await?;
        bail!("ACP server exited with {status}")
    }

    pub(super) async fn prompt(&mut self, text: &str) -> Result<String> {
        self.sequence += 1;
        let (result, answer) = request(
            &mut self.reader,
            &mut self.writer,
            self.sequence,
            "session/prompt",
            json!({"sessionId":self.session, "prompt":[{"type":"text","text":text}]}),
        )
        .await?;
        ensure!(result["stopReason"] == "end_turn", "ACP turn interrupted");
        ensure!(!answer.trim().is_empty(), "ACP returned no text");
        Ok(answer)
    }
}

async fn send(writer: &mut (impl AsyncWrite + Unpin), value: Value) -> Result<()> {
    let mut bytes = serde_json::to_vec(&value)?;
    bytes.push(b'\n');
    ensure!(bytes.len() <= MAX_FRAME, "outgoing ACP frame exceeds 1 MiB");
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

async fn request(
    reader: &mut (impl AsyncBufRead + Unpin),
    writer: &mut (impl AsyncWrite + Unpin),
    sequence: u64,
    method: &str,
    params: Value,
) -> Result<(Value, String)> {
    send(
        writer,
        json!({"jsonrpc":"2.0","id":sequence,"method":method,"params":params}),
    )
    .await?;
    let mut answer = String::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        reader
            .take(MAX_FRAME as u64 + 1)
            .read_until(b'\n', &mut line)
            .await?;
        ensure!(!line.is_empty(), "ACP server closed stdout");
        ensure!(
            line.len() <= MAX_FRAME && line.ends_with(b"\n"),
            "invalid or oversized ACP frame"
        );
        let mut msg: Value = serde_json::from_slice(&line).context("invalid ACP JSON")?;
        ensure!(msg["jsonrpc"] == "2.0", "expected ACP JSON-RPC 2.0");
        if let Some(event) = msg["method"].as_str() {
            if let Some(id) = msg.get("id") {
                ensure!(id.is_string() || id.is_number(), "invalid ACP request id");
                let response = if event == "session/request_permission" {
                    eprintln!(
                        "ACP permission request cancelled. Use the native CLI for actions requiring approval."
                    );
                    json!({"jsonrpc":"2.0","id":id,"result":{"outcome":{"outcome":"cancelled"}}})
                } else {
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}})
                };
                send(writer, response).await?;
            } else if event == "session/update"
                && method == "session/prompt"
                && msg["params"]["sessionId"] == params["sessionId"]
            {
                let update = &msg["params"]["update"];
                if update["sessionUpdate"] == "agent_message_chunk"
                    && update["content"]["type"] == "text"
                {
                    let chunk = update["content"]["text"]
                        .as_str()
                        .context("invalid ACP message chunk")?;
                    ensure!(
                        answer.len() + chunk.len() <= MAX_ANSWER,
                        "ACP response exceeds 65536 bytes"
                    );
                    answer.push_str(chunk);
                }
            }
            continue;
        }
        ensure!(msg["id"] == sequence, "unexpected ACP response id");
        if let Some(error) = msg.get("error") {
            if error["code"] == -32000 {
                bail!("ACP authentication required. Run the native CLI to sign in and retry.");
            }
            let code = error["code"].as_i64().context("invalid ACP error code")?;
            bail!("ACP {method} failed (code {code})");
        }
        ensure!(msg["result"].is_object(), "missing ACP result");
        return Ok((msg["result"].take(), answer));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_current_session_answer_is_collected_and_permissions_are_cancelled() {
        let transcript = concat!(
            r#"{"jsonrpc":"2.0","id":"req","method":"session/request_permission","params":{"sessionId":"s"}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"other","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"ignore"}}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"ignore"}}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"yes"}}}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":1,"result":{"stopReason":"end_turn"}}"#,
            "\n",
        );
        let mut input = transcript.as_bytes();
        let mut output = Vec::new();
        let (_, text) = request(
            &mut input,
            &mut output,
            1,
            "session/prompt",
            json!({"sessionId":"s"}),
        )
        .await
        .unwrap();
        assert_eq!(text, "yes");
        let frames = String::from_utf8(output).unwrap();
        let response: Value = serde_json::from_str(frames.lines().nth(1).unwrap()).unwrap();
        assert_eq!(response["id"], "req");
        assert_eq!(response["result"]["outcome"]["outcome"], "cancelled");
    }

    #[tokio::test]
    async fn rejects_unmatched_responses_large_frames_and_private_error_details() {
        for (line, expected) in [
            (
                r#"{"jsonrpc":"2.0","id":2,"result":{}}"#.to_owned(),
                "response id",
            ),
            (
                r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"secret"}}"#.to_owned(),
                "sign in",
            ),
            ("x".repeat(MAX_FRAME + 1), "frame"),
        ] {
            let err = request(
                &mut format!("{line}\n").as_bytes(),
                &mut Vec::new(),
                1,
                "session/new",
                json!({}),
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains(expected), "{err}");
            assert!(!err.to_string().contains("secret"));
        }
    }
}
