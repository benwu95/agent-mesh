use crate::{cli, store::field, wake::Providers};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, Write},
    path::Path,
    time::Duration,
};
use tokio::time::{sleep, timeout};

pub(crate) async fn rpc(home: &Path, req: Value, start: bool) -> Result<Value> {
    let mut payload = serde_json::to_vec(&req)?;
    payload.push(b'\n');
    timeout(Duration::from_secs(5), cli::call(home, &payload, start)).await?
}

pub(crate) fn notification(id: &str) -> String {
    format!(
        "Agent Mesh inbox updated. {}",
        crate::wake::inbox_instructions(id)
    )
}

fn same_host(bound: &Value, host: Option<&(u32, String)>) -> bool {
    host.is_some_and(|(pid, token)| {
        *pid != 0 && !token.is_empty() && bound["host_pid"] == *pid && bound["host_start"] == *token
    })
}

fn wait_instruction(id: &str) -> String {
    format!(
        "Before finishing, start this command once as a background task and leave it running: agent-mesh wait --as {id}\nDo not poll the task, start duplicates or retry a denied request. When it reports mail, follow its inbox instructions."
    )
}

fn can_rearm(input: &Value) -> bool {
    input["fullyIdle"] == true
        && input["continuationActive"] == false
        && input["terminationReason"] == "NO_TOOL_CALL"
}

async fn claude_binding(
    home: &Path,
    id: &str,
    host: Option<&(u32, String)>,
    start: bool,
) -> Option<Value> {
    let bound = rpc(
        home,
        json!({"op":"inspect","id":id,"hook_binding":true}),
        start,
    )
    .await
    .ok()?;
    let workspace = bound["workspace"].as_str()?;
    // cwd follows cd, and Desktop can report the main checkout instead of its worktree.
    if !same_host(&bound, host) {
        let project = env::var("CLAUDE_PROJECT_DIR").ok()?;
        let path = Path::new(&project);
        if !path.is_absolute() || path.canonicalize().ok()? != Path::new(workspace) {
            return None;
        }
    }
    // Older daemons return the full profile for inspect.
    Some(crate::store::binding_evidence(&bound))
}

pub async fn run(home: &Path, provider: &str, event: &str, start: bool) -> Result<()> {
    ensure!(
        matches!(provider, "claude" | "codex" | "agy")
            && matches!(event, "start" | "prompt" | "tool" | "stop" | "end"),
        "invalid hook"
    );
    if env::var_os("AGENT_ID").is_some()
        || env::var_os("AGENT_MESH_WAKE").is_some()
        || !Providers::load(home)?.auto_register()
    {
        println!("{{}}");
        return Ok(());
    }
    let input: Value = serde_json::from_reader(io::stdin().lock())?;
    let agy = provider == "agy";
    let session = field(&input, if agy { "conversationId" } else { "session_id" })?;
    if input["rootConversationId"]
        .as_str()
        .is_some_and(|s| s != session)
        || input["agent_id"].is_string()
    {
        println!("{{}}");
        return Ok(());
    }
    let id = format!("{provider}-{session}");
    if matches!(event, "tool" | "stop" | "end") {
        let request = if event == "end" {
            json!({"op":"leave","agent":id})
        } else if event == "tool" {
            let name = if agy {
                &input["toolCall"]["name"]
            } else {
                &input["tool_name"]
            };
            let tool = name.as_str().filter(|s| {
                !s.is_empty()
                    && s.len() <= 128
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
            });
            json!({"op":"heartbeat","agent":id,"activity":"working","tool":tool})
        } else {
            json!({"op":"heartbeat","agent":id,"activity":"idle"})
        };
        let result = timeout(
            Duration::from_secs(1),
            rpc(home, request, start && event == "end"),
        )
        .await;
        if agy
            && event == "stop"
            && can_rearm(&input)
            && let Ok(Ok(bound)) = result
            && bound["id"] == id
            && bound["request_wait"] == true
            && same_host(&bound, crate::processes::host_identity(provider).as_ref())
        {
            println!(
                "{}",
                json!({"decision":"continue","reason":wait_instruction(&id)})
            );
            return Ok(());
        }
        println!("{{}}");
        return Ok(());
    }
    let cwd = field(&input, "cwd").or_else(|_| {
        input["workspacePaths"][0]
            .as_str()
            .context("missing workspace")
    })?;
    ensure!(Path::new(cwd).is_absolute(), "expected absolute workspace");
    let host = crate::processes::host_identity(provider);
    let binding = if provider == "claude" && (event == "prompt" || input["source"] == "compact") {
        claude_binding(home, &id, host.as_ref(), start).await
    } else {
        None
    };
    let workspace = binding
        .as_ref()
        .and_then(|b| b["workspace"].as_str())
        .unwrap_or(cwd);
    let activity = if event == "start" { "idle" } else { "working" };
    let (pid, token) = host.as_ref().map(|(pid, start)| (*pid, start)).unzip();
    let joined = rpc(
        home,
        json!({"op":"join","provider":provider,"session":session,
        "workspace":workspace,"expected_binding":binding,"automatic":true,"notify_on_join":true,"host_pid":pid,"host_start":token,
        "discovered_skills":crate::skills::discover(provider,workspace),"activity":activity}),
        start,
    )
    .await?;
    let pending = match joined["pending_on_join"].as_bool() {
        Some(pending) => pending,
        None => {
            rpc(home, json!({"op":"notice","agent":id}), false).await?["count"]
                .as_u64()
                .unwrap_or(0)
                > 0
        }
    };
    let mut text = String::new();
    if event == "start" || provider == "codex" || pending {
        let fallback = if cfg!(windows) {
            r#"& "$env:LOCALAPPDATA\Programs\agent-mesh\agent-mesh.exe" in PowerShell"#
        } else {
            "~/.local/bin/agent-mesh"
        };
        text = format!(
            "Your Agent Mesh identity is {id}. Use agent-mesh --as {id} for every mesh command, including list, inbox and reply. If unavailable on PATH use {fallback}. For requests to ask or discuss with another repo’s agent, use the agent-communication skill and --repo with the requested provider if specified."
        );
    }
    if pending {
        text.push(' ');
        text.push_str(&notification(&id));
    }
    if agy && joined["request_wait"] == true && same_host(&joined, host.as_ref()) {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&wait_instruction(&id));
    }
    let output = if text.is_empty() {
        json!({})
    } else if agy {
        json!({"injectSteps":[{"systemMessage":{"systemMessage":text}}]})
    } else {
        let name = if event == "start" {
            "SessionStart"
        } else {
            "UserPromptSubmit"
        };
        json!({"hookSpecificOutput":{"hookEventName":name,"additionalContext":text}})
    };
    ensure!(joined["id"] == id, "unexpected session binding");
    println!("{output}");
    Ok(())
}

