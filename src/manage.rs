use crate::{integrations, login, private_home, wake::Providers};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, IsTerminal, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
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
        result["daemon_running"] = json!(
            tokio::net::UnixStream::connect(home.join("agent.sock"))
                .await
                .is_ok()
        );
        result["private_home"] = json!(
            home.symlink_metadata()
                .ok()
                .map(|m| m.is_dir() && m.permissions().mode() & 0o077 == 0)
        );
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

pub fn setup(
    home: &Path,
    scope: Option<&str>,
    mode: Option<&str>,
    startup: Option<&str>,
    yes: bool,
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
    let available = integrations::detect();
    let mut install = Vec::new();
    if interactive && !available.is_empty() {
        eprintln!("Detected CLIs: {}", available.join(", "));
        let choice = ask(
            "Install plugins from GitHub (space-separated CLI names or none)?",
            "none",
        )?;
        if choice != "none" {
            install = choice.split_whitespace().map(String::from).collect();
            integrations::run(true, false, &install, false, None)?;
        }
    }
    for (section, key, option, default, label) in [
        (
            "discovery",
            "scope",
            scope,
            "scope",
            "Discovery (workspace/local/remote, remote allows configured A2A peers)",
        ),
        (
            "notifications",
            "mode",
            mode,
            "notifications",
            "Notifications (passive/notify/autonomous, autonomous can start paid turns)",
        ),
        (
            "daemon",
            "startup",
            startup,
            "startup",
            "Start daemon (on-demand/login/manual)",
        ),
    ] {
        let current = old[default]
            .as_str()
            .context("missing configuration default")?;
        let selected = match option {
            Some(v) => v.to_owned(),
            None if interactive => ask(label, current)?,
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
    let apply = yes
        || (interactive
            && ask(
                &format!("Save {settings} and install {install:?}? (yes/no)"),
                "no",
            )? == "yes");
    if apply {
        private_home(home)?;
        let lock = fs::File::create(home.join("setup.lock"))?;
        lock.try_lock().context("another setup is running")?;
        ensure!(
            fs::read_to_string(&path).unwrap_or_default() == source && !path.is_symlink(),
            "config changed during setup"
        );
        let tmp = home.join(format!(".config-{}", Uuid::new_v4()));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        let mut save = || -> Result<()> {
            file.write_all(updated.as_bytes())?;
            file.sync_all()?;
            if settings["startup"] == "login" || old["startup"] == "login" {
                login::configure(settings["startup"] == "login", home)?;
            }
            fs::rename(&tmp, &path)?;
            Ok(())
        };
        if let Err(e) = save() {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        if !install.is_empty() {
            integrations::run(true, false, &install, true, None)
                .context("config saved but plugin installation failed")?;
        }
    }
    Ok(
        json!({"applied":apply,"config":path,"settings":settings,"plugins":install,
        "restart_required":apply && home.join("agent.sock").exists()}),
    )
}
