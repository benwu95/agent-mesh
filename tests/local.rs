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
        Self(
            tempdir_in(if cfg!(windows) {
                std::env::temp_dir()
            } else {
                "/tmp".into()
            })
            .unwrap(),
        )
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_agent-mesh"));
        command
            .env("USERPROFILE", self.0.path())
            .env("HOME", self.0.path())
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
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
fn replies_only_show_direct_responses_to_the_callers_message_without_reading_them() {
    let home = Home::new();
    let _daemon = home.start();
    home.register(&["alice", "bob", "eve"]);
    let sent = home.ok(&["--as", "alice", "send", "bob", "question"]);
    let id = sent["id"].as_str().unwrap();
    let replies = || home.ok(&["--as", "alice", "replies", id]);
    assert_eq!(replies(), json!([]));

    let first = home.ok(&["--as", "bob", "reply", id, "first"]);
    let other = home.ok(&["--as", "alice", "send", "bob", "unrelated"]);
    home.ok(&[
        "--as",
        "bob",
        "reply",
        other["id"].as_str().unwrap(),
        "other",
    ]);
    let task = home.ok(&["--as", "eve", "delegate", "alice", "untouched"]);
    let second = home.ok(&["--as", "bob", "reply", id, "second"]);
    let mut expected = json!([first, second]);
    assert_eq!(replies(), expected);
    home.fails(&["replies", id]);
    for caller in ["bob", "eve"] {
        let denied = home.output(&["--as", caller, "replies", id]);
        assert!(!denied.status.success());
        assert_eq!(
            denied.stderr,
            home.output(&["--as", caller, "replies", "missing"]).stderr
        );
    }
    assert_eq!(
        home.ok(&["--as", "eve", "status", task["id"].as_str().unwrap()])["state"],
        "submitted"
    );
    assert_eq!(
        home.ok(&["--as", "alice", "inbox"])
            .as_array()
            .unwrap()
            .len(),
        4
    );
    expected[0]["read"] = json!(true);
    expected[1]["read"] = json!(true);
    assert_eq!(replies(), expected);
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

#[cfg(unix)]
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
fn on_demand_start_waits_for_a_retiring_daemon_lock() {
    let home = Home::new();
    let dir = home.0.path().join("state");
    home.ok(&["setup", "--yes"]);
    let owner = std::fs::File::create(dir.join("daemon.lock")).unwrap();
    owner.try_lock().unwrap();
    let child = home
        .command()
        .arg("list")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let startup = std::fs::File::create(dir.join("startup.lock")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    // A shared attempt succeeds unless the launching client holds the lock exclusively.
    while startup.try_lock_shared().is_ok() {
        startup.unlock().unwrap();
        assert!(Instant::now() < deadline, "the launcher excludes no one");
        sleep(Duration::from_millis(10));
    }
    sleep(Duration::from_millis(150));
    drop(owner);
    assert!(child.wait_with_output().unwrap().status.success());
    home.ok(&["stop"]);
}

#[test]
fn on_demand_client_waits_while_another_client_starts_the_daemon() {
    let home = Home::new();
    home.ok(&["setup", "--yes"]);
    let dir = home.0.path().join("state");
    let owner = std::fs::File::create(dir.join("startup.lock")).unwrap();
    owner.lock().unwrap();
    std::thread::scope(|scope| {
        let list = scope.spawn(|| home.ok(&["list"]));
        sleep(Duration::from_millis(500));
        let started = dir.join("daemon.lock").exists();
        drop(owner);
        list.join().unwrap();
        home.ok(&["stop"]);
        assert!(!started, "a waiting client started its own daemon");
    });
}

#[test]
fn on_demand_client_names_a_startup_lock_it_cannot_open() {
    let home = Home::new();
    home.ok(&["setup", "--yes"]);
    let lock = home.0.path().join("state").join("startup.lock");
    std::fs::create_dir(&lock).unwrap();
    let out = home.output(&["list"]);
    assert_eq!(out.status.code(), Some(1));
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("startup.lock"), "{error}");
    assert!(error.contains("writable"), "{error}");
}

#[cfg(unix)]
#[test]
fn on_demand_daemon_releases_descriptors_leaked_by_the_caller() {
    let home = Home::new();
    home.ok(&["setup", "--yes"]);
    std::fs::write(
        home.0.path().join("state/config.toml"),
        "[daemon]\nidle_timeout=10",
    )
    .unwrap();
    let cli = home.command();
    let mut shell = Command::new("sh");
    shell
        .args(["-c", "exec \"$0\" --json list 9>&1"])
        .arg(cli.get_program())
        .current_dir(home.0.path());
    for (key, value) in cli.get_envs() {
        match value {
            Some(value) => shell.env(key, value),
            None => shell.env_remove(key),
        };
    }
    assert!(shell.output().unwrap().status.success());
    home.ok(&["--no-start", "list"]);
    home.ok(&["stop"]);
}

#[test]
fn first_use_starts_one_local_daemon_and_respects_manual_mode() {
    let home = Home::new();
    home.fails(&["--no-start", "list"]);
    home.ok(&["setup", "--yes"]);
    let dir = home.0.path().join("state");
    // Bound a leaked output pipe by the daemon lifetime, then require the original listener.
    std::fs::write(dir.join("config.toml"), "[daemon]\nidle_timeout=10").unwrap();
    std::thread::scope(|scope| {
        for id in ["one", "two", "three", "four"] {
            let home = &home;
            scope.spawn(move || home.register(&[id]));
        }
    });
    assert_eq!(
        home.ok(&["--no-start", "list"]).as_array().unwrap().len(),
        4
    );
    home.ok(&["stop"]);
    let wait = || {
        let until = Instant::now() + Duration::from_secs(4);
        let lock = std::fs::File::options()
            .write(true)
            .open(dir.join("daemon.lock"))
            .unwrap();
        while lock.try_lock().is_err() {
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
fn missing_signals_become_unknown_and_heartbeat_restores_presence() {
    let home = Home::new();
    let dir = home.0.path().join("state");
    home.ok(&["setup", "--yes"]);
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
    assert_eq!(home.ok(&["list", "--offline"]), json!([]));
    let row = &home.ok(&["list", "--unknown"])[0];
    assert_eq!(row["id"], "codex-thread");
    assert_eq!(row["status"], "unknown");
    assert!(row["offline_at"].is_null() && row["activity"].is_null());
    assert_eq!(row["unknown_at"], row["last_seen"].as_i64().unwrap() + 1);
    let queued = home.ok(&["--as", "manual", "send", "codex-thread", "waiting"]);
    assert_eq!(queued["delivery"], "queued");
    assert_eq!(queued["recipient_status"], "unknown");
    assert_eq!(
        home.ok(&["--as", "codex-thread", "heartbeat"])["status"],
        "online"
    );
    assert_eq!(home.ok(&["list", "--unknown"]), json!([]));
    assert_eq!(
        home.ok(&["--as", "codex-thread", "inbox"])[0]["text"],
        "waiting"
    );
    home.ok(&["--as", "codex-thread", "leave"]);
    home.fails(&["--as", "codex-thread", "heartbeat"]);
    assert_eq!(home.ok(&["list", "--offline"])[0]["id"], "codex-thread");
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.org",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn join_in(home: &Home, path: &std::path::Path, provider: &str, session: &str) {
    let out = home
        .command()
        .current_dir(path)
        .args(["join", provider, session])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn repo_routing_selects_one_git_worktree_and_preserves_reply_context() {
    let home = Home::new();
    let _daemon = home.start();
    let dir = home.0.path();
    git(dir, &["init", "-q", "client"]);
    git(dir, &["init", "-q", "service"]);
    let service = dir.join("service");
    git(&service, &["commit", "--allow-empty", "-qm", "fixture"]);
    git(
        &service,
        &["worktree", "add", "--detach", "../review", "HEAD"],
    );
    let sub = service.join("app");
    std::fs::create_dir(&sub).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&service, dir.join("linked")).unwrap();
    join_in(&home, &dir.join("client"), "claude", "one");
    join_in(&home, &sub, "codex", "two");
    join_in(&home, &service, "agy", "three");
    join_in(&home, &dir.join("review"), "codex", "four");

    let cli = |args: &[&str]| home.ok(&[&["--as", "claude-one"][..], args].concat());
    let reject = |args: &[&str]| home.fails(&[&["--as", "claude-one"][..], args].concat());
    assert_eq!(cli(&["list"]).as_array().unwrap().len(), 1);
    assert_eq!(cli(&["broadcast", "hi"]), json!([]));
    reject(&["send", "codex-two", "ordinary"]);
    reject(&["send", "--repo", "service", "ambiguous"]);
    reject(&[
        "send",
        "--repo",
        "service",
        "--provider",
        "agy",
        "codex-two",
        "wrong provider",
    ]);
    reject(&[
        "delegate",
        "--repo",
        "./missing/service",
        "codex-two",
        "missing path",
    ]);
    reject(&["send", "--repo", "client", "claude-one", "self"]);
    reject(&["send", "--repo", "service", "codex-four", "wrong checkout"]);
    assert_eq!(cli(&["history"]), json!([]));
    let selected = cli(&["list", "--repo", "service", "--provider", "codex"]);
    assert_eq!(selected.as_array().unwrap().len(), 1);
    assert_eq!(selected[0]["workspace"], json!(sub.canonicalize().unwrap()));
    assert_eq!(selected[0]["repo"], json!(service.canonicalize().unwrap()));
    assert_eq!(
        cli(&[
            "inspect",
            "--repo",
            if cfg!(windows) {
                r".\service"
            } else {
                "./linked"
            },
            "codex-two"
        ]),
        selected[0]
    );
    let task = cli(&[
        "delegate",
        "--repo",
        "service",
        "--provider",
        "codex",
        "查資料",
    ]);
    assert_eq!(task["to"], "codex-two");
    let id = task["id"].as_str().unwrap();
    assert_eq!(
        home.ok(&["--as", "codex-two", "inbox"])[0]["text"],
        "查資料"
    );
    home.ok(&["--as", "codex-two", "reply", id, "report"]);
    assert_eq!(cli(&["status", id])["state"], "completed");
    assert_eq!(cli(&["replies", id])[0]["text"], "report");
    assert_eq!(cli(&["inbox"])[0]["text"], "report");
    assert_eq!(
        cli(&["send", "--repo", "./review", "follow up"])["to"],
        "codex-four"
    );
    assert_eq!(home.ok(&["--as", "agy-three", "inbox"]), json!([]));
    home.ok(&["--as", "codex-two", "leave"]);
    reject(&[
        "send",
        "--repo",
        "service",
        "--provider",
        "codex",
        "offline",
    ]);
}

#[test]
fn duplicate_names_and_sessions_require_explicit_selection() {
    let home = Home::new();
    let _daemon = home.start();
    let dir = home.0.path();
    home.register(&["sender"]);
    for parent in ["first", "second"] {
        let path = dir.join(parent).join("api");
        std::fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "-q"]);
        join_in(&home, &path, "codex", parent);
    }
    let first = dir.join("first/api");
    assert!(
        home.command()
            .current_dir(&first)
            .args(["register", "manual", "--provider", "codex"])
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(
        home.ok(&["list", "--repo", "api"])
            .as_array()
            .unwrap()
            .len(),
        3
    );
    home.fails(&[
        "--as",
        "sender",
        "send",
        "--repo",
        "api",
        "--provider",
        "codex",
        "ambiguous",
    ]);
    home.fails(&[
        "--as",
        "sender",
        "send",
        "--repo",
        "first/api",
        "--provider",
        "codex",
        "ambiguous",
    ]);
    assert_eq!(
        home.ok(&[
            "--as",
            "sender",
            "send",
            "--repo",
            "first/api",
            "manual",
            "direct"
        ])["to"],
        "manual"
    );
    assert_eq!(
        home.ok(&["--as", "manual", "inbox"])
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(home.ok(&["--as", "codex-first", "inbox"]), json!([]));
    assert_eq!(home.ok(&["--as", "codex-second", "inbox"]), json!([]));
}

#[test]
fn discussion_follows_the_original_session_and_stays_private_to_participants() {
    let home = Home::new();
    let _daemon = home.start();
    let dir = home.0.path();
    git(dir, &["init", "-q", "api"]);
    git(dir, &["init", "-q", "web"]);
    join_in(&home, &dir.join("api"), "codex", "one");
    join_in(&home, &dir.join("web"), "claude", "two");
    let opening = home.ok(&["--as", "claude-two", "discuss", "--repo", "api", "討論分頁"]);
    assert_eq!(opening["kind"], "discuss");
    let id = opening["id"].as_str().unwrap();
    join_in(&home, &dir.join("api"), "codex", "three");
    home.fails(&["--as", "codex-three", "thread", id]);
    home.fails(&["--as", "codex-three", "follow-up", id, "wrong recipient"]);
    let question = home.ok(&["--as", "codex-one", "follow-up", id, "需要總筆數嗎？"]);
    home.fails(&["--as", "codex-one", "reply", id, "duplicate"]);
    let qid = question["id"].as_str().unwrap();
    let next = home.ok(&[
        "--as",
        "claude-two",
        "follow-up",
        qid,
        "不需要。建議用游標嗎？",
    ]);
    assert_eq!(next["to"], "codex-one");
    let final_reply = home.ok(&[
        "--as",
        "codex-one",
        "reply",
        next["id"].as_str().unwrap(),
        "建議用游標",
    ]);
    let thread = home.ok(&["--as", "claude-two", "thread", id]);
    assert_eq!(thread.as_array().unwrap().len(), 4);
    assert_eq!(thread[3]["text"], "建議用游標");
    assert_eq!(
        home.ok(&["--as", "claude-two", "replies", id]),
        json!([thread[1]])
    );
    let last = final_reply["id"].as_str().unwrap();
    assert_eq!(home.ok(&["--as", "codex-one", "thread", last]), thread);
    home.fails(&["--as", "claude-two", "follow-up", last, "closed"]);
    home.fails(&["--as", "claude-two", "reply", last, "closed"]);
    assert_eq!(home.ok(&["--as", "claude-two", "thread", id]), thread);
    assert_eq!(home.ok(&["--as", "codex-three", "inbox"]), json!([]));
    assert_eq!(home.ok(&["--as", "claude-two", "tasks"]), json!([]));
}

#[test]
fn offline_mail_is_durable_and_scoped_to_the_same_session() {
    let home = Home::new();
    let daemon = home.start();
    home.register(&["sender"]);
    home.ok(&["join", "codex", "a"]);
    home.ok(&["--as", "codex-a", "leave"]);
    let send = |op: &str, text: &str| {
        let out = home.ok(&["--as", "sender", op, "codex-a", text]);
        assert_eq!(out["delivery"], "queued");
        assert_eq!(out["recipient_status"], "offline");
        out["id"].as_str().unwrap().to_owned()
    };
    send("send", "first");
    let task = send("delegate", "second");
    let canceled = send("delegate", "skip");
    let discussion = send("discuss", "third");
    home.ok(&["--as", "sender", "broadcast", "skip"]);
    home.ok(&["--as", "sender", "cancel", &canceled]);
    home.fails(&["--as", "sender", "send", "codex-missing", "skip"]);
    drop(daemon);
    let _daemon = home.start();
    let status = || home.ok(&["--as", "sender", "status", &task])["state"].clone();
    assert_eq!(status(), "submitted");
    home.ok(&["join", "codex", "b"]);
    assert_eq!(home.ok(&["--as", "codex-b", "inbox"]), json!([]));
    home.ok(&["join", "codex", "a"]);
    let items = home.ok(&["--as", "codex-a", "inbox", "--peek"]);
    assert_eq!(
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["text"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["first", "second", "third"]
    );
    assert_eq!(status(), "submitted");
    assert_eq!(home.ok(&["--as", "codex-a", "inbox"]), items);
    assert_eq!(home.ok(&["--as", "codex-a", "inbox"]), json!([]));
    assert_eq!(status(), "working");
    home.ok(&["--as", "codex-a", "reply", &task, "done"]);
    assert_eq!(status(), "completed");
    let turn = home.ok(&["--as", "codex-a", "follow-up", &discussion, "continue?"]);
    home.ok(&["--as", "codex-a", "leave"]);
    assert_eq!(
        home.ok(&[
            "--as",
            "sender",
            "follow-up",
            turn["id"].as_str().unwrap(),
            "yes"
        ])["delivery"],
        "queued"
    );
    home.ok(&["join", "codex", "a"]);
    assert_eq!(home.ok(&["--as", "codex-a", "inbox"])[0]["text"], "yes");
    home.ok(&["--as", "codex-a", "unregister"]);
    home.fails(&["--as", "sender", "send", "codex-a", "skip"]);
}

#[test]
fn local_history_requires_an_explicit_id_and_matching_repository() {
    let home = Home::new();
    let daemon = home.start();
    home.register(&["a", "b", "c", "d", "e", "f", "seventh"]);
    let watch = home.command().args(["watch", "--once"]).output().unwrap();
    assert!(String::from_utf8(watch.stdout).unwrap().contains("seventh"));
    let dir = home.0.path();
    git(dir, &["init", "-q", "api"]);
    join_in(&home, &dir.join("api"), "codex", "one");
    home.ok(&["--as", "codex-one", "leave"]);
    home.ok(&["--as", "b", "unregister"]);
    drop(daemon);
    let _daemon = home.start();
    let list = |args: &[&str]| home.ok(&[&["--as", "a", "list"][..], args].concat());
    assert_eq!(list(&[]).as_array().unwrap().len(), 6);
    assert_eq!(list(&["--all"]).as_array().unwrap().len(), 8);
    assert_eq!(list(&["--offline"]).as_array().unwrap().len(), 2);
    let row = &list(&["--offline", "--repo", "api", "--provider", "codex"])[0];
    assert_eq!(row["id"], "codex-one");
    assert!(row["offline_at"].is_number());
    home.fails(&["--as", "a", "send", "--repo", "api", "ignored"]);
    home.fails(&["--as", "a", "send", "b", "ignored"]);
    home.fails(&["--as", "a", "send", "codex-one", "outside workspace"]);
    home.fails(&["--as", "a", "send", "--repo", "web", "codex-one", "ignored"]);
    home.fails(&[
        "--as",
        "a",
        "send",
        "--repo",
        "api",
        "--provider",
        "agy",
        "codex-one",
        "ignored",
    ]);
    assert_eq!(
        home.ok(&[
            "--as",
            "a",
            "send",
            "--repo",
            "api",
            "--provider",
            "codex",
            "codex-one",
            "explicit"
        ])["delivery"],
        "queued"
    );
    join_in(&home, &dir.join("api"), "codex", "one");
    assert_eq!(list(&["--offline", "--provider", "codex"]), json!([]));
    assert_eq!(
        list(&["--all", "--provider", "codex"])[0]["status"],
        "online"
    );
    assert_eq!(list(&["--provider", "codex"]), json!([]));
}

#[test]
fn discovery_distinguishes_open_assignments_from_activity() {
    let home = Home::new();
    let _daemon = home.start();
    home.register(&["alice", "bob"]);
    let tasks = || {
        home.ok(&["list", "--all"])
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == "bob")
            .unwrap()["mesh_tasks"]
            .clone()
    };
    let text = "字".repeat(161);
    let delegate = || {
        home.ok(&["--as", "alice", "delegate", "bob", &text])["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let a = delegate();
    let b = delegate();
    home.ok(&["--as", "bob", "inbox", "--peek"]);
    assert_eq!(tasks(), json!([]));
    home.ok(&["--as", "bob", "inbox"]);
    assert_eq!(tasks().as_array().unwrap().len(), 2);
    assert_eq!(tasks()[0]["summary"], "字".repeat(160));
    assert_eq!(home.ok(&["inspect", "bob"])["activity"], "unknown");
    home.ok(&["--as", "bob", "reply", &a, "done"]);
    assert_eq!(tasks()[0]["id"], b);
    home.ok(&["--as", "alice", "cancel", &b]);
    assert_eq!(tasks(), json!([]));
    home.fails(&["--as", "bob", "activity", "working", &text]);
    home.fails(&["--as", "bob", "activity", "idle", "bad"]);
}

#[test]
fn private_homes_isolate_daemons_and_stream_large_replies() {
    let first = Home::new();
    let second = Home::new();
    let _one = first.start();
    let _two = second.start();
    first.register(&["sender", "reader"]);
    assert_eq!(second.ok(&["list"]), json!([]));
    assert_eq!(first.ok(&["doctor"])["private_home"], true);
    let body = "訊息".repeat(4000);
    for _ in 0..4 {
        first.ok(&["--as", "sender", "send", "reader", &body]);
    }
    let batch = first.ok(&["--as", "reader", "inbox"]);
    assert_eq!(batch.as_array().unwrap().len(), 4);
    assert!(batch.as_array().unwrap().iter().all(|m| m["text"] == body));
    assert_eq!(first.ok(&["stop"])["stopped"], true);
    assert_eq!(second.ok(&["list"]), json!([]));
}

#[cfg(windows)]
#[test]
fn windows_discovery_binds_only_the_active_host() {
    const FIXTURE: &str = "AGENT_MESH_WINDOWS_FIXTURE";
    if std::env::var_os(FIXTURE).is_none() {
        let home = Home::new();
        let exe = home.0.path().join("agy.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let status = Command::new(exe)
            .args(["--exact", "windows_discovery_binds_only_the_active_host"])
            .env(FIXTURE, "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let home = Home::new();
    let _daemon = home.start();
    let pid = std::process::id();
    let unmatched = || {
        home.ok(&["discover", "--provider", "agy"])
            .as_array()
            .unwrap()
            .iter()
            .any(|candidate| candidate["pid"] == pid && candidate["cwd"].is_null())
    };
    assert!(unmatched());
    assert_eq!(home.ok(&["join", "agy", "test"])["host_pid"], pid);
    assert!(!unmatched());
    home.ok(&["--as", "agy-test", "leave"]);
    assert!(unmatched());
}

fn select(home: &Home, sql: &str) -> Vec<String> {
    let db = rusqlite::Connection::open(home.0.path().join("state/mesh.sqlite3")).unwrap();
    let mut query = db.prepare(sql).unwrap();
    query
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn shared_rows(home: &Home) -> Vec<String> {
    select(
        home,
        "SELECT 'timelines '||count(*) FROM timelines
         UNION ALL SELECT 'revisions '||coalesce(sum(membership_revision),0) FROM timelines
         UNION ALL SELECT 'events '||count(*) FROM timeline_events
         UNION ALL SELECT 'tasks '||count(*) FROM tasks
         UNION ALL SELECT 'messages '||count(*) FROM messages",
    )
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} in {value}"))
}

// claude-one and agy-three share the client checkout. codex-two works in service.
fn shared_home() -> Home {
    let home = Home::new();
    let daemon = home.start();
    let dir = home.0.path();
    for (repo, provider, session) in [
        ("client", "claude", "one"),
        ("service", "codex", "two"),
        ("client", "agy", "three"),
    ] {
        if !dir.join(repo).exists() {
            git(dir, &["init", "-q", repo]);
        }
        join_in(&home, &dir.join(repo), provider, session);
    }
    drop(daemon);
    home
}

#[test]
fn a_shared_task_is_followed_once_across_a_restart() {
    let home = shared_home();
    let daemon = home.start();
    let as_ = |id: &'static str, args: &[&str]| home.ok(&[&["--as", id], args].concat());
    let opened = home.output(&[
        "--as",
        "claude-one",
        "delegate",
        "--repo",
        "service",
        "private-instructions",
        "--objective",
        "ship paging",
        "--brief",
        "page limit",
        "--audience",
        "agy-three",
    ]);
    let task: Value = serde_json::from_slice(&opened.stdout).unwrap();
    assert_eq!(task["to"], "codex-two");
    assert!(stderr(&opened).contains(&format!("--event-id {}", text(&task, "event_id"))));
    let id = text(&task, "timeline_id");
    let other = as_(
        "claude-one",
        &["delegate", "agy-three", "other-work", "--objective", "docs"],
    );
    as_("claude-one", &["discuss", "agy-three", "private-talk"]);

    let mut last = String::new();
    for n in 0..101 {
        let body = format!("note {n}");
        let author = ["claude-one", "codex-two", "agy-three"][n % 3];
        let mut args = vec!["timeline", "note", id, &body];
        if n > 0 {
            args.extend(["--reply-to", &last]);
        }
        last = text(&as_(author, &args), "event_id").to_owned();
    }
    drop(daemon);
    let _daemon = home.start();

    let mut events = vec![];
    let mut page = as_("codex-two", &["timeline", "read", id, "--limit", "40"]);
    assert_eq!(page["timeline"]["objective"], "ship paging");
    assert_eq!(
        page["timeline"]["participants"],
        json!(["@supervisor", "agy-three", "claude-one", "codex-two"])
    );
    loop {
        for private in ["other-work", "docs", "private-talk"] {
            assert!(!page.to_string().contains(private), "{private}");
        }
        events.extend(page["events"].as_array().unwrap().clone());
        let Some(token) = page["next"].as_str() else {
            break;
        };
        page = as_(
            "codex-two",
            &["timeline", "read", id, "--limit", "40", "--page", token],
        );
    }
    assert_eq!(events.len(), 103);
    assert_eq!(events[1]["text"], "private-instructions");
    assert_eq!(events[1]["brief"], "page limit");
    assert_eq!(events[1]["to"], "codex-two");
    for (n, note) in events[2..].iter().enumerate() {
        assert_eq!(note["text"], format!("note {n}"));
        assert_eq!(
            note["author"],
            ["claude-one", "codex-two", "agy-three"][n % 3]
        );
        if n > 0 {
            assert_eq!(note["reply_to"], events[n + 1]["event_id"]);
        }
    }

    let mut printed = String::new();
    let mut token = None::<String>;
    loop {
        let mut args = vec!["--as", "codex-two", "timeline", "read", id];
        if let Some(token) = &token {
            args.extend(["--page", token]);
        }
        let out = home.command().args(args).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let out = String::from_utf8(out.stdout).unwrap();
        printed += &out;
        token = out
            .lines()
            .find_map(|line| line.strip_prefix("Next page  --page "))
            .map(String::from);
        if token.is_none() {
            break;
        }
    }
    let shown = |name: &str| {
        printed
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix(name)?.strip_prefix("  "))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        shown("event_id"),
        events
            .iter()
            .map(|e| text(e, "event_id"))
            .collect::<Vec<_>>()
    );
    assert_eq!(shown("reply_to").len(), 100);

    let denied = |id: &str| {
        let out = home.output(&["--as", "codex-two", "timeline", "read", id]);
        assert_eq!(out.status.code(), Some(1));
        stderr(&out)
    };
    assert_eq!(denied(text(&other, "timeline_id")), denied("missing"));
    let list = as_("codex-two", &["timeline", "list"]);
    assert_eq!(list["timelines"].as_array().unwrap().len(), 1);
    assert_eq!(list["timelines"][0]["id"], id);
    assert!(list["next"].is_null());
}

fn shown<'a>(printed: &'a str, name: &str) -> Vec<&'a str> {
    printed
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix(name)?.strip_prefix("  "))
        .collect()
}

#[test]
fn every_message_within_a_task_is_recorded_with_its_answers() {
    let home = shared_home();
    let _daemon = home.start();
    let as_ = |id: &'static str, args: &[&str]| home.ok(&[&["--as", id], args].concat());
    let plain = |id: &'static str, args: &[&str]| {
        let out = home
            .command()
            .args(["--as", id])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let asked = as_(
        "claude-one",
        &[
            "send",
            "--repo",
            "service",
            "which port?\x1b[2J",
            "--objective",
            "ship",
        ],
    );
    assert_eq!(asked["to"], "codex-two");
    let id = text(&asked, "timeline_id");
    as_("codex-two", &["reply", text(&asked, "id"), "8080"]);
    let talk = as_(
        "claude-one",
        &["discuss", "--repo", "service", "split?", "--timeline", id],
    );
    let more = as_("codex-two", &["follow-up", text(&talk, "id"), "how?"]);
    as_("claude-one", &["reply", text(&more, "id"), "by file"]);
    let aside = as_("claude-one", &["send", "--repo", "service", "aside"]);
    as_("codex-two", &["reply", text(&aside, "id"), "aside too"]);
    let work = as_(
        "claude-one",
        &[
            "delegate",
            "agy-three",
            "build it\nwith care",
            "--timeline",
            id,
        ],
    );
    as_(
        "agy-three",
        &["reply", text(&work, "id"), "built\nall tests pass"],
    );

    let page = as_("claude-one", &["timeline", "read", id]);
    let events = page["events"].as_array().unwrap();
    let column = |name: &str| events.iter().map(|e| e[name].clone()).collect::<Vec<_>>();
    assert_eq!(
        column("kind"),
        [
            "opened",
            "send",
            "reply",
            "discuss",
            "discuss",
            "reply",
            "participant-added",
            "assignment",
            "outcome"
        ]
    );
    assert_eq!(
        column("text")[1..6],
        ["which port?\x1b[2J", "8080", "split?", "how?", "by file"]
    );
    assert_eq!(events[7]["text"], "build it\nwith care");
    assert_eq!(events[8]["text"], "built\nall tests pass");
    let recipients = [
        "codex-two",
        "claude-one",
        "codex-two",
        "claude-one",
        "codex-two",
    ];
    assert_eq!(column("to")[1..6], recipients);
    assert_eq!(
        (&events[7]["to"], &events[8]["to"]),
        (&json!("agy-three"), &json!("claude-one"))
    );
    for (answer, question) in [(2, 1), (4, 3), (5, 4), (8, 7)] {
        assert_eq!(events[answer]["reply_to"], events[question]["event_id"]);
    }
    assert_eq!(events[8]["task_id"], work["id"]);
    assert!(!page.to_string().contains("aside"));
    assert_eq!(
        page["timeline"]["participants"],
        json!(["@supervisor", "agy-three", "claude-one", "codex-two"])
    );
    let joined = as_("agy-three", &["timeline", "read", id]);
    let kinds: Vec<_> = (joined["events"].as_array().unwrap().iter())
        .map(|e| e["kind"].clone())
        .collect();
    assert_eq!(kinds, ["participant-added", "assignment", "outcome"]);

    let inbox = as_("codex-two", &["inbox", "--all", "--peek"]);
    let mail: Vec<_> = (inbox.as_array().unwrap().iter())
        .map(|m| (text(m, "text"), m.get("timeline_id").cloned()))
        .collect();
    assert_eq!(
        mail,
        [
            ("which port?\x1b[2J", Some(json!(id))),
            ("split?", Some(json!(id))),
            ("by file", Some(json!(id))),
            ("aside", None)
        ]
    );

    let printed = plain("claude-one", &["timeline", "read", id]);
    assert_eq!(shown(&printed, "text")[1], "which port? [2J");
    assert_eq!(shown(&printed, "to")[..5], recipients);
    assert_eq!(shown(&printed, "author_type"), ["session"; 9]);
    let printed = plain("codex-two", &["inbox", "--all", "--peek"]);
    assert_eq!(shown(&printed, "timeline_id"), [id; 3]);

    let other = as_(
        "claude-one",
        &["send", "agy-three", "other", "--objective", "docs"],
    );
    as_(
        "claude-one",
        &[
            "delegate",
            "--repo",
            "service",
            "second job",
            "--timeline",
            id,
        ],
    );
    let pages = |command: &[&str]| {
        let first = plain("claude-one", &[command, &["--limit", "1"]].concat());
        let token = shown(&first, "Next page")[0]
            .strip_prefix("--page ")
            .unwrap();
        let rest = plain(
            "claude-one",
            &[command, &["--limit", "1", "--page", token]].concat(),
        );
        assert!(shown(&rest, "Next page").is_empty(), "{rest}");
        [first, rest]
    };
    let [first, rest] = pages(&["timeline", "list"]);
    assert_eq!(shown(&first, "id"), [text(&other, "timeline_id")]);
    assert_eq!(shown(&rest, "id"), [id]);
    assert_eq!(shown(&rest, "objective"), ["ship"]);
    assert!(!first.contains("timelines"), "{first}");

    let [first, rest] = pages(&["timeline", "work", id]);
    for page in [&first, &rest] {
        assert_eq!(shown(page, "objective"), ["ship"]);
        assert_eq!(shown(page, "assignments"), ["2"]);
        assert_eq!(shown(page, "unresolved"), ["2", "true"]);
    }
    assert_eq!(shown(&first, "brief"), ["second job"]);
    assert_eq!(shown(&first, "assignee"), ["codex-two"]);
    assert!(shown(&first, "outcome").is_empty(), "{first}");
    assert_eq!(shown(&rest, "brief"), ["build it"]);
    assert_eq!(shown(&rest, "state"), ["completed"]);
    assert_eq!(
        shown(&rest, "outcome"),
        [format!(
            "{}  agy-three: built",
            text(&events[8], "event_id")
        )]
    );
    assert!(
        !rest.contains("all tests pass") && !rest.contains("with care"),
        "{rest}"
    );
}

#[test]
fn the_supervisor_reviews_work_across_a_restart() {
    let home = shared_home();
    let daemon = home.start();
    let as_ = |id: &'static str, args: &[&str]| home.ok(&[&["--as", id], args].concat());
    // An agent shell sets AGENT_ID, and the flag must win over it.
    let run = |json: bool, args: &[&str]| {
        let mut command = home.command();
        command.env("AGENT_ID", "claude-one").arg("--supervisor");
        if json {
            command.arg("--json");
        }
        let out = command.args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
        String::from_utf8(out.stdout).unwrap()
    };
    let supervise = |args: &[&str]| serde_json::from_str::<Value>(&run(true, args)).unwrap();
    let earlier = as_(
        "claude-one",
        &[
            "delegate",
            "--repo",
            "service",
            "old work",
            "--objective",
            "old",
        ],
    );
    drop(daemon);
    // A home written before the supervisor existed holds no membership for it.
    rusqlite::Connection::open(home.0.path().join("state/mesh.sqlite3"))
        .unwrap()
        .execute(
            "DELETE FROM timeline_members WHERE member_id='@supervisor'",
            [],
        )
        .unwrap();
    let daemon = home.start();
    let listed = supervise(&["timeline", "list"]);
    assert_eq!(listed["timelines"][0]["id"], earlier["timeline_id"]);

    let opened = supervise(&[
        "timeline",
        "open",
        "ship it",
        "--evidence",
        "issue 11",
        "--audience",
        "claude-one",
    ]);
    let id = text(&opened, "timeline_id");
    supervise(&["timeline", "note", id, "start with the tests"]);
    let first = as_(
        "claude-one",
        &[
            "delegate",
            "--repo",
            "service",
            "write tests",
            "--timeline",
            id,
        ],
    );
    let second = as_(
        "claude-one",
        &["delegate", "agy-three", "write docs", "--timeline", id],
    );
    as_(
        "codex-two",
        &["reply", text(&first, "id"), "done\nbut one test fails"],
    );
    let item = |list: &Value, task: &Value| {
        let all = list["assignments"].as_array().unwrap();
        let found = all.iter().find(|a| a["task_id"] == task["id"]);
        found.cloned().unwrap()
    };
    let work = supervise(&["timeline", "work", id]);
    let reported = item(&work, &first);
    assert_eq!(reported["outcomes"][0]["summary"], "done");
    assert_eq!(reported["state"], "completed");
    assert_eq!(reported["unresolved"], true);
    let outcome = text(&reported["outcomes"][0], "event_id");
    let asked = supervise(&[
        "timeline",
        "review",
        id,
        "fix the test",
        "--decision",
        "changes-requested",
        "--reviewed",
        outcome,
    ]);
    let work = supervise(&["timeline", "work", id]);
    assert_eq!(item(&work, &first)["unresolved"], true);
    assert_eq!(item(&work, &first)["review"]["event_id"], asked["event_id"]);
    drop(daemon);
    let _daemon = home.start();

    let accepted = supervise(&[
        "timeline",
        "review",
        id,
        "good enough",
        "--decision",
        "accepted",
        "--reviewed",
        outcome,
        "--reviewed",
        text(&first, "event_id"),
    ]);
    let work = supervise(&["timeline", "work", id]);
    assert_eq!(work["counts"], json!({"assignments":2,"unresolved":1}));
    let judged = item(&work, &first);
    assert_eq!(judged["unresolved"], false);
    assert_eq!(judged["review"]["decision"], "accepted");
    assert_eq!(judged["review"]["author"], "@supervisor");
    assert_eq!(item(&work, &second)["unresolved"], true);
    assert_eq!(item(&work, &second)["state"], "submitted");
    let same = as_("codex-two", &["timeline", "work", id]);
    assert_eq!(same["assignments"], work["assignments"]);

    let page = supervise(&["timeline", "read", id]);
    assert_eq!(page["timeline"]["opener"], "@supervisor");
    let authors: Vec<_> = (page["events"].as_array().unwrap().iter())
        .map(|e| (text(e, "kind"), text(e, "author_type")))
        .collect();
    assert_eq!(
        authors,
        [
            ("opened", "supervisor"),
            ("note", "supervisor"),
            ("participant-added", "session"),
            ("assignment", "session"),
            ("participant-added", "session"),
            ("assignment", "session"),
            ("outcome", "session"),
            ("review", "supervisor"),
            ("review", "supervisor")
        ]
    );

    let tasks = supervise(&["timeline", "list", "--limit", "1"]);
    assert_eq!(
        tasks["timelines"],
        json!([{"id":id,"objective":"ship it",
        "opener":"@supervisor","created":tasks["timelines"][0]["created"]}])
    );
    let rest = supervise(&[
        "timeline",
        "list",
        "--limit",
        "1",
        "--page",
        text(&tasks, "next"),
    ]);
    assert_eq!(rest["timelines"][0]["id"], earlier["timeline_id"]);
    assert!(rest["next"].is_null());
    let open = supervise(&["timeline", "work", id, "--limit", "1"]);
    assert_eq!(open["assignments"], json!([item(&work, &second)]));
    let done = supervise(&[
        "timeline",
        "work",
        id,
        "--limit",
        "1",
        "--page",
        text(&open, "next"),
    ]);
    assert_eq!(done["assignments"], json!([judged]));
    assert_eq!(done["counts"], work["counts"]);
    assert!(done["next"].is_null());
    let printed = run(false, &["timeline", "work", id]);
    assert_eq!(
        shown(&printed, "review"),
        [format!(
            "{}  @supervisor accepted: good enough",
            text(&accepted, "event_id")
        )]
    );

    as_("agy-three", &["inbox"]);
    let docs = text(&second, "id");
    let waiting = as_(
        "agy-three",
        &[
            "question",
            "ask",
            docs,
            "which style?",
            "--respondent",
            "@supervisor",
        ],
    );
    let waiting = text(&waiting, "id");
    let rows = || {
        let mut rows = shared_rows(&home);
        rows.extend(select(&home, "SELECT 'agents '||count(*) FROM agents"));
        rows.extend(select(
            &home,
            "SELECT 'questions '||count(*)||' open '||ifnull(sum(state='open'),0) FROM questions",
        ));
        rows
    };
    let before = rows();
    assert_eq!(before[6], "questions 1 open 1");
    for args in [
        &["--supervisor", "send", "codex-two", "hi"][..],
        &["--supervisor", "inbox"],
        &["--supervisor", "stop"],
        &["--supervisor", "--as", "claude-one", "timeline", "list"],
        &["--supervisor", "question", "ask", docs, "why"],
        &["--supervisor", "question", "withdraw", waiting],
    ] {
        let out = home.output(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
        assert!(stderr(&out).contains("--supervisor"), "{args:?}");
    }
    home.fails(&["--as", "claude-one", "timeline", "open", "goal"]);
    home.fails(&[
        "--as",
        "claude-one",
        "timeline",
        "review",
        id,
        "ok",
        "--decision",
        "accepted",
        "--reviewed",
        outcome,
    ]);
    #[cfg(unix)]
    for (request, refusal) in [
        (
            json!({"op":"peer-add","supervisor":true,"id":"far","url":"http://127.0.0.1:9"}),
            "the supervisor acts only on shared tasks and questions",
        ),
        (
            json!({"op":"stop","supervisor":true}),
            "the supervisor acts only on shared tasks and questions",
        ),
        (
            json!({"op":"stop","agent":"@supervisor"}),
            "the supervisor has no mailbox and joins every shared task by itself",
        ),
        (
            json!({"op":"question-ask","supervisor":true,"assignment":docs,"text":"why",
                "event_id":"0d7c1f5e-2a4b-4c6d-8e9f-1a2b3c4d5e6f"}),
            "the supervisor acts only on shared tasks and questions",
        ),
        (
            json!({"op":"question-withdraw","supervisor":true,"id":waiting}),
            "the supervisor acts only on shared tasks and questions",
        ),
    ] {
        use std::io::{BufRead, BufReader, Write};
        let socket = home.0.path().join("state/agent.sock");
        let mut conn = std::os::unix::net::UnixStream::connect(socket).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        writeln!(conn, "{request}").unwrap();
        let mut line = String::new();
        BufReader::new(conn).read_line(&mut line).unwrap();
        let result: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(result, json!({"ok":false,"error":refusal}), "{line}");
    }
    assert_eq!(rows(), before);
    assert_eq!(
        supervise(&["timeline", "work", id])["counts"],
        work["counts"]
    );

    let recorded = || {
        select(
            &home,
            "SELECT 'events '||count(*) FROM timeline_events
             UNION ALL SELECT 'links '||count(*) FROM timeline_messages",
        )
    };
    let events = recorded();
    let private = as_("claude-one", &["delegate", "agy-three", "format it"]);
    as_("agy-three", &["inbox"]);
    let asked = as_(
        "agy-three",
        &["question", "ask", text(&private, "id"), "tabs or spaces?"],
    );
    assert!(asked["timeline_id"].is_null(), "{asked}");
    let answered = as_(
        "claude-one",
        &["question", "answer", text(&asked, "id"), "spaces"],
    );
    assert_eq!(answered["state"], "answered");
    home.fails(&[
        "--as",
        "agy-three",
        "question",
        "ask",
        text(&private, "id"),
        "and you?",
        "--respondent",
        "@supervisor",
    ]);
    assert_eq!(recorded(), events);
    assert_eq!(rows()[6], "questions 2 open 1");
}

#[test]
fn shared_assignments_deliver_once_and_only_to_the_assignee() {
    let home = shared_home();
    let mut daemon = home.start();
    let as_ = |id: &'static str, args: &[&str]| home.ok(&[&["--as", id], args].concat());
    let event = "6f0c1a52-55d8-4a0e-9d0e-0f3f0f0a7f11";
    let open = |brief: &'static str| {
        home.output(&[
            "--as",
            "claude-one",
            "delegate",
            "--repo",
            "service",
            "work",
            "--objective",
            "goal",
            "--audience",
            "agy-three",
            "--brief",
            brief,
            "--event-id",
            event,
        ])
    };
    let mut results = vec![];
    for _ in 0..3 {
        let out = open("first");
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        results.push(serde_json::from_slice::<Value>(&out.stdout).unwrap());
        drop(daemon);
        daemon = home.start();
    }
    let first = &results[0];
    assert!(first["duplicate"].is_null());
    for repeat in &results[1..] {
        assert_eq!(repeat["duplicate"], true);
        for key in ["id", "timeline_id", "event_id"] {
            assert_eq!(repeat[key], first[key]);
        }
    }
    let one = [
        "timelines 1",
        "revisions 1",
        "events 2",
        "tasks 1",
        "messages 1",
    ];
    assert_eq!(shared_rows(&home), one);
    let conflict = open("second");
    assert_eq!(conflict.status.code(), Some(1));
    assert!(stderr(&conflict).contains("already used for a different request"));

    let id = text(first, "timeline_id");
    let dir = home.0.path();
    git(dir, &["init", "-q", "copy/service"]);
    join_in(&home, &dir.join("copy/service"), "codex", "four");
    for args in [
        &[
            "delegate",
            "--repo",
            "service",
            "work",
            "--objective",
            "ambiguous",
        ][..],
        &["delegate", "--repo", "service", "work", "--timeline", id],
    ] {
        home.fails(&[&["--as", "claude-one"], args].concat());
    }
    assert_eq!(shared_rows(&home), one);
    let joined = as_(
        "claude-one",
        &[
            "delegate",
            "--repo",
            "./copy/service",
            "work",
            "--timeline",
            id,
        ],
    );
    assert_eq!(joined["to"], "codex-four");
    let seen = as_("codex-four", &["timeline", "read", id]);
    let kinds: Vec<_> = seen["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| text(e, "kind"))
        .collect();
    assert_eq!(kinds, ["participant-added", "assignment"]);

    let second = as_(
        "claude-one",
        &["delegate", "agy-three", "review", "--timeline", id],
    );
    let mail = |id| as_(id, &["inbox", "--peek"]).as_array().unwrap().len();
    assert_eq!(
        (mail("claude-one"), mail("codex-two"), mail("agy-three")),
        (0, 1, 1)
    );
    let task = text(&second, "id");
    as_("agy-three", &["inbox"]);
    let outcome = as_(
        "agy-three",
        &[
            "timeline",
            "note",
            id,
            "review passed",
            "--assignment",
            task,
        ],
    );
    as_("agy-three", &["reply", task, "private-result"]);
    let page = as_("codex-two", &["timeline", "read", id]);
    let events = page["events"].as_array().unwrap();
    let [noted, answered] = &events[events.len() - 2..] else {
        panic!("{page}");
    };
    assert_eq!(noted["event_id"], outcome["event_id"]);
    assert_eq!(noted["text"], "review passed");
    assert_eq!(answered["text"], "private-result");
    assert_eq!(answered["to"], "claude-one");
    for last in [noted, answered] {
        assert_eq!(last["kind"], "outcome");
        assert_eq!(last["author"], "agy-three");
        assert_eq!(last["task_id"], task);
        assert_eq!(last["reply_to"], second["event_id"]);
        assert_eq!(last["state"], "completed");
    }
}

#[test]
fn a_session_in_another_checkout_joins_and_leaves_a_shared_task() {
    let home = shared_home();
    let _daemon = home.start();
    let dir = home.0.path();
    for path in ["docs", "first/api", "second/api"] {
        git(dir, &["init", "-q", path]);
        join_in(&home, &dir.join(path), "codex", &path.replace('/', "-"));
    }
    let as_ = |id: &'static str, args: &[&str]| home.ok(&[&["--as", id], args].concat());
    let opener = |args: &[&str]| as_("claude-one", args);
    let task = opener(&["delegate", "agy-three", "work", "--objective", "goal"]);
    let id = text(&task, "timeline_id");
    let before = shared_rows(&home);
    for args in [
        &["timeline", "add", id, "--repo", "api"][..],
        &["timeline", "add", id, "codex-docs"],
        &["timeline", "add", id, "--repo", "missing"],
    ] {
        home.fails(&[&["--as", "claude-one"], args].concat());
    }
    home.fails(&["--as", "agy-three", "timeline", "remove", id, "claude-one"]);
    assert_eq!(shared_rows(&home), before);

    as_("agy-three", &["timeline", "add", id, "--repo", "docs"]);
    assert_eq!(as_("codex-docs", &["inbox", "--peek"]), json!([]));
    let work = opener(&["delegate", "--repo", "docs", "write", "--timeline", id]);
    assert_eq!(work["to"], "codex-docs");
    as_("codex-docs", &["timeline", "note", id, "drafted"]);
    let remove = ["timeline", "remove", id, "codex-docs"];
    home.fails(&[&["--as", "claude-one"], &remove[..]].concat());
    as_("codex-docs", &["inbox"]);
    as_("codex-docs", &["reply", text(&work, "id"), "done"]);
    opener(&remove);
    home.fails(&["--as", "codex-docs", "timeline", "read", id]);
    home.fails(&["--as", "codex-docs", "timeline", "note", id, "late"]);
    let page = opener(&["timeline", "read", id]);
    assert_eq!(
        page["timeline"]["participants"],
        json!(["@supervisor", "agy-three", "claude-one"])
    );
    let events = page["events"].as_array().unwrap();
    let kinds: Vec<_> = events.iter().map(|e| text(e, "kind")).collect();
    assert_eq!(
        kinds,
        [
            "opened",
            "assignment",
            "participant-added",
            "assignment",
            "note",
            "outcome",
            "participant-removed"
        ]
    );
    assert_eq!(events[4]["author"], "codex-docs");
}

#[test]
fn reading_a_shared_task_leaves_mail_tasks_and_presence_unchanged() {
    let home = shared_home();
    let _daemon = home.start();
    let task = home.ok(&[
        "--as",
        "claude-one",
        "delegate",
        "--repo",
        "service",
        "work",
        "--objective",
        "goal",
    ]);
    let id = text(&task, "timeline_id");
    let state = || {
        select(
            &home,
            "SELECT id||seen||pending FROM messages
             UNION ALL SELECT id||state FROM tasks
             UNION ALL SELECT id||active||(profile->>'last_seen') FROM agents
             UNION ALL SELECT id||expires FROM presence",
        )
    };
    let read = |command: &[&str]| {
        let before = state();
        assert_eq!(before.len(), 8);
        (0..10)
            .filter(|_| {
                sleep(Duration::from_millis(110));
                home.ok(&[&["--no-start", "--as", "codex-two"], command].concat());
                state() != before
            })
            .count()
    };
    assert_eq!(read(&["timeline", "read", id]), 0);
    assert_eq!(read(&["timeline", "list"]), 0);
    assert_eq!(read(&["inbox", "--peek"]), 10);
}

#[cfg(unix)]
#[test]
fn passive_shared_updates_run_no_wake_command() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let dir = home.0.path();
    let command = dir.join("claude");
    std::fs::write(&command, "#!/bin/sh\necho \"$AGENT_ID\" >> wakes\n").unwrap();
    std::fs::set_permissions(command, std::fs::Permissions::from_mode(0o700)).unwrap();
    let _daemon = Daemon(
        home.command()
            .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
            .arg("daemon")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    while !home.output(&["--no-start", "list"]).status.success() {
        assert!(Instant::now() < deadline);
        sleep(Duration::from_millis(25));
    }
    for id in ["opener", "worker", "watcher"] {
        home.ok(&["register", id, "--wake", "claude"]);
    }
    let wakes = |expected: &[&str]| {
        loop {
            let log = std::fs::read_to_string(dir.join("wakes")).unwrap_or_default();
            let seen: Vec<_> = log.lines().collect();
            if seen == expected {
                return;
            }
            assert!(
                seen.len() < expected.len() && Instant::now() < deadline,
                "{seen:?}"
            );
            sleep(Duration::from_millis(25));
        }
    };
    let task = home.ok(&[
        "--as",
        "opener",
        "delegate",
        "worker",
        "work",
        "--objective",
        "goal",
    ]);
    let id = text(&task, "timeline_id");
    wakes(&["worker"]);
    home.ok(&["--as", "opener", "timeline", "add", id, "watcher"]);
    home.ok(&["--as", "worker", "timeline", "note", id, "progress"]);
    for _ in 0..10 {
        home.ok(&["--as", "watcher", "timeline", "read", id]);
    }
    sleep(Duration::from_millis(1500));
    wakes(&["worker"]);
    home.ok(&["--as", "worker", "send", "watcher", "question"]);
    wakes(&["worker", "watcher"]);
}

#[test]
fn questions_print_their_fields_and_the_next_page() {
    let home = shared_home();
    let _daemon = home.start();
    let as_ = |id: &'static str, args: &[&str]| home.ok(&[&["--as", id], args].concat());
    let plain = |id: &'static str, args: &[&str]| {
        let out = home
            .command()
            .args(["--as", id])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let task = as_("claude-one", &["delegate", "--repo", "service", "build it"]);
    let task = text(&task, "id");
    as_("codex-two", &["inbox"]);
    let first = as_(
        "codex-two",
        &["question", "ask", task, "which port?\x1b[2J"],
    );
    let second = as_("codex-two", &["question", "ask", task, "which host?"]);

    let printed = plain("claude-one", &["question", "show", text(&first, "id")]);
    assert_eq!(shown(&printed, "id"), [text(&first, "id")]);
    assert_eq!(shown(&printed, "task_id"), [task]);
    assert_eq!(shown(&printed, "text"), ["which port? [2J"]);
    assert_eq!(shown(&printed, "state"), ["open"]);
    assert_eq!(shown(&printed, "respondent"), ["claude-one"]);
    assert!(shown(&printed, "reply_id").is_empty(), "{printed}");

    let page = plain("claude-one", &["question", "list", "--limit", "1"]);
    assert_eq!(shown(&page, "id"), [text(&second, "id")]);
    assert_eq!(shown(&page, "text"), ["which host?"]);
    for raw in ["questions", "next"] {
        assert!(shown(&page, raw).is_empty(), "{page}");
    }
    let token = shown(&page, "Next page")[0]
        .strip_prefix("--page ")
        .unwrap();
    let rest = plain(
        "claude-one",
        &["question", "list", "--limit", "1", "--page", token],
    );
    assert_eq!(shown(&rest, "id"), [text(&first, "id")]);
    assert_eq!(shown(&rest, "text"), ["which port? [2J"]);
    assert!(shown(&rest, "Next page").is_empty(), "{rest}");
    assert_eq!(plain("agy-three", &["question", "list"]), "(none)\n");
}

#[test]
fn questions_of_an_assignment_are_answered_once_across_a_restart() {
    let home = shared_home();
    let daemon = home.start();
    let as_ = |id: &'static str, args: &[&str]| home.ok(&[&["--as", id], args].concat());
    let supervise = |args: &[&str]| home.ok(&[&["--supervisor"], args].concat());
    let refused = |args: &[&str], refusal: &str| {
        let out = home.output(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
        assert!(stderr(&out).contains(refusal), "{args:?}: {}", stderr(&out));
    };
    let assigned = as_(
        "claude-one",
        &[
            "delegate",
            "--repo",
            "service",
            "build it",
            "--objective",
            "ship",
        ],
    );
    let (task, timeline) = (text(&assigned, "id"), text(&assigned, "timeline_id"));
    refused(
        &["--as", "codex-two", "question", "ask", task, "too early"],
        "a question needs a working local assignment",
    );
    as_("codex-two", &["inbox"]);

    let port = as_("codex-two", &["question", "ask", task, "which port?"]);
    let retried = "8b0d2d4e-5f0a-4c53-9d0e-3f1f8d6f6a01";
    let host = as_(
        "codex-two",
        &[
            "question",
            "ask",
            task,
            "which host?",
            "--event-id",
            retried,
        ],
    );
    let again = as_(
        "codex-two",
        &[
            "question",
            "ask",
            task,
            "which host?",
            "--event-id",
            retried,
        ],
    );
    assert_eq!(again["duplicate"], true);
    refused(
        &[
            "--as",
            "codex-two",
            "question",
            "ask",
            task,
            "another",
            "--event-id",
            retried,
        ],
        "event ID already used for a different request",
    );
    let (port, host) = (text(&port, "id"), text(&host, "id"));
    assert_eq!(host, retried);
    for by in ["claude-one", "codex-two"] {
        let status = as_(by, &["status", task]);
        assert_eq!(status["state"], "working");
        let open: Vec<_> = (status["questions"].as_array().unwrap().iter())
            .map(|q| (text(q, "id"), text(q, "respondent"), text(q, "state")))
            .collect();
        assert_eq!(
            open,
            [(host, "claude-one", "open"), (port, "claude-one", "open")]
        );
    }
    let mail = as_("claude-one", &["inbox"]);
    let mail: Vec<_> = (mail.as_array().unwrap().iter())
        .map(|m| {
            (
                text(m, "id"),
                text(m, "kind"),
                text(m, "task_id"),
                text(m, "timeline_id"),
                text(m, "question_state"),
            )
        })
        .collect();
    assert_eq!(
        mail,
        [
            (port, "question", task, timeline, "open"),
            (host, "question", task, timeline, "open")
        ]
    );

    refused(
        &["--as", "agy-three", "question", "answer", port, "9090"],
        "unknown question",
    );
    let answered = as_("claude-one", &["question", "answer", port, "8080"]);
    assert_eq!(answered["state"], "answered");
    assert!(answered.get("duplicate").is_none(), "{answered}");
    let same = as_("claude-one", &["reply", port, "8080"]);
    assert_eq!(same["duplicate"], true);
    assert_eq!(same["reply_id"], answered["reply_id"]);
    refused(
        &["--as", "claude-one", "question", "answer", port, "9090"],
        "question already answered",
    );
    let replies = as_("codex-two", &["replies", port]);
    assert_eq!(replies.as_array().unwrap().len(), 1, "{replies}");
    assert_eq!(replies[0]["id"], answered["reply_id"]);
    assert_eq!(replies[0]["text"], "8080");
    assert_eq!(replies[0]["from"], "claude-one");

    refused(
        &["--as", "claude-one", "question", "withdraw", host],
        "unknown question",
    );
    assert_eq!(
        as_("codex-two", &["question", "withdraw", host])["state"],
        "withdrawn"
    );
    refused(
        &["--as", "claude-one", "question", "answer", host, "late"],
        "question is withdrawn",
    );

    let decision = as_(
        "codex-two",
        &[
            "question",
            "ask",
            task,
            "may I rename it?",
            "--respondent",
            "@supervisor",
        ],
    );
    let decision = text(&decision, "id");
    let waiting = supervise(&["question", "list", "--open"]);
    let waiting: Vec<_> = (waiting["questions"].as_array().unwrap().iter())
        .map(|q| text(q, "id"))
        .collect();
    assert_eq!(waiting, [decision]);
    let decided = supervise(&["question", "answer", decision, "yes"]);
    assert_eq!(decided["state"], "answered");
    let mail = as_("codex-two", &["inbox"]);
    let answers: Vec<_> = (mail.as_array().unwrap().iter())
        .map(|m| (text(m, "from"), text(m, "reply_to"), text(m, "text")))
        .collect();
    assert_eq!(
        answers,
        [
            ("claude-one", port, "8080"),
            ("@supervisor", decision, "yes")
        ]
    );
    assert_eq!(mail[1]["id"], decided["reply_id"]);
    refused(
        &[
            "--as",
            "codex-two",
            "reply",
            text(&decided, "reply_id"),
            "thanks",
        ],
        "the supervisor has no mailbox",
    );
    let pending = as_("codex-two", &["question", "ask", task, "anything else?"]);
    let pending = text(&pending, "id");

    let recorded = |home: &Home| {
        let page = home.ok(&["--supervisor", "timeline", "read", timeline]);
        let events: Vec<_> = (page["events"].as_array().unwrap().iter())
            .filter(|e| text(e, "kind").starts_with("question"))
            .cloned()
            .collect();
        (
            home.ok(&["--as", "codex-two", "question", "list"]),
            home.ok(&["--as", "claude-one", "question", "show", port]),
            home.ok(&["--supervisor", "question", "show", decision]),
            events,
        )
    };
    home.fails(&["--as", "agy-three", "timeline", "read", timeline]);
    let before = recorded(&home);
    drop(daemon);
    let _daemon = home.start();
    assert_eq!(recorded(&home), before);

    let (list, shown, _, events) = before;
    assert!(list["next"].is_null());
    let states: Vec<_> = (list["questions"].as_array().unwrap().iter())
        .map(|q| (text(q, "id"), text(q, "state")))
        .collect();
    assert_eq!(
        states,
        [
            (pending, "open"),
            (decision, "answered"),
            (host, "withdrawn"),
            (port, "answered")
        ]
    );
    assert_eq!(shown["reply_id"], answered["reply_id"]);
    assert_eq!(shown["requester"], "claude-one");
    assert_eq!(shown["asker"], "codex-two");
    let told: Vec<_> = (events.iter())
        .map(|e| {
            (
                text(e, "kind"),
                text(e, "author"),
                e["text"].as_str().unwrap_or_default(),
                e["question_state"].as_str().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            ("question", "codex-two", "which port?", "answered"),
            ("question", "codex-two", "which host?", "withdrawn"),
            ("question-answered", "claude-one", "8080", ""),
            ("question-withdrawn", "codex-two", "", ""),
            ("question", "codex-two", "may I rename it?", "answered"),
            ("question-answered", "@supervisor", "yes", ""),
            ("question", "codex-two", "anything else?", "open"),
        ]
    );
    assert_eq!(events[0]["event_id"], port);
    assert_eq!(events[0]["reply_to"], assigned["event_id"]);
    assert_eq!(events[2]["reply_to"], port);
    assert_eq!(events[2]["reply_id"], answered["reply_id"]);
    assert_eq!(events[5]["author_type"], "supervisor");
    assert_eq!(
        as_("claude-one", &["timeline", "work", timeline])["counts"],
        json!({"assignments":1,"unresolved":1})
    );

    assert_eq!(
        as_("codex-two", &["reply", task, "built"])["state"],
        "completed"
    );
    let closed = as_("codex-two", &["question", "show", pending]);
    assert_eq!(closed["state"], "closed");
    refused(
        &["--as", "claude-one", "question", "answer", pending, "no"],
        "question is closed",
    );
    refused(
        &["--as", "codex-two", "question", "ask", task, "too late"],
        "a question needs a working local assignment",
    );
    assert!(
        as_("claude-one", &["status", task])
            .get("questions")
            .is_none()
    );
    let after = as_("claude-one", &["timeline", "read", timeline]);
    let kinds = (after["events"].as_array().unwrap().iter())
        .filter(|e| text(e, "kind").starts_with("question"))
        .count();
    assert_eq!(kinds, events.len());
}
