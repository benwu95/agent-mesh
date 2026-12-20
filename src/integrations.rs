use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env,
    process::{Command, Stdio},
};

const PROVIDERS: [&str; 3] = ["claude", "codex", "agy"];
const REPO: &str = "benwu95/agent-mesh";
const PLUGIN: &str = "agent-mesh@agent-mesh";

#[cfg(windows)]
pub fn executable(name: &str) -> Option<std::path::PathBuf> {
    let path = std::path::Path::new(name);
    if path.components().count() != 1 {
        return None;
    }
    env::split_paths(&env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| {
            if path.extension().is_some() {
                return dir.join(path).is_file().then(|| dir.join(path));
            }
            ["exe", "cmd", "bat"]
                .into_iter()
                .map(|ext| dir.join(format!("{name}.{ext}")))
                .find(|p| p.is_file())
        })
}

pub fn detect() -> Vec<String> {
    #[cfg(windows)]
    let available = |name: &&str| executable(name).is_some();
    #[cfg(unix)]
    let Some(path) = env::var_os("PATH") else {
        return Vec::new();
    };
    #[cfg(unix)]
    let available = |name: &&str| {
        use std::os::unix::fs::PermissionsExt;
        env::split_paths(&path).any(|dir| {
            dir.join(name)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    };
    PROVIDERS
        .into_iter()
        .filter(available)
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
    #[cfg(windows)]
    let bundled;
    #[cfg(windows)]
    let source = if install && source.is_none() {
        bundled =
            env::current_exe()?.with_file_name(format!("plugin-{}", env!("CARGO_PKG_VERSION")));
        ensure!(
            bundled.is_dir(),
            "run install-local.ps1 from the Windows ZIP, or specify --source for a Windows plugin directory"
        );
        Some(bundled.to_str().context("non-UTF-8 plugin path")?)
    } else {
        source
    };
    let local;
    let github = format!("https://github.com/{REPO}");
    let (marketplace, agy_source) = if let Some(path) = source {
        #[cfg(windows)]
        let canonical = dunce::canonicalize(path);
        #[cfg(unix)]
        let canonical = std::path::Path::new(path).canonicalize();
        local = canonical.context("cannot resolve --source")?;
        ensure!(local.is_dir(), "--source must be a local directory");
        ensure!(
            ![".git", ".tasks", "target"]
                .iter()
                .any(|name| local.join(name).exists()),
            "use a clean plugin source from scripts/package.sh"
        );
        #[cfg(windows)]
        ensure!(
            !local.join("bin/agent-mesh").exists(),
            "use the Windows plugin directory from the ZIP"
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
            #[cfg(windows)]
            let program = executable(args[0]).context("provider missing from PATH")?;
            #[cfg(unix)]
            let program = args[0];
            let mut cmd = Command::new(program);
            for (key, _) in env::vars_os() {
                if key
                    .to_string_lossy()
                    .to_ascii_uppercase()
                    .starts_with("AGENT_")
                {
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
