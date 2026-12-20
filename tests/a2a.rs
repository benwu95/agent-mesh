use reqwest::Client;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Output, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir_in};

const TOKEN: &str = "integration-only-secret-shared-between-test-daemons";
const WRONG: &str = "another-integration-only-secret-invalid-for-this-daemon";

struct Node {
    daemon: Child,
    dir: TempDir,
    id: &'static str,
    base: String,
}

impl Drop for Node {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn command(dir: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-mesh"));
    cmd.current_dir(dir.path())
        .env("AGENT_HOME", dir.path().join("state"))
        .env("USERPROFILE", dir.path())
        .env("HOME", dir.path())
        .env_remove("CODEX_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("AGENT_ID");
    cmd
}

impl Node {
    fn start(id: &'static str) -> Self {
        let dir = tempdir_in(if cfg!(windows) {
            std::env::temp_dir()
        } else {
            "/tmp".into()
        })
        .unwrap();
        let daemon = command(&dir)
            .env("AGENT_TOKEN", TOKEN)
            .env("AGENT_PEER_BAD_TOKEN", WRONG)
            .env("AGENT_PEER_TEST_TOKEN", TOKEN)
            .args(["daemon", "--listen", "127.0.0.1:0"])
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut node = Self {
            daemon,
            dir,
            id,
            base: String::new(),
        };
        let mut ready = String::new();
        BufReader::new(node.daemon.stderr.as_mut().unwrap())
            .read_line(&mut ready)
            .unwrap();
        let address = ready
            .trim()
            .strip_prefix("A2A listening at ")
            .unwrap_or_else(|| panic!("daemon startup failed: {ready}"));
        node.base = format!("http://{address}/agents/{id}");
        node.ok(&["register", id]);
        node
    }

    fn run(&self, args: &[&str]) -> Output {
        command(&self.dir)
            .args(["--json", "--as", self.id])
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn pair(&self, peer: &Self) {
        let url = format!("{}/.well-known/agent-card.json", peer.base);
        let add = |token: &str| self.run(&["peer", "add", peer.id, &url, "--token-env", token]);
        let rejected = add("AGENT_PEER_BAD_TOKEN");
        assert!(!rejected.status.success());
        assert!(!String::from_utf8_lossy(&rejected.stderr).contains(WRONG));
        let accepted = add("AGENT_PEER_TEST_TOKEN");
        assert!(
            accepted.status.success(),
            "peer registration failed: {accepted:?}"
        );
        assert!(!self.ok(&["inspect", peer.id]).to_string().contains(TOKEN));
    }

    fn receive(&self, text: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let inbox = self.ok(&["inbox"]);
            if inbox != json!([]) {
                assert_eq!(inbox.as_array().unwrap().len(), 1, "{inbox}");
                assert_eq!(inbox[0]["text"], text);
                return inbox[0]["id"].as_str().unwrap().to_string();
            }
            assert!(
                Instant::now() < deadline,
                "{} did not receive {text:?}: {}",
                self.id,
                self.ok(&["tasks"])
            );
            sleep(Duration::from_millis(100));
        }
    }
}

#[test]
fn two_daemons_exchange_messages_and_cancel_remote_work() {
    let alice = Node::start("alice");
    let bob = Node::start("bob");
    alice.pair(&bob);
    bob.pair(&alice);

    for (from, to, op, text, answer) in [
        (&alice, &bob, "delegate", "hello", "reviewed"),
        (&bob, &alice, "send", "問題", "答覆"),
    ] {
        let task = from.ok(&[op, to.id, text]);
        let id = task["id"].as_str().unwrap();
        let incoming = to.receive(text);
        assert_eq!(to.ok(&["whoami"])["mesh_tasks"][0]["summary"], text);
        to.ok(&["reply", &incoming, answer]);
        assert_eq!(to.ok(&["whoami"])["mesh_tasks"], json!([]));
        let reply_id = from.receive(answer);
        let replies = from.ok(&["replies", id]);
        assert_eq!(replies[0]["id"], reply_id);
        assert_eq!(replies[0]["text"], answer);
        let status = from.ok(&["status", id]);
        assert_eq!(status["state"], "completed");
        assert_eq!(status["result"], answer);
    }

    let task = alice.ok(&["delegate", "bob", "cancel me"]);
    let id = task["id"].as_str().unwrap();
    let incoming = bob.receive("cancel me");
    alice.ok(&["cancel", id]);
    assert_eq!(alice.ok(&["status", id])["state"], "canceled");
    assert_eq!(bob.ok(&["status", &incoming])["state"], "canceled");
    assert!(!bob.run(&["reply", &incoming, "too late"]).status.success());
    alice.ok(&["delegate", "bob", "last"]);
    let last = bob.receive("last");
    assert!(!bob.run(&["unregister"]).status.success());
    bob.ok(&["reply", &last, "signing off"]);
    bob.ok(&["unregister"]);
    alice.receive("signing off");
}

#[tokio::test]
async fn json_rpc_checks_credentials_version_and_message_idempotency() {
    let node = Node::start("bob");
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let request = |id: u32| {
        client.post(format!("{}/a2a", node.base)).json(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "SendMessage",
            "params": {
                "configuration": {"returnImmediately": true},
                "message": {
                    "messageId": "same-id",
                    "role": "ROLE_USER",
                    "parts": [{"text": "one message"}]
                }
            }
        }))
    };
    let rejected = request(1)
        .bearer_auth(WRONG)
        .header("A2A-Version", "1.0")
        .send()
        .await
        .unwrap();
    assert!(matches!(rejected.status().as_u16(), 401 | 403));
    let invalid: Value = request(2)
        .bearer_auth(TOKEN)
        .header("A2A-Version", "0.3")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(invalid["error"]["code"], -32009);
    assert_eq!(node.ok(&["inbox"]), json!([]));

