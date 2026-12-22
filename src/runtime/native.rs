use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{path::Path, process::Stdio};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};
use uuid::Uuid;

const MAX_OUTPUT: u64 = 8 * 1024 * 1024;

pub(super) struct Native {
    command: Command,
    claude: bool,
    session: Option<Uuid>,
    persistent: bool,
}

impl Native {
    pub(super) fn new(provider: &str, home: &Path, workspace: &Path, id: &str) -> Result<Self> {
        Self::configured(provider, super::command(provider, home, workspace, id)?)
    }

    fn configured(provider: &str, mut command: Command) -> Result<Self> {
        match provider {
            "claude" => command.args([
                "-p",
                "--output-format",
                "json",
                "--restricted",
                "--strict-mcp-config",
                "--permission-mode",
                "dontAsk",
                "--tools",
                "Read,Glob,Grep",
            ]),
            "codex" => command.args([
                "-a",
                "never",
                "exec",
                "--sandbox",
                "read-only",
                "--ignore-user-config",
                // --no-subagents rejects resume, and v2 overrides agents.enabled.
                "-c",
                "agents.enabled=false",
                "--disable",
                "multi_agent_v2",
                "--disable",
                "hooks",
                "--disable",
                "plugins",
                "--json",
            ]),
            _ => bail!("unsupported native provider"),
        };
        Ok(Self::with_pipes(provider, command, true))
    }

    pub(super) fn one_shot(provider: &str, mut command: Command) -> Self {
        super::access::configure_write(&mut command, provider);
        Self::with_pipes(provider, command, false)
    }

    fn with_pipes(provider: &str, mut command: Command, persistent: bool) -> Self {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        Self {
            command,
            claude: provider == "claude",
            session: None,
            persistent,
        }
    }

    pub(super) async fn prompt(&mut self, text: &str) -> Result<String> {
        let mut child = self.command.spawn().context("start native agent")?;
        let mut input = child.stdin.take().context("missing agent stdin")?;
        let stdout = child.stdout.take().context("missing agent stdout")?;
        let mut output = Vec::new();
        let mut limited = stdout.take(MAX_OUTPUT + 1);
        let (_, size) = tokio::try_join!(
            async move { input.write_all(text.as_bytes()).await },
            limited.read_to_end(&mut output),
        )?;
        ensure!(
            size as u64 <= MAX_OUTPUT,
            "native agent exceeded output limit"
        );
        let status = child.wait().await?;
        ensure!(status.success(), "native agent exited with {status}");
        let (session, answer) = if self.claude {
            claude_result(&output)?
        } else {
            codex_result(&output)?
        };
        if let Some(previous) = self.session {
            ensure!(previous == session, "agent resumed a different session");
        } else if self.persistent {
            self.session = Some(session);
            self.command
                .arg(if self.claude { "--resume" } else { "resume" })
                .arg(session.to_string());
        }
        ensure!(!answer.trim().is_empty(), "empty agent response");
        Ok(answer)
    }
}

fn claude_result(bytes: &[u8]) -> Result<(Uuid, String)> {
    let response: Value = serde_json::from_slice(bytes)?;
    ensure!(
        response["type"] == "result"
            && response["subtype"] == "success"
            && response["is_error"] == false,
        "Claude turn failed"
    );
    Ok((
        response["session_id"]
            .as_str()
            .context("missing Claude session")?
            .parse()?,
        response["result"]
            .as_str()
            .context("missing Claude result")?
            .to_owned(),
    ))
}