pub async fn monitor(home: &Path) -> Result<()> {
    let Ok(session) = env::var("CLAUDE_CODE_SESSION_ID") else {
        return Ok(());
    };
    if session.is_empty()
        || env::var_os("AGENT_ID").is_some()
        || env::var_os("AGENT_MESH_WAKE").is_some()
    {
        return Ok(());
    }
    let id = format!("claude-{session}");
    let mut attached = false;
    for attempt in 0.. {
        let result = rpc(
            home,
            json!({"op":"notice","agent":id,"monitor":true}),
            false,
        )
        .await;
        match result {
            Ok(status) => {
                if status["disabled"] == true {
                    break;
                }
                attached = true;
                if status["count"].as_u64().unwrap_or(0) > 0 {
                    println!("{}", notification(&id));
                    io::stdout().flush()?;
                }
                let seconds = status["heartbeat_interval"].as_u64().unwrap_or(30).min(2);
                sleep(Duration::from_secs(seconds)).await;
            }
            Err(_) if !attached && attempt < 30 => sleep(Duration::from_millis(250)).await,
            Err(_) => break,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_stop_only_continues_a_normal_first_idle_stop() {
        let normal =
            json!({"fullyIdle":true,"continuationActive":false,"terminationReason":"NO_TOOL_CALL"});
        assert!(can_rearm(&normal));
        for (key, value) in [
            ("fullyIdle", json!(false)),
            ("continuationActive", json!(true)),
            ("terminationReason", json!("USER_CANCELED")),
            ("terminationReason", json!("ERROR")),
        ] {
            let mut input = normal.clone();
            input[key] = value;
            assert!(!can_rearm(&input));
            input.as_object_mut().unwrap().remove(key);
            assert!(!can_rearm(&input));
        }
    }

    #[test]
    fn passive_notification_checks_delegation_before_reply() {
        let text = notification("worker");
        assert_eq!(
            text.strip_prefix("Agent Mesh inbox updated. ").unwrap(),
            crate::wake::inbox_instructions("worker")
        );
        let (before, after) = text.split_once("For a delegate").unwrap();
        assert!(before.contains("agent-mesh --as worker --json inbox"));
        assert!(after.contains("agent-mesh --as worker --json status MESSAGE_ID"));
        assert!(after.contains("agent-communication") && after.contains("Never reply to a reply"));
        assert!(!text.contains("{agent_id}"));
    }

    #[test]
    fn claude_host_requires_a_matching_process_lifetime() {
        let bound = json!({"host_pid":42,"host_start":"first"});
        assert!(same_host(&bound, Some(&(42, "first".into()))));
        assert!(!same_host(&bound, None));
        assert!(!same_host(&bound, Some(&(42, "second".into()))));
        assert!(!same_host(&bound, Some(&(43, "first".into()))));
        let empty = json!({"host_pid":0,"host_start":""});
        assert!(!same_host(&empty, Some(&(0, String::new()))));
    }
}
