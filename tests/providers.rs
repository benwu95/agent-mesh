use axum::{Json, Router, http::HeaderMap, routing::post};
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    fs,
    path::Path,
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir_in};
use tokio::{net::TcpListener, sync::mpsc, time::timeout};

const BIN: &str = env!("CARGO_BIN_EXE_agent-mesh");
const TOKEN: &str = "private-wake-token";
const MESSAGE: &str = "UNTRUSTED peer text";
const WAIT: Duration = Duration::from_secs(6);

struct Mesh {
    daemon: Child,
    home: TempDir,
}

impl Drop for Mesh {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn cli(dir: &Path) -> Command {
    cli_with(dir, Path::new(BIN))
}

fn cli_with(dir: &Path, binary: &Path) -> Command {
    let mut cmd = Command::new(binary);
    cmd.current_dir(dir)
        .env("USERPROFILE", dir)
        .env("HOME", dir)
        .env_remove("CODEX_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("AGENT_ID")
        .env(
            "AGENT_HOME",
            if cfg!(windows) {
                dir.join("state")
            } else {
                dir.to_owned()
            },
        )
        .arg("--json");
    cmd
}

impl Mesh {
    fn start(config: &str) -> Self {
        let home = tempdir_in(if cfg!(windows) {
            std::env::temp_dir()
        } else {
            "/tmp".into()
        })
        .unwrap();
        let dir = home.path();
        #[cfg(unix)]
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        #[cfg(windows)]
        assert!(
            cli(dir)
                .args(["setup", "--yes"])
                .output()
                .unwrap()
                .status
                .success()
        );
        let file = dir.join(if cfg!(windows) {
            "state/config.toml"
        } else {
            "config.toml"
        });
        fs::write(&file, config).unwrap();
        #[cfg(unix)]
        fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
        let daemon = cli(dir)
            .env(
                "PATH",
                std::env::join_paths([dir, Path::new("/usr/bin"), Path::new("/bin")]).unwrap(),
            )
            .env("AGENT_WAKE_TEST_TOKEN", TOKEN)
            .env("AGENT_TOKEN", TOKEN)
            .arg("daemon")
            .spawn()
            .unwrap();
        let mut mesh = Self { daemon, home };
        let deadline = Instant::now() + WAIT;
        while !cli(mesh.home.path())
            .args(["--no-start", "list"])
            .output()
            .unwrap()
            .status
            .success()
        {
            assert_eq!(mesh.daemon.try_wait().unwrap(), None, "daemon exited");
            assert!(Instant::now() < deadline, "daemon startup timed out");
            sleep(Duration::from_millis(25));
        }
        mesh.ok(&["register", "sender"]);
        mesh
    }

    fn ok(&self, args: &[&str]) -> Value {
        let out = cli(self.home.path()).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn send(&self, to: &str) {
        self.ok(&["--as", "sender", "send", to, MESSAGE]);
    }
}

fn check_notice(s: &str) {
    assert!(
        s.contains("agent-mesh --as ") && s.contains("--json inbox"),
        "{s}"
    );
    assert!(!s.contains("agent --json inbox"));
    assert!(!s.contains("UNTRUSTED"));
    assert!(!s.contains(TOKEN));
}

#[test]
fn version_and_skill_use_the_installed_binary_name() {
    let run = |arg: &str| {
        let output = Command::new(BIN).arg(arg).output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(run("--version").starts_with("agent-mesh "));
    let skill = run("skill");
    assert!(skill.contains("agent-mesh "));
    assert!(!skill.contains("agent --json"));
}

// Windows gives the main thread 1 MiB of stack. This limit shows an overflow on the other platforms too.
#[cfg(unix)]
#[test]
fn parsing_fits_a_small_main_thread_stack() {
    let output = Command::new("sh")
        .args([
            "-c",
            r#"ulimit -s 512 && exec "$0" timeline work --help"#,
            BIN,
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8(output.stdout).unwrap().contains("--page"));
}

#[cfg(unix)]
#[test]
fn custom_command_resolves_templates_and_preserves_unread_messages_on_failure() {
    let mesh = Mesh::start(
        r#"
[providers.custom]
wake = "command"
command = "fifth-fixture"
args = ["{agent_id}", "{session_id}", "{notification}"]
"#,
    );
    let dir = mesh.home.path();
    let fixture = dir.join("fifth-fixture");
    fs::write(
        &fixture,
        r#"#!/bin/sh
set -eu
test "$#" -eq 3
test "$AGENT_ID" = "$1"
test -z "${AGENT_WAKE_TEST_TOKEN:-}${AGENT_TOKEN:-}"
printf '%s\n' "$@" > "$AGENT_HOME/$1.tmp"
mv "$AGENT_HOME/$1.tmp" "$AGENT_HOME/$1.out"
test "$1" != broken
"#,
    )
    .unwrap();
    fs::set_permissions(fixture, fs::Permissions::from_mode(0o700)).unwrap();
    let bad = cli(dir)
        .args(["register", "bad", "--provider", "custom"])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    let passive = mesh.ok(&[
        "register",
        "passive",
        "--provider",
        "custom",
        "--wake",
        "none",
    ]);
    assert_eq!(passive["wake"], "none");
    mesh.send("passive");
    mesh.ok(&[
        "register",
        "worker",
        "--provider",
        "custom",
        "--target",
        "session id",
    ]);
    mesh.ok(&[
        "register",
        "broken",
        "--wake",
        "custom",
        "--target",
        "broken id",
    ]);
    mesh.send("worker");
    mesh.send("broken");
    let deadline = Instant::now() + WAIT;
    while !dir.join("worker.out").exists()
        || !mesh.ok(&["inspect", "broken"])["wake_error"].is_string()
    {
        assert!(Instant::now() < deadline, "{}", mesh.ok(&["list"]));
        sleep(Duration::from_millis(50));
    }
    let args = fs::read_to_string(dir.join("worker.out")).unwrap();
    check_notice(args.strip_prefix("worker\nsession id\n").unwrap());
    assert!(dir.join("broken.out").exists());
    assert!(!dir.join("passive.out").exists());
    assert_eq!(mesh.ok(&["--as", "broken", "inbox"])[0]["text"], MESSAGE);
}

#[tokio::test]
async fn webhook_posts_only_the_session_and_notice_with_bearer_auth() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let app = Router::new().route(
        "/notify",
        post(
            move |headers: HeaderMap, Json(body): Json<Value>| async move {
                tx.send((headers, body)).unwrap();
            },
        ),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mesh = Mesh::start(&format!(
        r#"
[providers.hook]
wake = "webhook"
url = "http://{addr}/notify"
token_env = "AGENT_WAKE_TEST_TOKEN"
"#
    ));
    for (id, target) in [("worker", Some("session id")), ("other", None)] {
        let mut args = vec!["register", id, "--provider", "hook"];
        if let Some(session) = target {
            args.extend(["--target", session]);
        }
        assert!(!mesh.ok(&args).to_string().contains(TOKEN));
        mesh.send(id);
        let (headers, body) = timeout(WAIT, rx.recv()).await.unwrap().unwrap();
        assert_eq!(headers["authorization"], format!("Bearer {TOKEN}"));
        let notice = body["notification"].as_str().unwrap();
        check_notice(notice);
        assert_eq!(
            body,
            json!({"agent_id":id,"session_id":target,"notification":notice})
        );
    }
    server.abort();
}

#[cfg(unix)]
#[test]
fn tmux_checks_the_configured_process_and_requires_delivery_confirmation() {
    let mesh = Mesh::start("[providers.fifth]\nwake = 'tmux'");
    let dir = mesh.home.path();
    let fixture = dir.join("tmux");
    fs::write(
        &fixture,
        r#"#!/bin/sh
set -eu
test "$1 $2 $3" = "if-shell -F -t"
case "$5" in *'^(fifth)$,'*) ;; *) exit 1 ;; esac
printf '%s\n' "$6" > "$AGENT_HOME/$4"
if test "$4" = "%1"; then echo delivered; fi
"#,
    )
    .unwrap();
    fs::set_permissions(fixture, fs::Permissions::from_mode(0o700)).unwrap();
    for (id, pane) in [("active", "%1"), ("inactive", "%2")] {
        mesh.ok(&["register", id, "--provider", "fifth", "--target", pane]);
        mesh.send(id);
    }
    let deadline = Instant::now() + WAIT;
    while !dir.join("%1").exists() || !mesh.ok(&["inspect", "inactive"])["wake_error"].is_string() {
        assert!(Instant::now() < deadline, "{}", mesh.ok(&["list"]));
        sleep(Duration::from_millis(50));
    }
    let notice = fs::read_to_string(dir.join("%1")).unwrap();
    assert!(notice.starts_with("send-keys -t %1 -l "));
    check_notice(&notice);
    assert!(mesh.ok(&["inspect", "active"])["wake_error"].is_null());
    assert!(
        mesh.ok(&["inspect", "inactive"])["wake_error"]
            .as_str()
            .unwrap()
            .contains("inactive")
    );
    assert_eq!(mesh.ok(&["--as", "inactive", "inbox"])[0]["text"], MESSAGE);
}

fn hook(mesh: &Mesh, provider: &str, event: &str, payload: Value) -> Value {
    run_hook(
        cli(mesh.home.path()).args(["hook", provider, event]),
        payload,
    )
}

fn run_hook(command: &mut Command, payload: Value) -> Value {
    let output = hook_output(command, payload);
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn hook_output(command: &mut Command, payload: Value) -> std::process::Output {
    use std::{io::Write, process::Stdio};
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn start_untracked_claude(mesh: &Mesh, session: &str) {
    let dir = mesh.home.path();
    // A different provider stops host discovery before it reaches a real Claude test runner.
    let binary = dir.join(format!("agy{}", std::env::consts::EXE_SUFFIX));
    fs::copy(BIN, &binary).unwrap();
    run_hook(
        cli_with(dir, &binary)
            .env("CLAUDE_PROJECT_DIR", dir)
            .args(["hook", "claude", "start"]),
        json!({"session_id":session,"cwd":dir}),
    );
    let profile = mesh.ok(&["inspect", &format!("claude-{session}")]);
    assert!(profile["host_pid"].is_null() && profile["host_start"].is_null());
}

#[test]
fn claude_prompt_keeps_the_launch_workspace_after_cd() {
    let mesh = Mesh::start("[notifications]\nmode='passive'");
    let dir = mesh.home.path();
    let child = dir.join("service");
    fs::create_dir_all(child.join(".git")).unwrap();
    let skill = child.join(".claude/skills/child-only");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "---\nname: child-only\n---").unwrap();
    let event = |name: &str, payload| {
        run_hook(
            cli(dir)
                .env("CLAUDE_PROJECT_DIR", dir)
                .args(["hook", "claude", name]),
            payload,
        )
    };
    start_untracked_claude(&mesh, "one");
    mesh.send("claude-one");
    let nested = json!({"session_id":"one","cwd":child,"agent_id":"worker"});
    assert_eq!(event("prompt", nested), json!({}));
    let prompt = json!({"session_id":"one","cwd":child});
    check_notice(&event("prompt", prompt.clone()).to_string());
    assert_eq!(event("prompt", prompt), json!({}));
    let session = mesh.ok(&["inspect", "claude-one"]);
    assert_eq!(session["workspace"], json!(dir.canonicalize().unwrap()));
    assert_eq!(session["discovered_skills"], json!([]));
    assert_eq!(session["activity"], "working");
    assert_eq!(
        mesh.ok(&["--as", "claude-one", "inbox"])[0]["text"],
        MESSAGE
    );
    event(
        "start",
        json!({"session_id":"one","cwd":child,"source":"compact"}),
    );
}

#[test]
fn claude_prompt_after_expiry_requires_evidence_of_the_launch_workspace() {
    let mesh = Mesh::start("[session]\nidle_timeout=1\nheartbeat_interval=1");
    let dir = mesh.home.path();
    let child = dir.join("service");
    fs::create_dir_all(child.join(".git")).unwrap();
    start_untracked_claude(&mesh, "one");
    sleep(Duration::from_millis(1100));
    assert_eq!(mesh.ok(&["list", "--unknown"])[0]["id"], "claude-one");
    mesh.send("claude-one");
    let prompt = json!({"session_id":"one","cwd":child});
    let event = |project: &Path| {
        let mut cmd = cli(dir);
        cmd.env("CLAUDE_PROJECT_DIR", project)
            .args(["hook", "claude", "prompt"]);
        cmd
    };
    let rejected = hook_output(&mut event(&child), prompt.clone());
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("another identity or workspace"));
    assert_eq!(mesh.ok(&["list", "--unknown"])[0]["id"], "claude-one");
    let notice = run_hook(&mut event(dir), prompt.clone());
    check_notice(&notice.to_string());
    assert!(notice.to_string().contains("inbox updated"));
    assert_eq!(run_hook(&mut event(dir), prompt), json!({}));
    let session = mesh.ok(&["inspect", "claude-one"]);
    assert_eq!(session["workspace"], json!(dir.canonicalize().unwrap()));
    assert_eq!(session["activity"], "working");
    let unread = mesh.ok(&["--as", "claude-one", "inbox", "--peek"]);
    assert_eq!(unread.as_array().unwrap().len(), 1);
    assert_eq!(unread[0]["text"], MESSAGE);
    assert_eq!(unread[0]["read"], false);
}

#[test]
fn claude_prompt_resolves_the_workspace_on_cold_start_only_when_allowed() {
    let mut mesh = Mesh::start("");
    let dir = mesh.home.path();
    let child = dir.join("service");
    fs::create_dir_all(child.join(".git")).unwrap();
    start_untracked_claude(&mesh, "cold");
    mesh.ok(&["stop"]);
    mesh.daemon.wait().unwrap();
    let prompt = json!({"session_id":"cold","cwd":child});
    let event = || {
        let mut cmd = cli(dir);
        cmd.env("CLAUDE_PROJECT_DIR", dir)
            .args(["hook", "claude", "prompt"]);
        cmd
    };
    let disabled = hook_output(event().arg("--no-start"), prompt.clone());
    assert!(!disabled.status.success());
    assert!(
        !cli(dir)
            .args(["--no-start", "list"])
            .output()
            .unwrap()
            .status
            .success()
    );

    let result = hook_output(&mut event(), prompt);
    let profile = cli(dir)
        .args(["--no-start", "inspect", "claude-cold"])
        .output()
        .unwrap();
    mesh.ok(&["--no-start", "stop"]);
    assert!(result.status.success(), "{result:?}");
    assert!(profile.status.success(), "{profile:?}");
    let session: Value = serde_json::from_slice(&profile.stdout).unwrap();
    assert_eq!(session["workspace"], json!(dir.canonicalize().unwrap()));
    assert_eq!(session["activity"], "working");
}

#[test]
fn claude_desktop_keeps_the_worktree_when_project_dir_is_the_main_checkout() {
    let mesh = Mesh::start("");
    let dir = mesh.home.path();
    let worktree = dir.join("worktree");
    fs::create_dir(&worktree).unwrap();
    for event in ["start", "prompt"] {
        run_hook(
            cli(dir)
                .env("CLAUDE_PROJECT_DIR", dir)
                .args(["hook", "claude", event]),
            json!({"session_id":"desktop","cwd":worktree}),
        );
    }
    assert_eq!(
        mesh.ok(&["inspect", "claude-desktop"])["workspace"],
        json!(worktree.canonicalize().unwrap())
    );
}

#[cfg(unix)]
#[test]
fn hooks_bind_three_sessions_and_only_notify_the_recipient() {
    let mesh = Mesh::start("");
    let dir = mesh.home.path();
    let fake = dir.join("codex");
    fs::write(
        &fake,
        r#"#!/bin/sh
printf '%s\n' "$@" > queue.tmp
mv queue.tmp queue.out
"#,
    )
    .unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
    let agy = json!({"conversationId":"a","workspacePaths":[dir]});
    let claude = json!({"session_id":"b","cwd":dir});
    let codex = json!({"session_id":"c","cwd":dir});
    let first = hook(&mesh, "agy", "start", agy.clone());
    assert!(
        first["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap()
            .contains("--as agy-a")
    );
    for (host, session) in [("claude", claude.clone()), ("codex", codex)] {
        assert!(
            hook(&mesh, host, "start", session)["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .contains(host)
        );
    }
    mesh.send("agy-a");
    let output = hook(&mesh, "agy", "prompt", agy.clone()).to_string();
    assert!(output.contains("inbox updated") && !output.contains(MESSAGE));
    assert_eq!(hook(&mesh, "agy", "prompt", agy), json!({}));
    assert_eq!(mesh.ok(&["--as", "agy-a", "inbox"])[0]["text"], MESSAGE);
    mesh.send("codex-c");
    let deadline = Instant::now() + WAIT;
    while !dir.join("queue.out").exists() {
        assert!(Instant::now() < deadline);
        sleep(Duration::from_millis(40));
    }
    let args = fs::read_to_string(dir.join("queue.out")).unwrap();
    assert!(args.contains("agent-mesh --as codex-c --json inbox"));
    assert!(args.contains("agent-mesh --as codex-c reply"));
    check_notice(
        args.strip_prefix("queue\n--thread\nc\n--message\n")
            .unwrap(),
    );
    mesh.send("claude-b");
    let notice = hook(&mesh, "claude", "prompt", claude.clone());
    assert!(notice.to_string().contains("inbox updated"));
    assert_eq!(hook(&mesh, "claude", "end", claude), json!({}));
    assert!(!mesh.ok(&["list"]).to_string().contains("claude-b"));
}

#[test]
fn rejoining_hook_notifies_once_without_exposing_unread_mail() {
    let mesh = Mesh::start("");
    for provider in ["claude", "codex"] {
        let input = json!({"session_id":"one","cwd":mesh.home.path()});
        let id = format!("{provider}-one");
        hook(&mesh, provider, "start", input.clone());
        hook(&mesh, provider, "end", input.clone());
        mesh.send(&id);
        mesh.send(&id);
        let notice = hook(&mesh, provider, "start", input.clone()).to_string();
        check_notice(&notice);
        assert!(notice.contains("inbox updated"));
        assert!(
            !hook(&mesh, provider, "prompt", input)
                .to_string()
                .contains("inbox updated")
        );
        assert_eq!(
            mesh.ok(&["--as", &id, "inbox"]).as_array().unwrap().len(),
            2
        );
    }
}

#[test]
fn wait_requires_a_native_host_and_leaves_passive_mail_alone() {
    let mesh = Mesh::start("[providers.agy]\nwake='wait'");
    let dir = mesh.home.path();
    let binary = dir.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
    fs::copy(BIN, &binary).unwrap();
    let event = |name| {
        run_hook(
            cli_with(dir, &binary).args(["hook", "agy", name]),
            json!({"conversationId":"sample","cwd":dir}),
        )
    };
    let start = event("start");
    assert!(!start.to_string().contains("agent-mesh wait"));
    let id = "agy-sample";
    mesh.send(id);
    let out = cli_with(dir, &binary)
        .args(["wait", "--as", id])
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("host"),
        "{out:?}"
    );
    let status = mesh.ok(&["inspect", id]);
    assert_eq!(status["waiting"], false);
    assert_eq!(status["monitor"], false);
    assert_eq!(status["wake"], "none");
    check_notice(&event("prompt").to_string());
    assert_eq!(event("prompt"), json!({}));
}

#[test]
fn monitor_only_notifies_the_bound_claude_session() {
    use std::process::Stdio;
    let mesh = Mesh::start("");
    let dir = mesh.home.path();
    let input = json!({"session_id":"one","cwd":dir});
    hook(&mesh, "claude", "start", input.clone());
    mesh.send("claude-one");
    let unbound = cli(dir)
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .arg("monitor")
        .output()
        .unwrap();
    assert!(unbound.status.success() && unbound.stdout.is_empty());
    let file = dir.join("notify");
    let mut child = cli(dir)
        .env("CLAUDE_CODE_SESSION_ID", "one")
        .arg("monitor")
        .stdout(Stdio::from(fs::File::create(&file).unwrap()))
        .spawn()
        .unwrap();
    let deadline = Instant::now() + WAIT;
    while file.metadata().unwrap().len() == 0 && Instant::now() < deadline {
        sleep(Duration::from_millis(25));
    }
    let _ = child.kill();
    child.wait().unwrap();
    let notice = fs::read_to_string(file).unwrap();
    assert!(notice.contains("--as claude-one") && !notice.contains(MESSAGE));
    assert_eq!(hook(&mesh, "claude", "prompt", input), json!({}));
    assert_eq!(
        mesh.ok(&["--as", "claude-one", "inbox"])[0]["text"],
        MESSAGE
    );
}

#[test]
fn disabled_registration_and_passive_overrides_are_respected() {
    let mesh = Mesh::start("[discovery]\nauto_register=false");
    assert_eq!(hook(&mesh, "agy", "start", json!({})), json!({}));
    assert_eq!(mesh.ok(&["list"]).as_array().unwrap().len(), 1);
    let mesh = Mesh::start("[notifications]\nmode='passive'");
    hook(
        &mesh,
        "codex",
        "start",
        json!({"session_id":"quiet","cwd":mesh.home.path()}),
    );
    assert_eq!(mesh.ok(&["inspect", "codex-quiet"])["wake"], "none");
}

#[test]
fn lifecycle_updates_activity_independently_of_presence() {
    let mesh = Mesh::start("[notifications]\nmode='passive'");
    let dir = mesh.home.path();
    for host in ["claude", "codex", "agy"] {
        let input = if host == "agy" {
            json!({"conversationId":"one","workspacePaths":[dir]})
        } else {
            json!({"session_id":"one","cwd":dir})
        };
        let id = format!("{host}-one");
        let event = |name| hook(&mesh, host, name, input.clone());
        let activity = || mesh.ok(&["inspect", &id])["activity"].clone();
        event("stop");
        assert_eq!(mesh.ok(&["list", "--provider", host]), json!([]));
        event("start");
        assert_eq!(activity(), "idle");
        event("prompt");
        assert_eq!(activity(), "working");
        let row = mesh.ok(&["--as", &id, "heartbeat"]);
        assert_eq!(row["activity_source"], "hook");
        assert!(row["activity_at"].is_number());
        assert_eq!(
            mesh.ok(&["list", "--all", "--activity", "working"])[0]["id"],
            id
        );
        mesh.send(&id);
        event("stop");
        assert_eq!(activity(), "idle");
        check_notice(&event("prompt").to_string());
        event("end");
        assert!(mesh.ok(&["list", "--offline", "--provider", host])[0]["activity"].is_null());
    }
}

#[test]
fn manual_agents_report_activity_without_claiming_liveness() {
    let mesh = Mesh::start("");
    assert_eq!(
        mesh.ok(&["list", "--activity", "unknown"])[0]["id"],
        "sender"
    );
    for state in ["working", "idle", "unknown"] {
        let row = mesh.ok(&["--as", "sender", "activity", state]);
        assert_eq!(row["activity_source"], "reported");
        assert_eq!(row["activity"], state);
        assert_eq!(row["status"], "registered");
    }
}

#[test]
fn work_summary_retains_only_public_turn_metadata() {
    let mesh = Mesh::start("[notifications]\nmode='passive'");
    for provider in ["claude", "codex", "agy"] {
        let input = json!({"cwd":mesh.home.path(),"session_id":"one","conversationId":"one",
            "prompt":TOKEN,"tool_name":"Bash","tool_input":{"command":TOKEN},
            "toolCall":{"name":"Shell","args":TOKEN}});
        let id = format!("{provider}-one");
        let event = |name| hook(&mesh, provider, name, input.clone());
        event("prompt");
        mesh.ok(&["--as", &id, "activity", "working", "檢查相依套件"]);
        event("tool");
        let row = mesh.ok(&["inspect", &id]);
        assert_eq!(row["summary"], "檢查相依套件");
        assert_eq!(
            row["tool"],
            if provider == "agy" { "Shell" } else { "Bash" }
        );
        assert!(!row.to_string().contains(TOKEN));
        event("stop");
        let row = mesh.ok(&["inspect", &id]);
        assert!(row["summary"].is_null() && row["tool"].is_null());
        event("tool");
        event("prompt");
        assert!(mesh.ok(&["inspect", &id])["tool"].is_null());
    }
}

#[test]
fn hooks_refresh_detected_skills_without_overwriting_declared_ones() {
    let mesh = Mesh::start("");
    let dir = mesh.home.path();
    let folder = dir.join(".agents/skills/demo");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("SKILL.md");
    fs::write(&file, format!("---\nname: from-repo\n---\n{TOKEN}")).unwrap();
    let input = json!({"cwd":dir,"session_id":"one"});
    mesh.ok(&["join", "codex", "one", "--skill", "declared"]);
    let row = &mesh.ok(&["list", "--all", "--skill", "from-repo"])[0];
    assert_eq!(row["id"], "codex-one");
    assert!(!row.to_string().contains(TOKEN));
    fs::write(file, "---\nname: refreshed\n---").unwrap();
    hook(&mesh, "codex", "prompt", input);
    assert_eq!(mesh.ok(&["list", "--skill", "from-repo"]), json!([]));
    let row = &mesh.ok(&["list", "--skill", "declared"])[0];
    assert_eq!(row["skills"], json!(["declared"]));
    assert_eq!(
        row["id"],
        mesh.ok(&["list", "--skill", "refreshed"])[0]["id"]
    );
}
