#![cfg(unix)]
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

fn fixture(providers: &[&str]) -> TempDir {
    let dir = tempdir().unwrap();
    for provider in providers {
        let file = dir.path().join(provider);
        fs::write(
            &file,
            r#"#!/bin/sh
set -eu
test -z "${AGENT_TOKEN:-}${AGENT_PEER_TEST_TOKEN:-}"
printf '%s' "${0##*/}" >> "$HOME/calls"
printf '|%s' "$@" >> "$HOME/calls"
printf '\n' >> "$HOME/calls"
if [ "$3" = list ]; then
    case "$0" in
        *claude) echo "$CLAUDE_LIST" ;;
        *codex) echo "$CODEX_LIST" ;;
    esac
elif [ "$2" = list ]; then
    echo '[{"id":"agent-mesh@agent-mesh","scope":"user"}]'
fi
test "${FAIL:-}" != "${0##*/}"
"#,
        )
        .unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
    }
    dir
}

fn cli(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-mesh"));
    cmd.current_dir(dir)
        .env_clear()
        .env("HOME", dir)
        .env("PATH", dir)
        .env("AGENT_HOME", dir.join("state"))
        .env("CLAUDE_LIST", "[]")
        .env("CODEX_LIST", r#"{"marketplaces":[]}"#)
        .env("AGENT_TOKEN", "test-secret")
        .env("AGENT_PEER_TEST_TOKEN", "test-secret")
        .arg("--json");
    cmd
}

fn run(dir: &Path, args: &[&str]) -> Value {
    let out = cli(dir).args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn bundle_installs_without_providers_but_explicit_plugin_requests_fail() {
    let home = fixture(&[]);
    let dir = home.path();
    let binary = dir.join(".local/bin/agent-mesh");
    for args in [["install-bundle", "codex"], ["install", "--all"]] {
        let out = cli(dir).args(args).output().unwrap();
        assert!(!out.status.success(), "{args:?}");
        assert!(!binary.exists());
    }
    let out = cli(dir).args(["install-bundle", "--all"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(binary.is_file());
    assert!(!dir.join(".local/share/agent-mesh/marketplace").exists());
}

#[test]
fn install_previews_before_running_only_detected_providers() {
    let home = fixture(&["claude", "codex", "agy"]);
    let dir = home.path();
    let plan = run(dir, &["install", "--all"]);
    assert_eq!(plan["applied"], false);
    assert_eq!(plan["providers"], json!(["claude", "codex", "agy"]));
    assert!(!dir.join("calls").exists());
    let applied = run(dir, &["install", "--all", "--yes"]);
    assert_eq!(applied["commands"], plan["commands"]);
    assert_eq!(applied["applied"], true);
    assert_eq!(
        fs::read_to_string(dir.join("calls")).unwrap(),
        "claude|plugin|marketplace|list|--json\n\
         codex|plugin|marketplace|list|--json\n\
         claude|plugin|install|agent-mesh|--marketplace|benwu95/agent-mesh\n\
         codex|plugin|marketplace|add|benwu95/agent-mesh\n\
         codex|plugin|add|agent-mesh@agent-mesh\n\
         agy|plugin|install|https://github.com/benwu95/agent-mesh\n"
    );
}

#[test]
fn existing_github_marketplaces_refresh_without_removing_plugins() {
    let home = fixture(&["claude", "codex"]);
    let output=cli(home.path())
        .env("CLAUDE_LIST",r#"[{"name":"agent-mesh","source":"github","repo":"benwu95/agent-mesh"}]"#)
        .env("CODEX_LIST",r#"{"marketplaces":[{"name":"agent-mesh","marketplaceSource":{"sourceType":"git","source":"https://github.com/benwu95/agent-mesh.git"}}]}"#)
        .args(["install","--all","--yes"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let calls = fs::read_to_string(home.path().join("calls")).unwrap();
    assert!(calls.contains("claude|plugin|marketplace|update|agent-mesh"));
    assert!(calls.contains("claude|plugin|update|agent-mesh@agent-mesh|--scope|user"));
    assert!(calls.contains("codex|plugin|marketplace|upgrade|agent-mesh"));
    assert!(calls.contains("codex|plugin|add|agent-mesh@agent-mesh"));
    assert!(!calls.contains("remove") && !calls.contains("uninstall"));
}

#[test]
fn reject_unrelated_sources_before_installing_any_plugin() {
    let home = fixture(&["claude", "codex"]);
    let output=cli(home.path())
        .env("CODEX_LIST",r#"{"marketplaces":[{"name":"agent-mesh","root":"/third-party","marketplaceSource":{"sourceType":"local","source":"/third-party"}}]}"#)
        .args(["install","--all","--yes"]).output().unwrap();
    assert!(!output.status.success());
    let calls = fs::read_to_string(home.path().join("calls")).unwrap();
    assert!(calls.lines().all(|line| line.ends_with("list|--json")));
}

#[test]
fn source_is_one_local_argument_and_uninstall_keeps_state() {
    let home = fixture(&["claude", "codex", "agy"]);
    let dir = home.path();
    let source = "local plugin;echo";
    fs::create_dir(dir.join(source)).unwrap();
    let path = dir.join(source).canonicalize().unwrap();
    let state = dir.join("state");
    fs::create_dir(&state).unwrap();
    fs::write(
        state.join("config.toml"),
        "[providers.example]\nwake = 'none'\n",
    )
    .unwrap();
    fs::write(state.join("mesh.sqlite3"), "history").unwrap();
    run(dir, &["install", "agy", "--source", source, "--yes"]);
    run(dir, &["uninstall", "claude", "codex", "--yes"]);
    assert_eq!(
        fs::read_to_string(dir.join("calls")).unwrap(),
        format!(
            "agy|plugin|install|{}\n\
            claude|plugin|uninstall|agent-mesh@agent-mesh|--keep-data\n\
            codex|plugin|remove|agent-mesh@agent-mesh\n",
            path.display()
        )
    );
    assert_eq!(
        fs::read_to_string(state.join("mesh.sqlite3")).unwrap(),
        "history"
    );
    assert_eq!(
        fs::read_to_string(state.join("config.toml")).unwrap(),
        "[providers.example]\nwake = 'none'\n"
    );
}

#[test]
fn preflights_selection_and_stops_on_native_failure() {
    let home = fixture(&["codex", "agy"]);
    let dir = home.path();
    fs::write(dir.join("claude"), "not executable").unwrap();
    assert_eq!(
        run(dir, &["uninstall", "--all"])["providers"],
        json!(["codex", "agy"])
    );
    for args in [
        &["install", "codex", "claude"][..],
        &["install", "codex", "codex"],
        &["install", "--all", "agy"],
        &["install", "codex", "--source", "missing"],
        &["uninstall"],
    ] {
        let out = cli(dir).args(args).arg("--yes").output().unwrap();
        assert!(!out.status.success(), "{args:?}");
    }
    assert!(!dir.join("calls").exists());
    let out = cli(dir)
        .env("FAIL", "codex")
        .args(["install", "--all", "--yes"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("codex"));
    assert_eq!(
        fs::read_to_string(dir.join("calls")).unwrap(),
        "codex|plugin|marketplace|list|--json\n"
    );
}

#[test]
fn setup_keeps_comments_and_private_providers_and_doctor_does_not_start_daemon() {
    use std::os::unix::fs::DirBuilderExt;
    let home = fixture(&["codex"]);
    let dir = home.path();
    let path = dir.join("state/config.toml");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(path.parent().unwrap())
        .unwrap();
    let original = "[discovery]\nscope='workspace' # keep\n[providers.custom]\nwake='command'\ncommand='tool'\nargs=['sensitive']\n";
    fs::write(&path, original).unwrap();
    assert_eq!(run(dir, &["setup", "--scope", "local"])["applied"], false);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let args = [
        "setup",
        "--scope",
        "local",
        "--notifications",
        "passive",
        "--startup",
        "manual",
        "--yes",
    ];
    assert_eq!(run(dir, &args)["applied"], true);
    let config = fs::read_to_string(&path).unwrap();
    assert!(config.contains("# keep") && config.contains("args=['sensitive']"));
    let value = run(dir, &["config"]);
    assert_eq!(value["notifications"], "passive");
    assert_eq!(value["scope"], "local");
    assert!(!value.to_string().contains("sensitive"));
    let doctor = run(dir, &["doctor"]);
    assert_eq!(doctor["daemon_running"], false);
    assert_eq!(doctor["available_cli"], json!(["codex"]));
    assert!(!dir.join("state/agent.sock").exists());
    assert!(
        !cli(dir)
            .args(["setup", "--scope", "unknown", "--yes"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(path).unwrap(), config);
}

#[test]
fn advanced_example_validates_and_login_can_be_removed() {
    let home = fixture(&[]);
    let dir = home.path();
    run(dir, &["setup", "--yes"]);
    fs::write(
        dir.join("state/config.toml"),
        include_str!("../examples/advanced.toml"),
    )
    .unwrap();
    assert_eq!(run(dir, &["config"])["providers"], json!(["agy", "claude"]));
    let unit = if cfg!(target_os = "macos") {
        dir.join("Library/LaunchAgents/io.github.benwu95.agent-mesh.plist")
    } else {
        dir.join(".config/systemd/user/agent-mesh.service")
    };
    run(dir, &["setup", "--startup", "login", "--yes"]);
    assert!(unit.exists());
    run(dir, &["setup", "--startup", "on-demand", "--yes"]);
    assert!(!unit.exists());
}
