use crate::{installer::Installer, integrations, login, private_home, wake::Providers};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, IsTerminal, Write},
    path::Path,
};
use toml_edit::{DocumentMut, Item};
use uuid::Uuid;

pub async fn inspect(home: &Path, doctor: bool) -> Result<Value> {
    let providers = Providers::load(home)?;
    let mut result = providers.summary();
    result["config"] = json!(home.join("config.toml"));
    if doctor {
        result["version"] = json!(env!("CARGO_PKG_VERSION"));
        result["available_cli"] = json!(integrations::detect());
        result["daemon_running"] = json!(crate::ipc::connect(home).await.is_ok());
        result["private_home"] = json!(crate::ipc::is_private(home).ok());
        result["needs_agent_token"] =
            json!(providers.listener().is_some() && std::env::var("AGENT_TOKEN").is_err());
    }
    Ok(result)
}

fn ask(label: &str, default: &str) -> Result<String> {
    eprint!("{label} [{default}] ");
    io::stderr().flush()?;
    let mut line = String::new();
    ensure!(io::stdin().read_line(&mut line)? > 0, "setup canceled");
    Ok(if line.trim().is_empty() {
        default.into()
    } else {
        line.trim().into()
    })
}

fn choose(label: &str, default: &str, choices: &[&str]) -> Result<String> {
    loop {
        let value = ask(&format!("{label} ({})", choices.join("/")), default)?;
        if choices.contains(&value.as_str()) {
            return Ok(value);
        }
        eprintln!("Choose one of {}", choices.join(", "));
    }
}

pub fn setup(
    home: &Path,
    scope: Option<&str>,
    mode: Option<&str>,
    startup: Option<&str>,
    yes: bool,
    installer: bool,
) -> Result<Value> {
    let path = home.join("config.toml");
    ensure!(!path.is_symlink(), "refusing to overwrite a config symlink");
    let source = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut doc = source.parse::<DocumentMut>()?;
    let old = Providers::parse(&source)?.summary();
    let interactive = !yes && io::stdin().is_terminal();
    let bundle = installer.then(Installer::new).transpose()?;
    ensure!(
        !installer || interactive || yes,
        "installer requires a terminal or --yes"
    );
    let available = integrations::detect();
    let mut install = Vec::new();
    if let Some(bundle) = &bundle {
        eprintln!(
            "Agent Mesh {}\nCLI     {}\nConfig  {}",
            env!("CARGO_PKG_VERSION"),
            bundle.binary.display(),
            path.display()
        );
        if available.is_empty() {
            eprintln!("No supported CLI detected. Skipping plugins.");
        }
    }
    if (interactive || installer) && !available.is_empty() {
        eprintln!("Detected CLIs: {}", available.join(", "));
        let default = if installer { "all" } else { "none" };
        loop {
            let choice = if interactive {
                ask("Plugins (all, none, or space-separated CLI names)", default)?
            } else {
                default.to_owned()
            };
            install = match choice.as_str() {
                "none" => break,
                "all" => available.clone(),
                _ => choice.split_whitespace().map(String::from).collect(),
            };
            match integrations::run(true, false, &install, false, None) {
                Ok(_) => break,
                Err(error) if interactive => {
                    eprintln!("{error}");
                    install.clear();
                }
                Err(error) => return Err(error),
            }
        }
    }
    let advanced = interactive
        && (!installer || choose("Setup", "quick", &["quick", "advanced"])? == "advanced");
    for (section, key, option, default, label, choices) in [
        (
            "discovery",
            "scope",
            scope,
            "scope",
            "Discovery (remote allows configured A2A peers)",
            &["workspace", "local", "remote"],
        ),
        (
            "notifications",
            "mode",
            mode,
            "notifications",
            "Notifications (autonomous can start paid turns)",
            &["passive", "notify", "autonomous"],
        ),
        (
            "daemon",
            "startup",
            startup,
            "startup",
            "Start daemon",
            &["on-demand", "login", "manual"],
        ),
    ] {
        let current = old[default]
            .as_str()
            .context("missing configuration default")?;
        let selected = match option {
            Some(v) => v.to_owned(),
            None if advanced => choose(label, current, choices)?,
            None if installer => current.to_owned(),
            None => continue,
        };
        if selected == current && doc.get(section).and_then(|s| s.get(key)).is_some() {
            continue;
        }
        let table = doc
            .entry(section)
            .or_insert(Item::Table(toml_edit::Table::new()))
            .as_table_like_mut()
            .context("invalid configuration section")?;
        let mut replacement = toml_edit::Value::from(selected);
        if let Some(original) = table.get(key).and_then(Item::as_value) {
            *replacement.decor_mut() = original.decor().clone();
        }
        table.insert(key, Item::Value(replacement));
    }
    let updated = doc.to_string();
    let settings = Providers::parse(&updated)?.summary();
    if interactive || installer {
        if let Some(bundle) = &bundle
            && !install.is_empty()
        {
            eprintln!("Source  {}", bundle.plugins.display());
        }
        eprintln!(
            "Plugins: {}\nDiscovery: {}   Notifications: {}   Startup: {}",
            if install.is_empty() {
                "none".into()
            } else {
                install.join(", ")
            },
            settings["scope"].as_str().unwrap_or_default(),
            settings["notifications"].as_str().unwrap_or_default(),
            settings["startup"].as_str().unwrap_or_default()
        );
    }
    let apply = yes
        || (interactive
            && matches!(
                ask("Apply these changes? (yes/no)", "no")?
                    .to_ascii_lowercase()
                    .as_str(),
                "yes" | "y"
            ));
    if apply {
        private_home(home)?;
        let lock = fs::File::create(home.join("setup.lock"))?;
        lock.try_lock().context("another setup is running")?;
        ensure!(
            fs::read_to_string(&path).unwrap_or_default() == source && !path.is_symlink(),
            "config changed during setup"
        );
        let exe = if let Some(bundle) = &bundle {
            bundle.apply(!install.is_empty())?;
            bundle.binary.canonicalize()?
        } else {
            std::env::current_exe()?
        };
        let tmp = home.join(format!(".config-{}", Uuid::new_v4()));
        let mut options = fs::OpenOptions::new();
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.create_new(true).write(true).open(&tmp)?;
        let mut save = || -> Result<()> {
            file.write_all(updated.as_bytes())?;
            file.sync_all()?;
            if settings["startup"] == "login" || old["startup"] == "login" {
                login::configure(settings["startup"] == "login", home, &exe)?;
            }
            fs::rename(&tmp, &path)?;
            Ok(())
        };
        if let Err(e) = save() {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        if !install.is_empty() {
            let local = bundle
                .as_ref()
                .map(|b| b.plugins.to_str().context("non-UTF-8 source path"))
                .transpose()?;
            integrations::run(true, false, &install, true, local)
                .context("config saved but plugin installation failed")?;
        }
        if let Some(bundle) = &bundle {
            bundle.finish(&install);
        }
    } else if installer {
        eprintln!("Canceled. No changes applied.");
    }
    Ok(
        json!({"applied":apply,"config":path,"settings":settings,"plugins":install,
        "restart_required":apply && crate::ipc::running(home)}),
    )
}
