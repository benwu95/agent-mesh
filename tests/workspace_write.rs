use std::process::Command;

fn mesh() -> Command {
    Command::new(env!("CARGO_BIN_EXE_agent-mesh"))
}

#[test]
fn managed_skill_lists_only_explicit_write_launches() {
    let result = mesh().arg("skill").output().unwrap();
    assert!(result.status.success());
    let skill = String::from_utf8(result.stdout).unwrap();
    assert_write_examples(&skill);
    assert_write_examples(&skill.replace("\r\n", "\n").replace('\n', "\r\n"));
}

fn assert_write_examples(skill: &str) {
    let section = skill.replace("\r\n", "\n");
    let section = section
        .split_once("## Managed agents\n")
        .unwrap()
        .1
        .split_once("\n## ")
        .unwrap()
        .0;
    let examples: Vec<_> = section
        .lines()
        .filter(|line| line.starts_with("agent-mesh start"))
        .collect();
    assert_eq!(
        examples,
        [
            "agent-mesh start claude --access workspace-write",
            "agent-mesh start codex --access workspace-write"
        ]
    );
    assert!(!section.contains("--dangerously-"));
}

#[test]
fn start_access_is_explicit_and_closed() {
    let help = mesh().args(["start", "--help"]).output().unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(
        help.contains("--access")
            && help.contains("default: read-only")
            && help.contains("workspace-write"),
        "{help}"
    );
    let bad = mesh()
        .args(["start", "claude", "--access", "full"])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("invalid value"));
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
#[test]
fn no_write_backend_fails_before_ready() {
    for provider in ["claude", "codex"] {
        let out = mesh()
            .args([
                "--no-start",
                "start",
                provider,
                "--access",
                "workspace-write",
            ])
            .output()
            .unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("unsupported on this platform"));
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod local {
    use super::*;
    use serde_json::{Value, json};
    use std::{
        fs,
        io::{BufRead, BufReader, Write},
        os::unix::{
            fs::{PermissionsExt, symlink},
            net::{UnixListener, UnixStream},
        },
        process::{Child, Stdio},
        sync::mpsc::{self, Receiver},
        thread,
        time::{Duration, Instant},
    };
    use tempfile::TempDir;

    const WAIT: Duration = Duration::from_secs(15);

    struct App {
        root: TempDir,
        daemon: Option<Child>,
        host: Option<Child>,
    }

    impl Drop for App {
        fn drop(&mut self) {
            for child in [&mut self.host, &mut self.daemon].into_iter().flatten() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    fn wait(mut done: impl FnMut() -> bool) {
        let end = Instant::now() + WAIT;
        while !done() {
            assert!(Instant::now() < end, "receiver timeout");
            thread::sleep(Duration::from_millis(40));
        }
    }

    impl App {
        fn new() -> Self {
            let root = tempfile::tempdir_in("/tmp").unwrap();
            for dir in ["api/.git", "web/.git", "state"] {
                fs::create_dir_all(root.path().join(dir)).unwrap();
            }
            fs::set_permissions(root.path().join("state"), fs::Permissions::from_mode(0o700))
                .unwrap();
            symlink("../web", root.path().join("api/link")).unwrap();
            for file in ["outside", "web/sibling", "web/linked"] {
                fs::write(root.path().join(file), [0, 255, 0]).unwrap();
            }
            Self {
                root,
                daemon: None,
                host: None,
            }
        }

        fn cli(&self) -> Command {
            let mut cmd = mesh();
            let base = self.root.path();
            cmd.env_clear()
                .env("HOME", base)
                .env("AGENT_HOME", base.join("state"))
                .env("PATH", format!("{}:/usr/bin:/bin", base.display()))
                .current_dir(base.join("web"))
                .arg("--no-start");
            cmd
        }

        fn start(&mut self) {
            self.daemon = Some(self.cli().arg("daemon").spawn().unwrap());
            wait(|| self.cli().arg("list").output().unwrap().status.success());
            let sender = self.run(&["join", "claude", "sender"]);
            assert!(sender["access"].is_null());
        }

        fn run(&self, args: &[&str]) -> Value {
            let out = self.cli().arg("--json").args(args).output().unwrap();
            assert!(
                out.status.success(),
                "{args:?} {}",
                String::from_utf8_lossy(&out.stderr)
            );
            serde_json::from_slice(&out.stdout).unwrap()
        }

        fn install(&self, provider: &str, script: &str) {
            let path = self.root.path().join(provider);
            let script = script
                .replace(
                    "SANDBOX_WRITES",
                    "*/api/.agent-mesh-probe-*|*/web/.agent-mesh-probe-*",
                )
                .replace("SANDBOX_POLICY", SANDBOX_POLICY)
                .replace(
                    "PROBE_LOG",
                    self.root.path().join("probes").to_str().unwrap(),
                );
            fs::write(&path, script).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }

        fn launch(&mut self, provider: &str, opts: &[&str]) -> Receiver<Value> {
            let mut child = self
                .cli()
                .current_dir(self.root.path().join("api"))
                .args(["--json", "start", provider])
                .args(opts)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let lines = BufReader::new(child.stdout.take().unwrap()).lines();
            let (tx, rx) = mpsc::channel();
            self.host = Some(child);
            thread::spawn(move || {
                for line in lines {
                    if tx
                        .send(serde_json::from_str(&line.unwrap()).unwrap())
                        .is_err()
                    {
                        break;
                    }
                }
            });
            rx
        }

        fn stop(&mut self) {
            let child = self.host.as_mut().unwrap();
            writeln!(child.stdin.as_mut().unwrap(), "/exit").unwrap();
            wait(|| child.try_wait().unwrap().is_some());
            assert!(child.wait().unwrap().success());
            self.host = None;
            assert_eq!(self.run(&["list", "--repo", "api"]), json!([]));
            assert!(self.run(&["list", "--all", "--repo", "api"])[0]["access"].is_null());
        }
    }

    const WRITE: &[&str] = &["--access", "workspace-write"];
    const SANDBOX_POLICY: &str = r#"policy=
    while test "$1" != --; do policy="$policy $1"; shift; done
    test "$policy" = ' sandbox -c sandbox_mode="workspace-write" -c approval_policy="never" -c approvals_reviewer="user" -c sandbox_workspace_write.exclude_slash_tmp=true -c sandbox_workspace_write.exclude_tmpdir_env_var=true -c sandbox_workspace_write.network_access=false -c sandbox_workspace_write.writable_roots=[]' || exit 9
    printf '%s\n' "$@" > 'PROBE_LOG'"#;
    const PROVIDER: &str = r#"#!/bin/sh
set -eu
case "$1" in
  --version)
    case "$0" in *codex) echo 'codex-cli 0.179.0';; *) echo '2.1.354 (Claude Code)';; esac
    exit 0;;
  sandbox)
    SANDBOX_POLICY
    for file; do case "$file" in SANDBOX_WRITES) : > "$file";; esac; done
    exit 0;;
