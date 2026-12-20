use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
};

const PROVIDERS: [&str; 3] = ["claude", "codex", "agy"];
const REPO: &str = "benwu95/agent-mesh";
const PLUGIN: &str = "agent-mesh@agent-mesh";

pub fn detect() -> Vec<String> {
    let Some(path) = env::var_os("PATH") else {
        return Vec::new();
    };
    PROVIDERS
        .into_iter()
        .filter(|name| {
            env::split_paths(&path).any(|dir| {
                dir.join(name)
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        })
        .map(String::from)
        .collect()
}

pub fn run(
    install: bool,
    all: bool,
    providers: &[String],
    yes: bool,
    source: Option<&str>,
) -> Result<Value> {
    ensure!(
        all == providers.is_empty(),
        "choose either --all or one or more providers"
    );
    ensure!(
        install || source.is_none(),
        "--source is only valid for install"
    );
    let available = detect();
    let providers = if all { &available[..] } else { providers };
    ensure!(
        !providers.is_empty(),
        "no supported CLI found on PATH (claude, codex, agy)"
    );
    let local;
    let github = format!("https://github.com/{REPO}");
    let (marketplace, agy_source) = if let Some(path) = source {
        local = Path::new(path)
            .canonicalize()
            .context("cannot resolve --source")?;
        ensure!(local.is_dir(), "--source must be a local directory");
        ensure!(
            ![".git", ".tasks", "target"]
                .iter()
                .any(|name| local.join(name).exists()),
            "use a clean plugin source from scripts/package.sh"
        );
        let path = local.to_str().context("non-UTF-8 source path")?;
        (path, path)
    } else {
        (REPO, github.as_str())
    };

    let mut commands = Vec::new();
    for (i, provider) in providers.iter().enumerate() {
        ensure!(
            available.contains(provider),
            "unsupported or missing CLI: {provider}"
        );
        ensure!(
            !providers[..i].contains(provider),
            "duplicate provider: {provider}"
        );
        match (install, provider.as_str()) {
            (true, "claude") => commands.push(vec![
                "claude",
                "plugin",
                "install",
                "agent-mesh",
                "--marketplace",
                marketplace,
            ]),
            (true, "codex") => {
                commands.push(vec!["codex", "plugin", "marketplace", "add", marketplace]);
                commands.push(vec!["codex", "plugin", "add", PLUGIN]);
            }
            (true, "agy") => commands.push(vec!["agy", "plugin", "install", agy_source]),
            (false, "claude") => {
                commands.push(vec!["claude", "plugin", "uninstall", PLUGIN, "--keep-data"])
            }
            (false, "codex") => commands.push(vec!["codex", "plugin", "remove", PLUGIN]),
            (false, "agy") => commands.push(vec!["agy", "plugin", "uninstall", "agent-mesh"]),
            _ => unreachable!(),
        }
    }
    if yes {
        for (i, args) in commands.iter().enumerate() {
            let mut cmd = Command::new(args[0]);
            for (key, _) in env::vars_os() {
                if key.to_string_lossy().starts_with("AGENT_") {
                    cmd.env_remove(key);
                }
            }
            let status = cmd
                .args(&args[1..])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .status()
                .with_context(|| format!("could not run {args:?} after {i} successful commands"))?;
            ensure!(
                status.success(),
                "{args:?} failed ({status}) after {i} successful commands"
            );
        }
    }
    Ok(json!({
        "action": if install { "install" } else { "uninstall" },
        "providers": providers, "commands": commands, "applied": yes,
    }))
}