    let mut task_ids = vec![];
    for id in [3, 4] {
        let reply: Value = request(id)
            .bearer_auth(TOKEN)
            .header("A2A-Version", "1.0")
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(reply["jsonrpc"], "2.0");
        assert_eq!(reply["id"], id);
        let task = &reply["result"]["task"];
        assert_eq!(task["status"]["state"], "TASK_STATE_SUBMITTED");
        assert!(task["contextId"].is_string());
        task_ids.push(task["id"].as_str().unwrap().to_string());
    }
    assert_eq!(task_ids[0], task_ids[1]);
    let message = node.receive("one message");
    node.ok(&["reply", &message, "finished"]);
    let replay: Value = request(5)
        .bearer_auth(TOKEN)
        .header("A2A-Version", "1.0")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let task = &replay["result"]["task"];
    assert_eq!(task["id"], task_ids[0]);
    assert_eq!(task["status"]["state"], "TASK_STATE_COMPLETED");
    assert_eq!(task["artifacts"][0]["parts"][0]["text"], "finished");
    assert_eq!(node.ok(&["inbox"]), json!([]));
    assert_eq!(node.ok(&["tasks"]).as_array().unwrap().len(), 1);
}

#[test]
fn four_daemons_exchange_tasks_in_all_twelve_directions() {
    let nodes = ["claude", "codex", "agy", "copilot"].map(Node::start);
    for src in &nodes {
        for dst in nodes.iter().filter(|d| d.id != src.id) {
            src.pair(dst);
            src.ok(&["delegate", dst.id, &format!("from {}", src.id)]);
        }
    }
    // Read every request batch before any reply can enter another inbox.
    let requests = nodes.each_ref().map(|dst| dst.ok(&["inbox"]));
    for (dst, inbox) in nodes.iter().zip(requests) {
        let messages = inbox.as_array().unwrap();
        assert_eq!(messages.len(), 3);
        for m in messages {
            dst.ok(&[
                "reply",
                m["id"].as_str().unwrap(),
                &format!("{} received {}", dst.id, m["text"].as_str().unwrap()),
            ]);
        }
    }
    for src in &nodes {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let tasks = src.ok(&["tasks"]);
            let out: Vec<_> = tasks
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| t["route"] == "out")
                .collect();
            assert_eq!(out.len(), 3);
            if out.iter().all(|t| t["state"] == "completed") {
                for t in out {
                    assert_eq!(
                        t["result"],
                        format!("{} received from {}", t["to"].as_str().unwrap(), src.id)
                    );
                }
                assert_eq!(src.ok(&["inbox"]).as_array().unwrap().len(), 3);
                break;
            }
            assert!(Instant::now() < deadline, "{tasks}");
            sleep(Duration::from_millis(50));
        }
    }
}

#[tokio::test]
async fn blocking_send_waits_for_a_reply_and_preserves_context() {
    let node = Node::start("worker");
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap();
    let request = client
        .post(format!("{}/a2a", node.base))
        .bearer_auth(TOKEN)
        .header("A2A-Version", "1.0")
        .json(&json!({
            "jsonrpc":"2.0","id":"blocking","method":"SendMessage","params":{
                "message":{"messageId":"first","contextId":"existing","role":"ROLE_USER",
                    "parts":[{"text":"one"},{"text":"two"}]}
            }
        }));
    let response = tokio::spawn(request.send());
    let handler = tokio::task::spawn_blocking(move || {
        let id = node.receive("one\ntwo");
        node.ok(&["reply", &id, "done"]);
        (node, id)
    });
    let (_node, id) = handler.await.unwrap();
    let result: Value = response.await.unwrap().unwrap().json().await.unwrap();
    let task = &result["result"]["task"];
    assert_eq!(task["id"], id);
    assert_eq!(task["contextId"], "existing");
    assert_eq!(task["status"]["state"], "TASK_STATE_COMPLETED");
    assert_eq!(task["artifacts"][0]["parts"][0]["text"], "done");
}

#[tokio::test]
async fn sdk_rejects_unsupported_operations_without_creating_work() {
    let node = Node::start("worker");
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    for (method, params, code) in [
        ("ListTasks", json!({}), -32004),
        ("GetTask", json!({"id":"missing"}), -32001),
        ("CancelTask", json!({"id":"missing"}), -32001),
        (
            "SendMessage",
            json!({"configuration":{"returnImmediately":true},
            "message":{"messageId":"file","role":"ROLE_USER","parts":[{"url":"https://example.org/file"}]}}),
            -32005,
        ),
    ] {
        let response: Value = client
            .post(format!("{}/a2a", node.base))
            .bearer_auth(TOKEN)
            .header("A2A-Version", "1.0")
            .json(&json!({
                "jsonrpc":"2.0","id":1,"method":method,"params":params
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(response["error"]["code"], code, "{method}: {response}");
    }
    assert_eq!(node.ok(&["inbox"]), json!([]));
}

#[tokio::test]
async fn local_skill_discovery_is_private_to_the_mesh() {
    let node = Node::start("worker");
    let folder = node.dir.path().join(".agents/skills/private");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("SKILL.md"), "---\nname: internal-skill\n---").unwrap();
    node.ok(&["register", "other", "--skill", "published"]);
    assert_eq!(
        node.ok(&["list", "--skill", "internal-skill"])[0]["id"],
        "other"
    );
    let url = format!(
        "{}/.well-known/agent-card.json",
        node.base.replace("/worker", "/other")
    );
    let card = Client::new()
        .get(url)
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(card.contains("published"));
    assert!(!card.contains("internal-skill"));
}