fn codex_result(bytes: &[u8]) -> Result<(Uuid, String)> {
    let mut session = None;
    let mut answer = None;
    for event in serde_json::Deserializer::from_slice(bytes).into_iter::<Value>() {
        let event = event?;
        match event["type"].as_str() {
            Some("thread.started") => {
                session = event["thread_id"].as_str().map(str::parse).transpose()?;
            }
            Some("item.completed") if event["item"]["type"] == "agent_message" => {
                answer = event["item"]["text"].as_str().map(str::to_owned);
            }
            Some("turn.failed") => bail!("Codex turn failed"),
            Some("turn.completed") => {
                return Ok((
                    session.context("missing Codex thread")?,
                    answer.context("missing Codex response")?,
                ));
            }
            _ => {}
        }
    }
    bail!("incomplete Codex turn")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn adapters_use_stdin_and_resume_only_their_own_thread() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let tmp = tempfile::tempdir().unwrap();
        let script = tmp.path().join("test provider");
        fs::write(
            &script,
            r#"#!/bin/sh
set -eu
id=38a4bfdb-06e4-4fd9-98a2-94689645ec5a
input=$(cat)
case "$input" in
    first) case " $* " in *resume*) exit 1;; esac ;;
    "second --trust") case " $* " in *" resume $id "*|*" --resume $id "*) ;; *) exit 2;; esac ;;
    oversized) dd if=/dev/zero bs=65536 count=129 2>/dev/null; exit 0 ;;
    *) exit 3 ;;
esac
case " $* " in
    *" --trust "*) exit 4 ;;
    *" --no-subagents "*" resume "*) exit 1 ;;
    *" --restricted "*" --tools Read,Glob,Grep "*|*" --no-session-persistence "*)
        echo "{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"$input\",\"session_id\":\"$id\"}" ;;
    *" --sandbox read-only "*" --json "*|*" --ephemeral "*)
        case " $* " in
            *" --sandbox read-only "*) printf '%s\n' "$@" > "$input.args" ;;
        esac
        echo "{\"type\":\"thread.started\",\"thread_id\":\"$id\"}"
        echo '{"type":"item.completed","item":{"type":"agent_message","text":"draft"}}'
        echo "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"$input\"}}"
        echo '{"type":"turn.completed"}' ;;
    *) exit 5 ;;
esac
"#,
        ).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        for provider in ["claude", "codex"] {
            let mut ephemeral = Native::one_shot(provider, Command::new(&script));
            assert_eq!(ephemeral.prompt("first").await.unwrap(), "first");
            assert!(ephemeral.session.is_none());
            assert!(
                !ephemeral
                    .command
                    .as_std()
                    .get_args()
                    .any(|a| a.to_string_lossy().contains("resume"))
            );
            let mut cmd = Command::new(&script);
            cmd.kill_on_drop(true)
                .current_dir(tmp.path())
                .env_clear()
                .env("PATH", "/usr/bin:/bin");
            let mut native = Native::configured(provider, cmd).unwrap();
            for text in ["first", "second --trust"] {
                assert_eq!(native.prompt(text).await.unwrap(), text);
            }
            if provider == "codex" {
                let mut expected = vec![
                    "-a",
                    "never",
                    "exec",
                    "--sandbox",
                    "read-only",
                    "--ignore-user-config",
                    "-c",
                    "agents.enabled=false",
                    "--disable",
                    "multi_agent_v2",
                    "--disable",
                    "hooks",
                    "--disable",
                    "plugins",
                    "--json",
                ];
                let first = fs::read_to_string(tmp.path().join("first.args")).unwrap();
                assert_eq!(first.lines().collect::<Vec<_>>(), expected);
                expected.extend(["resume", "38a4bfdb-06e4-4fd9-98a2-94689645ec5a"]);
                let second = fs::read_to_string(tmp.path().join("second --trust.args")).unwrap();
                assert_eq!(second.lines().collect::<Vec<_>>(), expected);
            }
            native.session = Some(Uuid::nil());
            assert!(
                native
                    .prompt("second --trust")
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains("different session")
            );
            let error = native.prompt("oversized").await.unwrap_err();
            assert!(error.to_string().contains("output limit"));
        }
    }

    #[test]
    fn incomplete_or_failed_turns_never_produce_an_answer() {
        let start =
            r#"{"type":"thread.started","thread_id":"38a4bfdb-06e4-4fd9-98a2-94689645ec5a"}"#;
        let draft = r#"{"type":"item.completed","item":{"type":"agent_message","text":"draft"}}"#;
        for end in ["", r#"{"type":"turn.failed"}"#] {
            assert!(codex_result(format!("{start}\n{draft}\n{end}").as_bytes()).is_err());
        }
        assert!(claude_result(br#"{"type":"result","is_error":true,"session_id":"38a4bfdb-06e4-4fd9-98a2-94689645ec5a","result":"denied"}"#).is_err());
    }
}
