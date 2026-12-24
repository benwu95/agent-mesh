#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir_in};

struct Runtime {
    root: TempDir,
    daemon: Child,
    host: Option<Child>,
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(child) = &mut self.host {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn cli(dir: &TempDir) -> Command {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_agent-mesh"));
    cli.current_dir(dir.path())
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
        .arg("--json");
    cli
}

fn wait_for(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < end, "runtime timeout");
        sleep(Duration::from_millis(40));
    }
}

impl Runtime {
    fn new() -> Self {
        let root = tempdir_in("/tmp").unwrap();
        fs::create_dir_all(root.path().join("api/.git")).unwrap();
        let daemon = cli(&root).arg("daemon").spawn().unwrap();
        let runtime = Self {
            root,
            daemon,
            host: None,
        };
        wait_for(|| {
            cli(&runtime.root)
                .args(["--no-start", "list"])
                .output()
                .unwrap()
                .status
                .success()
        });
        runtime
    }
    fn run(&self, args: &[&str]) -> Value {
        let out = cli(&self.root).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn launch(&mut self, provider: &str, script: &str) {
        let program = self.root.path().join(provider);
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        self.host = Some(
            cli(&self.root)
                .current_dir(self.root.path().join("api"))
                .args(["start", provider])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    fn finish(&mut self, success: bool) {
        let child = self.host.as_mut().unwrap();
        wait_for(|| child.try_wait().unwrap().is_some());
        assert_eq!(child.wait().unwrap().success(), success);
        assert_eq!(self.run(&["list", "--repo", "api"]), json!([]));
    }
}

const ACP: &str = r#"#!/usr/bin/env python3
import sys,os,json
assert sys.argv[1:]==(['acp'] if sys.argv[0].endswith('agy') else ['--acp','--stdio'])
assert os.environ['AGENT_ID'].startswith(os.path.basename(sys.argv[0])+'-')
def send(**v): print(json.dumps(dict(jsonrpc='2.0',**v)),flush=True)
n=0
for line in sys.stdin:
    r=json.loads(line)
    if 'method' not in r:
        assert r['result']['outcome']['outcome']=='cancelled'
        continue
    p=r['params']
    if r['method']=='initialize':
        assert p['protocolVersion']==1
        send(id=r['id'],result={'protocolVersion':1,'agentCapabilities':{}})
    elif r['method']=='session/new':
        assert os.path.samefile(p['cwd'],os.getcwd()) and p['mcpServers']==[]
        send(id=r['id'],result={'sessionId':'only'})
    elif r['method']=='session/prompt':
        assert p['sessionId']=='only'
        n+=1
        text=p['prompt'][0]['text']
        if 'crash-test' in text: sys.exit(5)
        if 'cancel-test' in text:
            import time
            while not os.path.exists("release"): time.sleep(0.02)
            text = "first-question"
        assert ['first-question','second-question','local-text'][n-1] in text
        for s in ['answer',str(n)]:
            send(method='session/update',params={'sessionId':'only','update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':s}}})
        send(id=r['id'],result={'stopReason':'end_turn'})
    else: raise AssertionError(r['method'])
"#;

#[test]
fn managed_acp_is_addressable_before_input_and_preserves_context() {
    let mut app = Runtime::new();
    app.run(&["join", "claude", "sender"]);
    app.launch("agy", ACP);
    let output = BufReader::new(app.host.as_mut().unwrap().stdout.take().unwrap()).lines();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in output {
            if tx.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let event = || {
        serde_json::from_str::<Value>(&rx.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap()
    };
    let ready = event();
    assert_eq!(ready["event"], "ready");
    let session = ready["id"].as_str().unwrap();
    let rows = app.run(&["list", "--repo", "api", "--provider", "agy"]);
    assert_eq!(rows[0]["id"], session);
    assert_eq!(rows[0]["runtime"], "acp");
    let takeover = |root: &TempDir| {
        assert!(
            !cli(root)
                .current_dir(root.path().join("api"))
                .args(["join", "agy", session.strip_prefix("agy-").unwrap()])
                .output()
                .unwrap()
                .status
                .success()
        );
    };
    takeover(&app.root);
    for (op, q, a) in [
        ("send", "first-question", "answer1"),
        ("delegate", "second-question", "answer2"),
    ] {
        let req = app.run(&[
            "--as",
            "claude-sender",
            op,
            "--repo",
            "api",
            "--provider",
            "agy",
            q,
        ]);
        let mid = req["id"].as_str().unwrap();
        let replies = || app.run(&["--as", "claude-sender", "replies", mid]);
        wait_for(|| replies() != json!([]));
        assert_eq!(replies()[0]["text"], a);
        if op == "delegate" {
            assert_eq!(
                app.run(&["--as", "claude-sender", "status", mid])["state"],
                "completed"
            );
        }
        assert_eq!(event()["text"], a);
        if op == "send" {
            let answer = replies();
            app.run(&[
                "--as",
                "claude-sender",
                "reply",
                answer[0]["id"].as_str().unwrap(),
                "acknowledged",
            ]);
            assert_eq!(event()["event"], "received");
        }
    }
    let input = app.host.as_mut().unwrap().stdin.as_mut().unwrap();
    writeln!(input, "local-text").unwrap();
    assert_eq!(event()["text"], "answer3");
    writeln!(input, "/exit").unwrap();
    app.finish(true);
    takeover(&app.root);
    assert_eq!(
        app.run(&["list", "--offline", "--repo", "api"])[0]["id"],
        session
    );
}

#[test]
fn a_shared_assignment_prompts_a_managed_agent_once() {
    let mut app = Runtime::new();
    app.run(&["join", "claude", "sender"]);
    app.launch("agy", ACP);
    let ask = |args: &[&str]| app.run(&[&["--as", "claude-sender"], args].concat());
    let repo = ["--repo", "api", "--provider", "agy"];
    wait_for(|| ask(&[&["list"], &repo[..]].concat()) != json!([]));
    let answer = |id: &Value| {
        let replies = || ask(&["replies", id.as_str().unwrap()]);
        wait_for(|| replies() != json!([]));
        replies()[0]["text"].clone()
    };
    let task = ask(&[
        &["delegate"],
        &repo[..],
        &["first-question", "--objective", "goal"],
    ]
    .concat());
    assert_eq!(answer(&task["id"]), "answer1");
    let id = task["timeline_id"].as_str().unwrap();
    ask(&["timeline", "note", id, "progress"]);
    for _ in 0..10 {
        ask(&["timeline", "read", id]);
    }
    std::thread::sleep(Duration::from_millis(1500));
    // The provider numbers its turns, so an extra prompt would shift this answer.
    let next = ask(&[&["send"], &repo[..], &["second-question"]].concat());
    assert_eq!(answer(&next["id"]), "answer2");
    assert_eq!(
        outcomes(&ask(&["timeline", "read", id])),
        [(task["to"].clone(), json!("answer1"))]
    );
}

fn outcomes(page: &Value) -> Vec<(Value, Value)> {
    (page["events"].as_array().unwrap().iter())
        .filter(|event| event["kind"] == "outcome")
        .map(|event| (event["author"].clone(), event["text"].clone()))
        .collect()
}

#[test]
fn failed_acp_start_does_not_register_a_session() {
    let mut app = Runtime::new();
    app.launch("agy", "#!/bin/sh\nexit 12\n");
    app.finish(false);
    assert_eq!(app.run(&["list", "--all", "--repo", "api"]), json!([]));
}

#[test]
fn managed_child_exit_fails_the_assignment_and_leaves() {
    let mut app = Runtime::new();
    app.run(&["register", "sender"]);
    app.launch("copilot", ACP);
    wait_for(|| app.run(&["list", "--repo", "api"]) != json!([]));
    let task = app.run(&[
        "--as",
        "sender",
        "delegate",
        "--repo",
        "api",
        "crash-test",
        "--objective",
        "goal",
    ]);
    app.finish(false);
    assert_eq!(
        app.run(&["--as", "sender", "status", task["id"].as_str().unwrap()])["state"],
        "failed"
    );
    let id = task["timeline_id"].as_str().unwrap();
    assert_eq!(
        outcomes(&app.run(&["--as", "sender", "timeline", "read", id])),
        [(
            task["to"].clone(),
            json!("Managed agent stopped before completing the task")
        )]
    );
}

#[test]
fn cancellation_discards_a_late_answer_and_sigterm_releases_the_session() {
    let mut app = Runtime::new();
    app.run(&["register", "sender"]);
    app.launch("agy", ACP);
    wait_for(|| app.run(&["list", "--repo", "api"]) != json!([]));
    let task = app.run(&["--as", "sender", "delegate", "--repo", "api", "cancel-test"]);
    let mid = task["id"].as_str().unwrap();
    wait_for(|| app.run(&["--as", "sender", "status", mid])["state"] == "working");
    app.run(&["--as", "sender", "cancel", mid]);
    fs::write(app.root.path().join("api/release"), "").unwrap();
    wait_for(|| app.run(&["list", "--repo", "api"])[0]["activity"] == "idle");
    assert_eq!(app.run(&["--as", "sender", "replies", mid]), json!([]));
    let child = app.host.as_ref().unwrap();
    assert!(
        Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    app.finish(true);
}

#[test]
fn unrelated_executables_cannot_be_launched_by_mistake() {
    let mut app = Runtime::new();
    app.launch("other", "#!/bin/sh\ntouch invoked\nexit 1\n");
    app.finish(false);
    assert!(!app.root.path().join("api/invoked").exists());
}