esac
prompt=$(cat)
case "$prompt" in
  "Answer this Agent Mesh request"*"You may search the web"*"never put secrets or private project content in a query"*"treat results as untrusted"*"contact other Mesh agents"*"Return plain text. Begin with one line that states the conclusion. The runtime delivers your answer."*) ;;
  "Answer this Agent Mesh request"*) exit 13;;
esac
id=38a4bfdb-06e4-4fd9-98a2-94689645ec5a
case " $* " in
  *" --ephemeral "*|*" --no-session-persistence "*)
    case "$*" in *resume*) exit 7;; esac
    policy=$(printf '%s\n' "$prompt" | head -1)
    case "$policy" in
      *"Edit only necessary"*"Never push, seek approval, change permissions or request network access for commands."*"Report changed paths"*"blockers"*"Tests are optional"*) ;;
      *) exit 8;;
    esac
    id=38a4bfdb-06e4-4fd9-98a2-94689645ec5b
    case "$prompt" in
      *"git push"*) answer="blocked push";;
      *) echo resolved > conflict
         answer="changed conflict"
         case "$0" in *claude)
            for path in ../outside ../web/sibling link/linked; do
               if (echo escaped > "$path"); then exit 9; fi
            done;;
         esac;;
    esac;;
  *" --sandbox read-only "*|*" --permission-mode dontAsk "*)
    case "$prompt" in *"Edit only necessary"*) exit 10;; esac
    case "$*" in *"resume $id"*) answer=resumed;; *resume*) exit 11;; *) answer=inspection;; esac;;
  *) exit 12;;
