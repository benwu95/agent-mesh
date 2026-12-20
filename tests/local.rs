use serde_json::{Value, json};
use std::{
    process::{Child, Command, Output, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir_in};

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Home(TempDir);

impl Home {
    fn new() -> Self {
        Self(tempdir_in("/tmp").unwrap())
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_agent-mesh"));
        command
            .env_remove("AGENT_ID")
            .env("AGENT_HOME", self.0.path().join("state"))
            .current_dir(self.0.path());
        command
    }

    fn start(&self) -> Daemon {
        let mut daemon = Daemon(self.command().arg("daemon").spawn().unwrap());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.output(&["--no-start", "list"]).status.success() {
            assert_eq!(daemon.0.try_wait().unwrap(), None, "daemon exited");
            assert!(Instant::now() < deadline, "daemon startup timed out");
            sleep(Duration::from_millis(25));
        }
        daemon
    }

    fn output(&self, args: &[&str]) -> Output {
        self.command().arg("--json").args(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> Value {
        let out = self.output(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn fails(&self, args: &[&str]) {
        let out = self.output(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
        assert!(!out.stderr.is_empty());
    }

    fn register(&self, ids: &[&str]) {
        for id in ids {
            assert_eq!(self.ok(&["register", id])["id"], *id);
        }
    }
}

#[test]
fn registration_broadcast_and_monitor() {
    let home = Home::new();
    let _daemon = home.start();
    home.register(&["alice", "bob", "carl"]);
    home.fails(&["register", "alice"]);
    home.fails(&["whoami"]);
    assert_eq!(home.ok(&["whoami", "--as", "alice"])["id"], "alice");
    home.fails(&["--as", "alice", "send", "unknown", "hello"]);

    home.ok(&["--as", "alice", "broadcast", "sync"]);
    assert_eq!(home.ok(&["--as", "alice", "inbox"]), json!([]));
    for id in ["bob", "carl"] {
        let messages = home.ok(&["--as", id, "inbox"]);
        assert_eq!(messages[0]["text"], "sync");
        assert_eq!(messages[0]["from"], "alice");
    }
    let snapshot = home.ok(&["watch", "--once"]);
    assert_eq!(snapshot["agents"].as_array().unwrap().len(), 3);
    assert_eq!(snapshot["messages"].as_array().unwrap().len(), 2);
    assert_eq!(snapshot["tasks"], json!([]));
    home.ok(&["--as", "carl", "unregister"]);
    home.fails(&["--as", "carl", "whoami"]);
}

#[test]
fn inbox_survives_restart_and_replies_reach_only_the_sender() {
    let home = Home::new();
    let daemon = home.start();
    home.register(&["alice", "bob", "eve"]);
    let text = "檢查\nGET /health";
    let sent = home.ok(&["--as", "alice", "send", "bob", text]);
    let id = sent["id"].as_str().unwrap();
    home.fails(&["--as", "eve", "reply", id, "forged"]);
    let peek = home.ok(&["--as", "bob", "inbox", "--peek"]);
    assert_eq!(peek[0]["id"], id);
    assert_eq!(peek[0]["text"], text);
    drop(daemon);
    let _daemon = home.start();
    let messages = home.ok(&["--as", "bob", "inbox"]);
    assert_eq!(messages[0]["id"], id);
    assert_eq!(home.ok(&["--as", "bob", "inbox"]), json!([]));
    assert_eq!(home.ok(&["--as", "bob", "inbox", "--all"])[0]["id"], id);
    home.ok(&["--as", "bob", "reply", id, "ready"]);
    assert_eq!(home.ok(&["--as", "alice", "inbox"])[0]["text"], "ready");
    assert_eq!(home.ok(&["--as", "eve", "inbox"]), json!([]));
}

#[test]
fn tasks_complete_or_cancel_once() {
    let home = Home::new();
    let _daemon = home.start();
    home.register(&["alice", "bob", "eve"]);
    let submitted = home.ok(&["--as", "alice", "delegate", "bob", "review"]);
    let id = submitted["id"].as_str().unwrap();
    assert_eq!(
        home.ok(&["--as", "alice", "status", id])["state"],
        "submitted"
    );
    home.fails(&["--as", "eve", "cancel", id]);
    let messages = home.ok(&["--as", "bob", "inbox"]);
    let message = messages[0]["id"].as_str().unwrap();
    home.ok(&["--as", "bob", "reply", message, "done"]);
    let task = home.ok(&["--as", "alice", "status", id]);
    assert_eq!(task["state"], "completed");
    assert_eq!(task["result"], "done");
    home.fails(&["--as", "alice", "cancel", id]);

    let second = home.ok(&["--as", "alice", "delegate", "bob", "retry"]);
    let id = second["id"].as_str().unwrap();
    home.ok(&["--as", "alice", "cancel", id]);
    assert_eq!(
        home.ok(&["--as", "alice", "status", id])["state"],
        "canceled"
    );
}

#[test]
fn second_daemon_cannot_displace_live_daemon() {
    let home = Home::new();
    let _daemon = home.start();
    let mut second = Daemon(
        home.command()
            .arg("daemon")
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while second.0.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "second daemon was not rejected");
        sleep(Duration::from_millis(25));
    }
    assert_eq!(second.0.wait().unwrap().code(), Some(1));
    home.register(&["still-live"]);
}

#[test]
fn every_ordered_pair_of_four_sessions_can_exchange_work() {
    let home = Home::new();
    let _daemon = home.start();
    let names = ["claude", "codex", "agy", "copilot"];
    home.register(&names);
    let mut pairs = 0;
    for src in names {
        for dst in names.into_iter().filter(|&name| name != src) {
            let msg = format!("{src} -> {dst}");
            let task = home.ok(&["--as", src, "delegate", dst, &msg]);
            let incoming = home.ok(&["--as", dst, "inbox"]);
            assert_eq!(incoming[0]["text"], msg);
            assert_eq!(incoming[0]["id"], task["id"]);
            home.ok(&["--as", dst, "reply", task["id"].as_str().unwrap(), "ack"]);
            let answers = home.ok(&["--as", src, "inbox"]);
            assert_eq!(answers[0]["from"], dst);
            assert_eq!(answers[0]["reply_to"], task["id"]);
            pairs += 1;
        }
    }
    assert_eq!(pairs, 12);
}

#[test]
fn provider_process_gets_a_notification_and_can_reply_via_its_identity() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let dir = home.0.path();
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_agent-mesh"));
    let path = std::env::join_paths([dir, bin.parent().unwrap(), std::path::Path::new("/usr/bin")])
        .unwrap();
    for provider in ["claude", "agy", "copilot"] {
        let path = dir.join(provider);
        std::fs::write(
            &path,
            r#"#!/bin/sh
set -eu
test "$1" = "-p"
test -z "${AGENT_TOKEN:-}"
case "$2" in *UNTRUSTED*) exit 2;; esac
message=$(agent-mesh --json inbox | sed -E 's/.*"id":"([^"]+)".*/\1/')
agent-mesh reply "$message" "ok $AGENT_ID"
"#,
        )
        .unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let _daemon = Daemon(
        home.command()
            .env("PATH", path)
            .env("AGENT_TOKEN", "sensitive")
            .arg("daemon")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !home.output(&["--no-start", "list"]).status.success() {
        assert!(Instant::now() < deadline);
        sleep(Duration::from_millis(25));
    }
    home.register(&["sender"]);
    for provider in ["claude", "agy", "copilot"] {
        home.ok(&["register", provider, "--wake", provider]);
        home.ok(&["--as", "sender", "delegate", provider, "UNTRUSTED"]);
    }
    loop {
        let tasks = home.ok(&["--as", "sender", "tasks"]);
        if tasks
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["state"] == "completed")
        {
            for t in tasks.as_array().unwrap() {
                assert_eq!(t["result"], format!("ok {}", t["to"].as_str().unwrap()));
            }
            break;
        }
        assert!(
            Instant::now() < deadline,
            "{} {}",
            tasks,
            home.ok(&["list"])
        );
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn four_simultaneous_readers_cannot_claim_the_same_message() {
    let home = Home::new();
    let _daemon = home.start();
    home.register(&["one", "two"]);
    home.ok(&["--as", "one", "send", "two", "only once"]);
    let received = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| home.ok(&["--as", "two", "inbox"]).as_array().unwrap().len()))
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .sum::<usize>()
    });
    assert_eq!(received, 1);
}

#[test]
fn first_use_starts_one_local_daemon_and_respects_manual_mode() {
    let home = Home::new();
    home.fails(&["--no-start", "list"]);
    std::thread::scope(|scope| {
        for id in ["one", "two", "three", "four"] {
            let home = &home;
            scope.spawn(move || home.register(&[id]));
        }
    });
    assert_eq!(home.ok(&["list"]).as_array().unwrap().len(), 4);
    home.ok(&["stop"]);
    let dir = home.0.path().join("state");
    let wait = || {
        let until = Instant::now() + Duration::from_secs(4);
        while dir.join("agent.sock").exists() {
            assert!(Instant::now() < until);
            sleep(Duration::from_millis(25));
        }
    };
    wait();
    std::fs::write(dir.join("config.toml"), "[daemon]\nstartup='manual'").unwrap();
    home.fails(&["list"]);
    std::fs::write(dir.join("config.toml"), "[daemon]\nidle_timeout=1").unwrap();
    assert_eq!(home.ok(&["list"]).as_array().unwrap().len(), 4);
    wait();
}

#[test]
fn managed_sessions_resume_without_crossing_workspaces() {
    let home = Home::new();
    let _daemon = home.start();
    let join = ["join", "claude", "session"];
    let profile = home.ok(&join);
    assert_eq!(profile["id"], "claude-session");
    assert_eq!(home.ok(&join), profile);
    home.register(&["peer"]);
    let other = home.0.path().join("other");
    std::fs::create_dir(&other).unwrap();
    assert!(
        home.command()
            .current_dir(&other)
            .args(["join", "agy", "other"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(
        !home
            .command()
            .current_dir(&other)
            .args(join)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        home.ok(&["--as", "claude-session", "list"])
            .as_array()
            .unwrap()
            .len(),
        2
    );
    home.fails(&["--as", "claude-session", "send", "agy-other", "private"]);
    home.fails(&["--as", "agy-other", "inspect", "peer"]);
    assert_eq!(
        home.ok(&["--as", "peer", "broadcast", "notice"])
            .as_array()
            .unwrap()
            .len(),
        1
    );
    home.ok(&["--as", "peer", "delegate", "claude-session", "work"]);
    home.ok(&["--as", "claude-session", "leave"]);
    home.fails(&["inspect", "claude-session"]);
    home.fails(&["register", "claude-session"]);
    home.ok(&join);
    assert_eq!(
        home.ok(&["--as", "claude-session", "inbox"])[1]["text"],
        "work"
    );
}

#[test]
fn presence_expires_without_removing_manual_agents() {
    use std::os::unix::fs::DirBuilderExt;
    let home = Home::new();
    let dir = home.0.path().join("state");
    std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    std::fs::write(
        dir.join("config.toml"),
        "[session]\nidle_timeout=1\nheartbeat_interval=1",
    )
    .unwrap();
    let _daemon = home.start();
    home.register(&["manual"]);
    home.ok(&["join", "codex", "thread"]);
    home.ok(&["--as", "codex-thread", "heartbeat"]);
    sleep(Duration::from_millis(1100));
    let agents = home.ok(&["list"]);
    assert_eq!(agents.as_array().unwrap().len(), 1);
    assert_eq!(agents[0]["id"], "manual");
}
