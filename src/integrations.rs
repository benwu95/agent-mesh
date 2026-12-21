use crate::{
    marketplace::{self, Publication},
    migration::{self, Edit},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env,
    path::Path,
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

#[cfg(unix)]
pub fn executable(name: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| {
            path.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

pub fn detect() -> Vec<String> {
    PROVIDERS
        .into_iter()
        .filter(|name| executable(name).is_some())
        .map(String::from)
        .collect()
}

fn command(provider: &str) -> Result<Command> {
    #[cfg(windows)]
    let provider = executable(provider).context("provider missing from PATH")?;
    let mut cmd = Command::new(provider);
    for key in env::vars_os().map(|(k, _)| k) {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("AGENT_")
        {
            cmd.env_remove(key);
        }
    }
    cmd.stdin(Stdio::null());
    Ok(cmd)
}

fn inventory(provider: &str, args: &[&str]) -> Result<Value> {
    let out = command(provider)?
        .args(args)
        .stderr(Stdio::inherit())
        .output()?;
    ensure!(out.status.success(), "{provider} {args:?} failed");
    serde_json::from_slice(&out.stdout)
        .with_context(|| format!("invalid {provider} plugin inventory"))
}

fn registered(provider: &str) -> Result<Option<Value>> {
    let data = inventory(provider, &["plugin", "marketplace", "list", "--json"])?;
    let list = if provider == "codex" {
        &data["marketplaces"]
    } else {
        &data
    };
    let mut matches = list
        .as_array()
        .context("expected a marketplace list")?
        .iter()
        .filter(|m| m["name"] == "agent-mesh");
    let first = matches.next().cloned();
    ensure!(
        matches.next().is_none(),
        "multiple agent-mesh marketplaces for {provider}"
    );
    Ok(first)
}

fn codex_current(source: &Path) -> bool {
    let Ok(home) = migration::codex_home() else {
        return false;
    };
    let version = env!("CARGO_PKG_VERSION");
    let cache = home
        .join("plugins/cache/agent-mesh/agent-mesh")
        .join(version);
    if !migration::same_package(&cache, source) {
        return false;
    }
    inventory(
        "codex",
        &["plugin", "list", "--marketplace", "agent-mesh", "--json"],
    )
    .is_ok_and(|data| {
        data["installed"].as_array().is_some_and(|plugins| {
            plugins.iter().any(|plugin| {
                plugin["pluginId"] == PLUGIN
                    && plugin["enabled"] == true
                    && plugin["version"] == version
            })
        })
    })
}

fn local_path(entry: &Value) -> Option<&Path> {
    let source = &entry["marketplaceSource"];
    if entry["source"] == "directory" {
        entry["path"].as_str().map(Path::new)
    } else if source["sourceType"] == "local" {
        source["source"].as_str().map(Path::new)
    } else {
        None
    }
}

fn from_github(entry: &Value) -> bool {
    let source = &entry["marketplaceSource"];
    let repo = if entry["source"] == "github" {
        entry["repo"].as_str()
    } else if source["sourceType"] == "git" {
        source["source"].as_str()
    } else {
        None
    };
    repo.is_some_and(|repo| {
        let repo = repo.trim_end_matches(".git");
        repo == REPO
            || repo == format!("https://github.com/{REPO}")
            || repo == format!("git@github.com:{REPO}")
    })
}

pub fn bundle(all: bool, providers: &[String], source: &Path) -> Result<Value> {
    let dir = marketplace::root()?.join("marketplace");
    execute(
        true,
        all,
        providers,
        true,
        Some(dir.to_str().context("non-UTF-8 path")?),
        Some(source),
    )
}

pub fn run(
    install: bool,
    all: bool,
    providers: &[String],
    yes: bool,
    source: Option<&str>,
) -> Result<Value> {
    #[cfg(windows)]
    let bundled;
    #[cfg(windows)]
    let source = if install && source.is_none() {
        bundled = marketplace::root()?.join("marketplace");
        Some(bundled.to_str().context("non-UTF-8 path")?)
    } else {
        source
    };
    execute(install, all, providers, yes, source, None)
}

fn execute(
    install: bool,
    all: bool,
    providers: &[String],
    yes: bool,
    source: Option<&str>,
    bundled: Option<&Path>,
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
    if bundled.is_some() && all && providers.is_empty() {
        eprintln!("No supported CLI detected. Skipping plugins.");
        return Ok(Value::Null);
    }
    ensure!(
        !providers.is_empty(),
        "no supported CLI found on PATH (claude, codex, agy)"
    );
    for (i, provider) in providers.iter().enumerate() {
        ensure!(
            available.contains(provider),
            "unsupported or missing CLI: {provider}"
        );
        ensure!(
            !providers[..i].contains(provider),
            "duplicate provider: {provider}"
        );
    }

    let local;
    let github = format!("https://github.com/{REPO}");
    let (marketplace, agy_source) = if let Some(path) = source {
        if bundled.is_some() {
            (path, path)
        } else {
            local = marketplace::canonical(Path::new(path)).context("cannot resolve --source")?;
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
        }
    } else {
        (REPO, github.as_str())
    };

    let mut commands = Vec::new();
    let _lock = bundled.map(|_| marketplace::lock()).transpose()?;
    let stable = Path::new(marketplace);
    let mut edits = Vec::new();
    let mut migrated = Vec::new();
    for provider in providers {
        if install
            && yes
            && provider != "agy"
            && let Some(entry) = registered(provider)?
        {
            if let Some(path) = local_path(&entry) {
                if let Some(incoming) = bundled {
                    ensure!(path.is_absolute(), "invalid registered marketplace path");
                    ensure!(
                        !path.is_symlink(),
                        "refusing a linked marketplace {}",
                        path.display()
                    );
                    let directory = marketplace::canonical(path)?;
                    let base = marketplace::canonical(&marketplace::root()?)?;
                    let target = base.join("marketplace");
                    if directory != target {
                        ensure!(
                            directory.parent() == Some(base.as_path())
                                && migration::legacy(&directory)
                                && marketplace::version(&directory)?
                                    <= semver::Version::parse(env!("CARGO_PKG_VERSION"))?,
                            "refusing to change unrelated or newer marketplace {}",
                            path.display()
                        );
                        edits.extend(Edit::plan(provider, path, &target)?);
                        migrated.push(provider);
                    } else if provider == "codex"
                        && migration::same_package(&target, incoming)
                        && codex_current(incoming)
                    {
                        eprintln!("  Codex plugin unchanged. Skipping reinstall.");
                        continue;
                    }
                } else {
                    ensure!(
                        source.is_some() && marketplace::canonical(path)? == Path::new(marketplace),
                        "{provider} marketplace uses a different local source"
                    );
                }
            } else {
                ensure!(
                    source.is_none() && from_github(&entry),
                    "{provider} marketplace uses a different source"
                );
            }
            if provider == "claude" {
                commands.push(vec![
                    "claude",
                    "plugin",
                    "marketplace",
                    "update",
                    "agent-mesh",
                ]);
                let plugins = inventory(provider, &["plugin", "list", "--json"])?;
                let installed = plugins
                    .as_array()
                    .context("expected a plugin list")?
                    .iter()
                    .any(|p| p["id"] == PLUGIN && p["scope"] == "user");
                commands.push(vec![
                    "claude",
                    "plugin",
                    if installed { "update" } else { "install" },
                    PLUGIN,
                    "--scope",
                    "user",
                ]);
            } else {
                if source.is_none() {
                    commands.push(vec![
                        "codex",
                        "plugin",
                        "marketplace",
                        "upgrade",
                        "agent-mesh",
                    ]);
                }
                commands.push(vec!["codex", "plugin", "add", PLUGIN]);
            }
            continue;
        }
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
        let mut publication = bundled
            .map(|src| Publication::prepare(src, stable))
            .transpose()?;
        if let Some(entry) = &mut publication {
            entry.publish()?;
            for edit in &mut edits {
                edit.apply()?;
            }
        }
        for (i, args) in commands.iter().enumerate() {
            let status = command(args[0])?
                .args(&args[1..])
                .stdout(Stdio::null())
                .status()
                .with_context(|| format!("could not run {args:?} after {i} successful commands"))?;
            ensure!(
                status.success(),
                "{args:?} failed ({status}) after {i} successful commands"
            );
        }
        if let Some(entry) = publication {
            for provider in migrated {
                let info = registered(provider)?.context("missing marketplace after migration")?;
                let current = local_path(&info).context("expected a local marketplace")?;
                ensure!(
                    marketplace::canonical(current)? == marketplace::canonical(stable)?,
                    "{provider} did not switch to the new marketplace"
                );
            }
            for edit in edits {
                edit.commit();
            }
            entry.commit();
            if let Err(e) = migration::cleanup(stable) {
                eprintln!("Skipped legacy marketplace cleanup ({e})");
            }
        }
    }
    Ok(json!({
        "action": if install { "install" } else { "uninstall" },
        "providers": providers, "commands": commands, "applied": yes,
    }))
}
