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

fn ask(question: &str, hint: &str, default: &str) -> Result<String> {
    let terminal = io::stderr().is_terminal();
    let color = terminal
        && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        && std::env::var_os("TERM").is_none_or(|v| v != "dumb");
    let (accent, reset) = if color {
        ("\x1b[1;36m", "\x1b[0m")
    } else {
        ("", "")
    };
    eprintln!("\n{accent}? {question}{reset}");
    eprintln!("  {hint}");
    eprint!("  [Enter for {default}] {accent}>{reset} ");
    io::stderr().flush()?;
    let mut line = String::new();
    let read = io::stdin().read_line(&mut line)?;
    if !terminal {
        eprintln!();
    }
    ensure!(read > 0, "setup canceled");
    Ok(if line.trim().is_empty() {
        default.into()
    } else {
        line.trim().into()
    })
}

fn choose(question: &str, default: &str, choices: &[&str], help: &str) -> Result<String> {
    let hint = format!("{}\n  {help}", choices.join(" / "));
    loop {
        let value = ask(question, &hint, default)?;
        if choices.contains(&value.as_str()) {
            return Ok(value);
        }
        eprintln!("  ! Choose one of {}", choices.join(", "));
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
    if installer {
        eprintln!("\nAgent Mesh {}  /  Setup", env!("CARGO_PKG_VERSION"));
        if available.is_empty() {
            eprintln!("  No supported CLI detected. Skipping plugins.");
        }
    }
    if (interactive || installer) && !available.is_empty() {
        let hint = format!(
            "Detected  {}\n  Type all, none, or names separated by spaces.",
            available.join(", ")
        );
        let default = if installer { "all" } else { "none" };
        loop {
            let choice = if interactive {
                ask("Which agents should get the plugin?", &hint, default)?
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
                    eprintln!("  ! {error}");
                    install.clear();
                }
                Err(error) => return Err(error),
            }
        }
    }
    let advanced = interactive
        && (!installer
            || choose(
                "Which setup mode do you want?",
                "quick",
                &["quick", "advanced"],
                "Quick keeps current settings or uses defaults. Advanced lets you edit them.",
            )? == "advanced");
    for (section, key, option, default, question, choices, help) in [
        (
            "discovery",
            "scope",
            scope,
            "scope",
            "Which sessions should be discoverable?",
            &["workspace", "local", "remote"],
            "Choose the current workspace, this machine, or configured A2A peers.",
        ),
        (
            "notifications",
            "mode",
            mode,
            "notifications",
            "How should agents receive messages?",
            &["passive", "notify", "autonomous"],
            "Autonomous mode can start paid turns.",
        ),
        (
            "daemon",
            "startup",
            startup,
            "startup",
            "When should the daemon start?",
            &["on-demand", "login", "manual"],
            "Start on first use, at sign-in, or only when started manually.",
        ),
    ] {
        let current = old[default]
            .as_str()
            .context("missing configuration default")?;
        let selected = match option {
            Some(v) => v.to_owned(),
            None if advanced => choose(question, current, choices, help)?,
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
        eprintln!("\nSetup summary");
        let row = |label: &str, value: &str| eprintln!("  {label:<15}{value}");
        row(
            "Plugins",
            &if install.is_empty() {
                "none".into()
            } else {
                install.join(", ")
            },
        );
        for (label, key) in [
            ("Discovery", "scope"),
            ("Notifications", "notifications"),
            ("Startup", "startup"),
        ] {
            row(label, settings[key].as_str().unwrap_or_default());
        }
        if let Some(bundle) = &bundle {
            eprintln!();
            row("CLI", &bundle.binary.to_string_lossy());
            row("Config", &path.to_string_lossy());
            if !install.is_empty() {
                row("Plugin source", &bundle.plugins.to_string_lossy());
            }
        }
    }
    let apply = yes
        || (interactive
            && matches!(
                ask("Apply these changes?", "yes / no", "no")?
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
        eprintln!("\nCanceled. No changes applied.");
    }
    Ok(
        json!({"applied":apply,"config":path,"settings":settings,"plugins":install,
        "restart_required":apply && crate::ipc::running(home)}),
    )
}