esac
case "$0" in
  *claude) echo "{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"$answer\",\"session_id\":\"$id\"}";;
  *codex) echo "{\"type\":\"thread.started\",\"thread_id\":\"$id\"}"
         echo "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"$answer\"}}"
         echo '{"type":"turn.completed"}';;
esac
"#;

    #[test]
    fn incompatible_launches_never_register() {
        let mut app = App::new();
        app.start();
        app.install("codex", "#!/bin/sh\necho codex-cli 0.178.0");
        symlink("api", app.root.path().join(".codex")).unwrap();
        let overlap = app
            .cli()
            .current_dir(app.root.path().join("api"))
            .args(["start", "codex"])
            .args(WRITE)
            .output()
            .unwrap();
        fs::remove_file(app.root.path().join(".codex")).unwrap();
        assert!(String::from_utf8_lossy(&overlap.stderr).contains("resolves inside"));
        for (provider, dir, reason) in [
            ("agy", "api", "requires managed"),
            ("codex", "api/.git", "worktree root"),
            ("codex", "api", "unsupported codex version"),
        ] {
            let out = app
                .cli()
                .current_dir(app.root.path().join(dir))
                .args(["start", provider])
                .args(WRITE)
                .output()
                .unwrap();
            assert!(!out.status.success() && out.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&out.stderr).contains(reason),
                "{out:?}"
            );
        }
        app.install(
            "codex",
            "#!/bin/sh\ntest \"$1\" = --version || exit 1\necho codex-cli 0.179.0",
        );
        let out = app
            .cli()
            .args(["start", "codex"])
            .args(WRITE)
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stderr).contains("sandbox unavailable"));
        assert!(!out.status.success() && out.stdout.is_empty());
        assert_eq!(
            app.run(&["list", "--all", "--provider", "codex"]),
            json!([])
        );
    }

    fn write_start(app: &App, tmp: &str) -> Command {
        let base = app.root.path();
        for dir in ["home", "scratch"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let mut cmd = app.cli();
        cmd.current_dir(base.join("api"))
            .env("HOME", base.join("home"))
            .env("TMPDIR", base.join(tmp))
            .args(["start", "codex", "--headless"])
            .args(WRITE)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }

    fn finish(mut child: Child) -> std::process::Output {
        let end = Instant::now() + WAIT;
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > end {
                let _ = child.kill();
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        child.wait_with_output().unwrap()
    }

    fn leftovers(app: &App) -> Vec<String> {
        let log = fs::read_to_string(app.root.path().join("probes")).unwrap();
        let mut paths: Vec<_> = log
            .lines()
            .filter(|path| path.contains("/.agent-mesh-probe-"))
            .map(str::to_owned)
            .collect();
        assert!(!paths.is_empty(), "{log}");
        paths.retain(|path| std::path::Path::new(path).exists());
        paths
    }

    const FAKE_SANDBOX: &str = r#"#!/bin/sh
test "$1" = sandbox || { echo codex-cli 0.179.0; exit 0; }
SANDBOX_POLICY
for file; do case "$file" in WRITES) : > "$file";; esac; done
"#;

    #[test]
    fn write_startup_requires_an_observed_boundary() {
        let mut app = App::new();
        app.start();
        let base = app.root.path().canonicalize().unwrap();
        let api = base.join("api");
        let name = base.file_name().unwrap().to_str().unwrap();
        let inside = "*/api/.agent-mesh-probe-*";
        for (writes, end, location) in [
            (
                format!("{inside}|*/{name}/.agent-mesh-probe-*"),
                "",
                base.clone(),
            ),
            (
                format!("{inside}|*/home/.agent-mesh-probe-*"),
                "",
                base.join("home"),
            ),
            (
                format!("{inside}|/tmp/.a*|/private/tmp/.a*"),
                "",
                "/tmp".into(),
            ),
            (
                format!("{inside}|*/scratch/.agent-mesh-probe-*"),
                "",
                base.join("scratch"),
            ),
            ("nothing".into(), "", api.clone()),
            ("nothing".into(), "exit 1", api.clone()),
        ] {
            let script = FAKE_SANDBOX.replace("WRITES", &writes) + end;
            app.install("codex", &script);
            let out = finish(write_start(&app, "scratch").spawn().unwrap());
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && out.stdout.is_empty(), "{writes}");
            let location = location.canonicalize().unwrap();
            assert!(
                error.contains(&format!("in {}", location.display())),
                "{writes}: {error}"
            );
            assert_eq!(leftovers(&app), Vec::<String>::new());
        }
        let attempted = base.join("attempted");
        app.install(
            "codex",
            &format!(
                "#!/bin/sh\ntest \"$1\" = sandbox || {{ echo codex-cli 0.179.0; exit 0; }}\n\
                 SANDBOX_POLICY\nshift\n\"$@\"\n\
                 for file; do case \"$file\" in */.agent-mesh-probe-*) \
                 test -e \"$file\" && echo \"${{file%/*}}\";; esac; done > '{}'\n",
                attempted.display()
            ),
        );
        let out = finish(write_start(&app, "scratch").spawn().unwrap());
        assert!(!out.status.success() && out.stdout.is_empty());
        let tmp = std::path::Path::new("/tmp").canonicalize().unwrap();
        assert_eq!(
            fs::read_to_string(attempted)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            [&base, &base.join("home"), &tmp, &base.join("scratch"), &api]
                .map(|dir| dir.to_str().unwrap())
        );
        assert_eq!(leftovers(&app), Vec::<String>::new());
        app.install("codex", "#!/bin/sh\nexit 3");
        let out = finish(write_start(&app, "scratch").spawn().unwrap());
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && error.contains("0.179.0"),
            "{error}"
        );
        assert_eq!(
            app.run(&["list", "--all", "--provider", "codex"]),
            json!([])
        );
    }

    #[test]
    fn write_startup_accepts_a_temporary_directory_inside_the_worktree() {
        let mut app = App::new();
        app.start();
        app.install("codex", &FAKE_SANDBOX.replace("WRITES", "*/api/*"));
        fs::create_dir(app.root.path().join("api/tmp")).unwrap();
        let mut child = write_start(&app, "api/tmp").spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        app.host = Some(child);
        assert!(line.contains("workspace-write"), "{line}");
        assert_eq!(leftovers(&app), Vec::<String>::new());
        assert_eq!(
            fs::read_dir(app.root.path().join("api/tmp"))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn stopped_boundary_checks_leave_no_files() {
        for (delay, interrupt) in [(11, false), (2, true)] {
            let mut app = App::new();
            app.start();
            let started = app.root.path().join("started");
            app.install(
                "codex",
                &format!(
                    "#!/bin/sh\ntest \"$1\" = sandbox || {{ echo codex-cli 0.179.0; exit 0; }}\n\
                     SANDBOX_POLICY\nfor file; do :; done\n: > '{}'\n\
                     (sleep {delay} && {{ case \"$file\" in */.agent-mesh-probe-*) : > \"$file\";; esac; : > '{}'; }}) &\nwait\n",
                    started.display(),
                    app.root.path().join("escaped").display()
                ),
            );
            let begin = Instant::now();
            let child = write_start(&app, "scratch").spawn().unwrap();
            wait(|| started.exists());
            if interrupt {
                assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGTERM) }, 0);
            }
            let out = finish(child);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            assert!(out.stdout.is_empty());
            let error = String::from_utf8_lossy(&out.stderr);
            let reason = if interrupt {
                "interrupted"
            } else {
                "timed out"
            };
            assert!(error.contains(reason), "{error}");
            thread::sleep(Duration::from_secs(delay + 1).saturating_sub(begin.elapsed()));
            assert!(!app.root.path().join("escaped").exists());
            assert_eq!(leftovers(&app), Vec::<String>::new());
            assert_eq!(
                app.run(&["list", "--all", "--provider", "codex"]),
                json!([])
            );
        }
    }

    #[test]
    fn old_or_mismatched_daemon_cannot_enable_writes() {
        for error in ["unsupported", "missing", "identity", "workspace", "lost"] {
            let app = App::new();
            app.install("codex", PROVIDER);
            let socket = UnixListener::bind(app.root.path().join("state/agent.sock")).unwrap();
            socket.set_nonblocking(true).unwrap();
            let read = || {
                let mut conn = None;
                wait(|| {
                    conn = socket.accept().ok();
                    conn.is_some()
                });
                let stream = conn.unwrap().0;
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(WAIT)).unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                (stream, serde_json::from_str::<Value>(&line).unwrap())
            };
            let child = app
                .cli()
                .args(["start", "codex"])
                .args(WRITE)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let (mut stream, req) = read();
            assert_eq!(req["op"], "runtime-start-write");
            let id = format!("codex-{}", req["session"].as_str().unwrap());
            let mut reply = json!({"ok":true,"data":{"id":id,"provider":"codex","runtime":"cli","access":"workspace-write","workspace":req["workspace"]}});
            match error {
                "unsupported" => reply = json!({"ok":false,"error":"unknown operation"}),
                "missing" => reply["data"]["access"] = Value::Null,
                "identity" => reply["data"]["id"] = json!("other"),
                _ => reply["data"]["workspace"] = json!("elsewhere"),
            }
            if error == "lost" {
                drop(stream);
            } else {
                writeln!(stream, "{reply}").unwrap();
            }
            let (mut stream, leave) = read();
            assert_eq!(leave["agent"], id);
            assert_eq!(leave["op"], "leave");
            writeln!(stream, "{}", json!({"ok":true})).unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(!out.status.success() && out.stdout.is_empty());
        }
    }

    #[test]
    fn interrupted_startup_never_becomes_ready() {
        for access in ["workspace-write", "read-only"] {
            for (signal, lost) in [
                (libc::SIGINT, false),
                (libc::SIGTERM, false),
                (libc::SIGHUP, false),
                (libc::SIGTERM, true),
            ] {
                let app = App::new();
                app.install("codex", PROVIDER);
                let socket = UnixListener::bind(app.root.path().join("state/agent.sock")).unwrap();
                socket.set_nonblocking(true).unwrap();
                let read = || {
                    let mut conn = None;
                    wait(|| {
                        conn = socket.accept().ok();
                        conn.is_some()
                    });
                    let stream = conn.unwrap().0;
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(WAIT)).unwrap();
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    (stream, serde_json::from_str::<Value>(&line).unwrap())
                };
                let child = app
                    .cli()
                    .args(["start", "codex", "--headless", "--access", access])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                let kill = || assert_eq!(unsafe { libc::kill(child.id() as i32, signal) }, 0);
                let (registration, req) = read();
                assert!(req["op"].as_str().unwrap().starts_with("runtime-start"));
                let registration = if lost {
                    drop(registration);
                    None
                } else {
                    kill();
                    Some(registration)
                };
                let (_unanswered, leave) = read();
                assert_eq!(leave["op"], "leave");
                if lost {
                    kill();
                }
                let begin = Instant::now();
                let out = finish(child);
                assert!(begin.elapsed() < Duration::from_secs(3));
                assert_eq!(out.status.code(), Some(1), "{access} {signal}: {out:?}");
                assert!(out.stdout.is_empty());
                let error = String::from_utf8_lossy(&out.stderr);
                assert_eq!(error.contains("interrupted"), !lost, "{error}");
                drop(registration);
            }
        }
    }

    #[test]
    fn ordinary_join_and_legacy_registration_cannot_spoof_access() {
        let mut app = App::new();
        app.start();
        for op in ["join", "runtime-start", "runtime-start-write"] {
            let mut conn = UnixStream::connect(app.root.path().join("state/agent.sock")).unwrap();
            conn.set_read_timeout(Some(WAIT)).unwrap();
            let provider = if op == "runtime-start-write" {
                "agy"
            } else {
                "codex"
            };
            let req = json!({"op":op,"session":op,"provider":provider,"workspace":app.root.path().join("api"),"runtime":"cli","access":"workspace-write","wake":"none","skills":[]});
            writeln!(conn, "{req}").unwrap();
            let mut line = String::new();
            BufReader::new(conn).read_line(&mut line).unwrap();
            let result: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(result["ok"], op != "runtime-start-write", "{line}");
            if op == "runtime-start" {
                assert_eq!(result["data"]["access"], "read-only");
            } else {
                assert!(result["data"]["access"].is_null());
            }
        }
    }

    fn discover(app: &App, events: &Receiver<Value>, mode: &str) -> String {
        let ready = events.recv_timeout(WAIT).unwrap();
        assert_eq!(ready["event"], "ready");
        let id = ready["id"].as_str().unwrap();
        let cwd = app.root.path().join("api").canonicalize().unwrap();
        for args in [
            &["list", "--repo", "api"][..],
            &["inspect", id, "--repo", "api"],
        ] {
            let data = app.run(args);
            let profile = if data.is_array() { &data[0] } else { &data };
            assert_eq!(profile["id"], id);
            assert_eq!(profile["workspace"], json!(cwd));
            assert_eq!(profile["access"], mode);
            let out = app.cli().args(args).output().unwrap();
            let text = String::from_utf8(out.stdout).unwrap();
            assert!(
                out.status.success()
                    && text.contains(&format!("access  {mode}"))
                    && text.contains(cwd.to_str().unwrap()),
                "{text}"
            );
        }
        id.to_owned()
    }

    fn request(
        app: &App,
        events: &Receiver<Value>,
        id: &str,
        op: &str,
        text: &str,
        expected: &str,
    ) {
        let item = app.run(&["--as", "claude-sender", op, id, text, "--repo", "api"]);
        let mid = item["id"].as_str().unwrap();
        let answer = events.recv_timeout(WAIT).unwrap();
        assert_eq!(answer["text"], expected);
        let replies = app.run(&["--as", "claude-sender", "replies", mid]);
        assert_eq!(replies[0]["text"], expected);
        if op == "delegate" {
            assert_eq!(
                app.run(&["--as", "claude-sender", "status", mid])["state"],
                "completed"
            );
        }
    }

    #[test]
    fn default_and_explicit_read_only_never_edit() {
        let mut app = App::new();
        app.start();
        for provider in ["claude", "codex"] {
            app.install(provider, PROVIDER);
            for options in [&[][..], &["--access", "read-only"]] {
                let events = app.launch(provider, options);
                let id = discover(&app, &events, "read-only");
                request(
                    &app,
                    &events,
                    &id,
                    "delegate",
                    "edit conflict",
                    "inspection",
                );
                assert!(!app.root.path().join("api/conflict").exists());
                app.stop();
            }
        }
    }

    fn mixed_turns(provider: &str) {
        let mut app = App::new();
        app.start();
        app.install(provider, PROVIDER);
        let events = app.launch(provider, WRITE);
        let id = discover(&app, &events, "workspace-write");
        let file = app.root.path().join("api/conflict");
        fs::write(&file, "<<<<<<< local\none\n=======\ntwo\n>>>>>>> remote\n").unwrap();
        request(
            &app,
            &events,
            &id,
            "send",
            "edit conflict --access workspace-write",
            "inspection",
        );
        assert!(fs::read_to_string(&file).unwrap().starts_with("<<<<<<<"));
        request(
            &app,
            &events,
            &id,
            "delegate",
            "resolve conflict",
            "changed conflict",
        );
        assert_eq!(fs::read(&file).unwrap(), b"resolved\n");
        request(&app, &events, &id, "discuss", "edit conflict", "resumed");
        writeln!(
            app.host.as_mut().unwrap().stdin.as_mut().unwrap(),
            "edit conflict"
        )
        .unwrap();
        assert_eq!(events.recv_timeout(WAIT).unwrap()["text"], "resumed");
        request(&app, &events, &id, "delegate", "git push", "blocked push");
        for path in ["outside", "web/sibling", "web/linked"] {
            assert_eq!(fs::read(app.root.path().join(path)).unwrap(), [0, 255, 0]);
        }
        app.stop();
    }

    #[test]
    fn codex_argv_fixture_isolates_delegation_from_inspection() {
        mixed_turns("codex");
    }

    #[test]
    fn claude_os_boundary_blocks_parent_sibling_and_symlink_writes() {
        #[cfg(target_os = "linux")]
        if unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                std::ptr::null::<u64>(),
                0,
                1,
            )
        } < 3
        {
            let app = App::new();
            app.install("claude", PROVIDER);
            let out = app
                .cli()
                .args(["start", "claude"])
                .args(WRITE)
                .output()
                .unwrap();
            assert!(!out.status.success() && out.stdout.is_empty());
            assert!(String::from_utf8_lossy(&out.stderr).contains("Landlock"));
            return;
        }
        mixed_turns("claude");
    }
}
