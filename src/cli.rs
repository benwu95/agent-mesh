use std::{
    env,
    io::{self, IsTerminal, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde::Serialize;
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    time::{sleep, timeout},
};

#[derive(Parser)]
#[command(version, about = "Connect local sessions and remote A2A agents")]
struct Cli {
    /// Private daemon state directory (default ~/.agent-mesh)
    #[arg(long, global = true, env = "AGENT_HOME")]
    home: Option<PathBuf>,
    /// Local session ID making the request
    #[arg(long = "as", global = true, env = "AGENT_ID")]
    agent: Option<String>,
    /// Never launch a missing daemon
    #[arg(long, global = true)]
    no_start: bool,
    /// Print machine-readable JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Serialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
enum Command {
    #[command(hide = true)]
    InstallBundle {
        #[arg(long, conflicts_with_all = ["providers","all"])]
        cli_only: bool,
        #[arg(long, conflicts_with = "providers")]
        all: bool,
        providers: Vec<String>,
    },
    /// Install or update native plugins. Pass --yes to apply
    Install {
        #[arg(long)]
        all: bool,
        providers: Vec<String>,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        source: Option<String>,
    },
    /// Remove native plugins, keeping the CLI, settings and inbox
    Uninstall {
        #[arg(long)]
        all: bool,
        providers: Vec<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Configure discovery, notifications and startup
    Setup {
        #[arg(long, hide = true)]
        installer: bool,
        #[arg(long)]
        scope: Option<String>,
        #[arg(long)]
        notifications: Option<String>,
        #[arg(long)]
        startup: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Check the installation and daemon without starting it
    Doctor,
    /// Validate config.toml and show effective settings without secrets
    Config,
    /// Run in the foreground. A2A HTTP requires --listen or [a2a] enabled
    Daemon {
        #[arg(long)]
        listen: Option<SocketAddr>,
        #[arg(long, requires = "listen")]
        public_url: Option<String>,
        #[arg(long, hide = true, conflicts_with = "listen")]
        on_demand: bool,
    },
    #[command(hide = true)]
    Hook { provider: String, event: String },
    /// Watch the bound Claude Code session for new inbox notifications
    Monitor,
    /// Start a foreground agent that automatically answers Mesh requests in this workspace
    Start {
        /// agy, copilot, claude, codex, or a custom provider with --acp
        provider: String,
        /// Allow only new local delegations to edit the launch Git worktree (Claude or Codex)
        #[arg(long, value_enum, default_value = "read-only")]
        access: crate::runtime::Access,
        /// Explicitly allow a custom executable supporting PROVIDER acp
        #[arg(long)]
        acp: bool,
        /// Ignore stdin and wait for Mesh requests until interrupted
        #[arg(long)]
        headless: bool,
    },
    /// Generate opt-in shell integration for managed agents
    #[command(subcommand)]
    Shell(crate::shell::Shell),
    /// Stop the daemon for this home
    Stop,
    /// Print the shared agent-communication Skill without contacting a daemon
    Skill,
    /// Register a local session in the current workspace
    Register {
        id: String,
        #[arg(long, default_value = "manual")]
        provider: String,
        #[arg(long = "skill")]
        skills: Vec<String>,
        /// Override the provider's config.toml wake setting with a preset, profile or none
        #[arg(long)]
        wake: Option<String>,
        /// Session identifier for a command or webhook, or %pane for tmux
        #[arg(long)]
        target: Option<String>,
    },
    /// Join or resume a managed session in this workspace
    Join {
        provider: String,
        session: String,
        #[arg(long)]
        wake: Option<String>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long = "skill")]
        skills: Vec<String>,
    },
    /// Mark a managed session offline without losing its inbox
    Leave,
    /// Refresh presence for the current session
    Heartbeat,
    /// Report your current activity independently of online presence
    Activity {
        #[arg(value_parser = ["working", "idle", "unknown"])]
        activity: String,
        /// Short public description, only for working
        summary: Option<String>,
    },
    /// Unregister the calling session
    Unregister,
    /// Show local sessions and remote peers
    List {
        /// Include offline and unknown sessions across all local workspaces
        #[arg(long, conflicts_with_all = ["offline", "unknown"])]
        all: bool,
        /// Only offline sessions across all local workspaces
        #[arg(long)]
        offline: bool,
        /// Only sessions with uncertain presence, across all local workspaces
        #[arg(long, conflicts_with_all = ["offline", "activity"])]
        unknown: bool,
        /// Target a local Git worktree by path or exact directory name
        #[arg(long)]
        repo: Option<String>,
        /// Match an exact declared or locally discovered Skill name
        #[arg(long)]
        skill: Option<String>,
        /// Only list sessions with this activity
        #[arg(long, value_parser = ["working", "idle", "away", "unknown"], conflicts_with = "offline")]
        activity: Option<String>,
        /// Only list sessions for this provider
        #[arg(long)]
        provider: Option<String>,
    },
    /// Find local agent processes without a matching active Mesh PID
    Discover {
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        repo: Option<String>,
    },
    /// Show the calling session
    Whoami,
    /// Inspect a session or peer
    Inspect {
        id: String,
        #[command(flatten)]
        #[serde(flatten)]
        repository: Repository,
    },
    /// Send a direct message
    #[command(allow_missing_positional = true)]
    Send(Delivery),
    /// Start a discussion with one local session
    #[command(allow_missing_positional = true)]
    Discuss(Delivery),
    /// Continue with the original sender unless its managed runtime has stopped
    FollowUp { id: String, text: String },
    /// Read a discussion from any message in it
    Thread { id: String },
    /// Notify other local sessions without triggering an active wake
    Broadcast { text: String },
    /// Reply to a received message by message ID
    Reply { id: String, text: String },
    /// Show direct responses to a message you sent without marking them read
    Replies {
        #[arg(value_name = "MESSAGE_ID")]
        id: String,
    },
    /// Read unread messages and mark them read
    Inbox {
        /// Include previously read messages
        #[arg(long)]
        all: bool,
        /// Preserve unread flags
        #[arg(long)]
        peek: bool,
    },
    /// Show recent messages
    History,
    /// Assign work and return the task ID
    #[command(allow_missing_positional = true)]
    Delegate(Delivery),
    /// Show recent tasks
    Tasks,
    /// Inspect a task
    Status { id: String },
    /// Request cancellation of a task
    Cancel { id: String },
    /// Configure remote A2A agents
    #[command(subcommand)]
    Peer(Peer),
    /// Monitor agents, messages and tasks. Press Ctrl-C to stop
    Watch {
        /// Print one snapshot and exit
        #[arg(long)]
        #[serde(skip)]
        once: bool,
    },
}

#[derive(clap::Args, Serialize)]
struct Repository {
    /// Target a local Git worktree by path or exact directory name
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    repo: Option<String>,
    /// Only consider matching providers in the selected repository
    #[arg(long, requires = "repo")]
    #[serde(skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
}

#[derive(clap::Args, Serialize)]
struct Delivery {
    /// Session ID. Required for offline or unknown sessions. With --repo, defaults to a unique active match
    #[arg(required_unless_present = "repo")]
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<String>,
    text: String,
    #[command(flatten)]
    #[serde(flatten)]
    repository: Repository,
}

#[derive(Subcommand, Serialize)]
#[serde(tag = "op")]
enum Peer {
    /// Discover a remote agent from its Agent Card URL
    #[serde(rename = "peer-add")]
    Add {
        id: String,
        url: String,
        /// Name of the daemon environment variable holding the bearer token
        #[arg(long)]
        token_env: Option<String>,
    },
    /// Remove a remote peer
    #[serde(rename = "peer-remove")]
    Remove { id: String },
}

fn request(command: &Command, agent: Option<String>) -> Result<Value> {
    let mut data = match command {
        Command::Peer(peer) => serde_json::to_value(peer)?,
        _ => serde_json::to_value(command)?,
    };
    if let Command::List {
        all,
        offline,
        unknown,
        ..
    } = command
        && (*all || *offline || *unknown)
    {
        data["op"] = Value::String("sessions".into());
    }
    if let Some(raw) = data["repo"].as_str() {
        let selector = crate::repo::selector(raw)?;
        data["repo"] = Value::String(selector);
        // Older daemons must reject a scoped delivery rather than ignoring its selector.
        data["op"] = Value::String(format!("repo-{}", data["op"].as_str().unwrap()));
    }
    if let Command::Register { provider, .. } | Command::Join { provider, .. } = command {
        let cwd = env::current_dir()?;
        if let Some((pid, start)) = crate::processes::host_identity(provider) {
            data["host_pid"] = pid.into();
            data["host_start"] = start.into();
        }
        data["discovered_skills"] = serde_json::to_value(crate::skills::discover(
            provider,
            cwd.to_str().context("non-UTF-8 workspace")?,
        ))?;
        data["workspace"] = serde_json::to_value(cwd)?;
    }
    if let Some(agent) = agent {
        data["agent"] = Value::String(agent);
    }
    Ok(data)
}

async fn connect(home: &Path, start: bool) -> Result<crate::ipc::Client> {
    use std::io::ErrorKind;
    match crate::ipc::connect(home).await {
        Ok(stream) => return Ok(stream),
        Err(e)
            if start && matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {}
        Err(e) => {
            return Err(e).with_context(|| {
                format!(
                    "Cannot connect to {}. Start agent-mesh daemon",
                    home.display()
                )
            });
        }
    }
    let providers = crate::wake::Providers::load(home)?;
    anyhow::ensure!(
        !providers.manual(),
        "on-demand startup disabled. Start agent-mesh daemon"
    );
    let absolute_home = std::path::absolute(home)?;
    crate::private_home(home)?;
    // Without a single launcher, a spare daemon can take the home over after a stop.
    let lock = home.join("startup.lock");
    let startup = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock)
        .with_context(|| {
            format!(
                "Cannot open {}. Check that the Mesh home is writable",
                lock.display()
            )
        })?;
    let mut launcher = false;
    let mut daemon = None;
    for attempt in 0..150 {
        launcher = launcher || startup.try_lock().is_ok();
        // The previous launcher may have succeeded just before releasing the lock.
        if let Ok(stream) = crate::ipc::connect(home).await {
            return Ok(stream);
        }
        if launcher && daemon.is_none() {
            daemon = Some((attempt, crate::ipc::spawn_daemon(&absolute_home)?));
        } else if let Some((spawned, exited)) = &mut daemon
            && attempt > *spawned + 25
            && exited()?
        {
            break;
        }
        sleep(Duration::from_millis(20)).await;
    }
    bail!(
        "Cannot start daemon for {}. Run agent-mesh daemon in the foreground to diagnose",
        home.display()
    )
}

pub(crate) async fn call(home: &Path, payload: &[u8], start: bool) -> Result<Value> {
    let mut stream = connect(home, start).await?;
    stream.write_all(payload).await?;
    let mut response = String::new();
    BufReader::new(&mut stream).read_line(&mut response).await?;
    #[cfg(windows)]
    stream.write_u8(1).await?;
    let mut result: Value = serde_json::from_str(&response).context("Invalid daemon response")?;
    if result["ok"] != true {
        bail!(
            "{}",
            clean(result["error"].as_str().unwrap_or("Request failed"))
        );
    }
    Ok(result["data"].take())
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn field(value: &Value) -> String {
    match value {
        Value::String(s) => clean(s),
        _ => clean(&value.to_string()),
    }
}

fn display(data: &Value) {
    match data {
        Value::Array(items) if items.is_empty() => println!("(none)"),
        Value::Array(items) => {
            for item in items {
                display(item);
                println!();
            }
        }
        Value::Object(fields) => {
            for (name, value) in fields {
                if !value.is_null() {
                    println!("{:>12}  {}", clean(name), field(value));
                }
            }
        }
        _ => println!("{}", field(data)),
    }
}

fn dashboard(snapshot: &Value, live: bool) {
    if live {
        print!("\x1b[H\x1b[2J");
    }
    println!("AGENT MESH   /   local activity");
    for (key, fields) in [
        ("agents", ["id", "provider", "activity", "workspace"]),
        ("tasks", ["id", "from", "to", "state"]),
        ("messages", ["id", "from", "to", "text"]),
    ] {
        let Some(rows) = snapshot[key].as_array() else {
            continue;
        };
        println!(
            "\n{} ({})   {}",
            key.to_uppercase(),
            rows.len(),
            fields.join("   ")
        );
        let limit = if key == "agents" { rows.len() } else { 6 };
        for row in rows.iter().take(limit) {
            let values = fields.map(|k| match row.get(k) {
                Some(v) if !v.is_null() => field(v),
                _ => "-".to_string(),
            });
            println!(
                "  {}   {:.20}   {:.20}   {:.58}",
                values[0], values[1], values[2], values[3]
            );
            if key == "agents" {
                for name in ["summary", "tool"] {
                    if let Some(text) = row[name].as_str() {
                        println!("    {name}  {:.100}", clean(text));
                    }
                }
                for task in row["mesh_tasks"].as_array().into_iter().flatten() {
                    println!("    task  {:.100}", field(&task["summary"]));
                }
            }
        }
    }
    if live {
        println!("\nRefreshing every second. Ctrl-C to exit.");
    }
}

pub async fn run() -> Result<()> {
    let cli = Cli::parse();
    if let Command::InstallBundle {
        cli_only,
        all,
        providers,
    } = &cli.command
    {
        return crate::installer::package(*cli_only, *all, providers);
    }
    let output = match &cli.command {
        Command::Skill => Some(include_str!("../skills/agent-communication/SKILL.md").to_owned()),
        Command::Shell(shell) => Some(shell.script()),
        _ => None,
    };
    if let Some(output) = output {
        if cli.json {
            println!("{}", serde_json::to_string(&output)?);
        } else {
            print!("{output}");
        }
        return Ok(());
    }
    let home = cli
        .home
        .or_else(|| env::home_dir().map(|p| p.join(".agent-mesh")))
        .context("Specify --home or AGENT_HOME")?;
    let managed = match &cli.command {
        Command::Install {
            all,
            providers,
            yes,
            source,
        } => Some(crate::integrations::run(
            true,
            *all,
            providers,
            *yes,
            source.as_deref(),
        )?),
        Command::Uninstall {
            all,
            providers,
            yes,
        } => Some(crate::integrations::run(
            false, *all, providers, *yes, None,
        )?),
        Command::Setup {
            installer,
            scope,
            notifications,
            startup,
            yes,
        } => Some(crate::manage::setup(
            &home,
            scope.as_deref(),
            notifications.as_deref(),
            startup.as_deref(),
            *yes,
            *installer,
        )?),
        Command::Doctor | Command::Config => {
            Some(crate::manage::inspect(&home, matches!(cli.command, Command::Doctor)).await?)
        }
        _ => None,
    };
    if let Some(result) = managed {
        if !cli.json
            && matches!(
                cli.command,
                Command::Setup {
                    installer: true,
                    ..
                }
            )
        {
            if result["restart_required"] == true {
                eprintln!("\nNote  Restart the running daemon after outstanding tasks finish.");
            }
            return Ok(());
        }
        if cli.json {
            println!("{result}");
        } else {
            display(&result);
        }
        return Ok(());
    }
    match &cli.command {
        Command::Start {
            provider,
            access,
            headless,
            acp,
        } => {
            match (provider.as_str(), acp) {
                ("claude" | "codex" | "copilot", true) => {
                    bail!("omit --acp to use the built-in adapter")
                }
                ("agy" | "claude" | "codex" | "copilot", _) | (_, true) => {}
                _ => bail!("unknown provider. Use --acp only for a trusted custom ACP executable"),
            }
            return crate::runtime::start(
                &home,
                provider,
                *access,
                *headless,
                cli.json,
                !cli.no_start,
            )
            .await;
        }
        Command::Hook { provider, event } => {
            return crate::hooks::run(&home, provider, event, !cli.no_start).await;
        }
        Command::Monitor => return crate::hooks::monitor(&home).await,
        _ => {}
    }
    if let Command::Daemon {
        listen,
        public_url,
        on_demand,
    } = cli.command
    {
        return crate::serve(home, listen, public_url, on_demand).await;
    }

    let watch = matches!(cli.command, Command::Watch { .. });
    let repeat = matches!(cli.command, Command::Watch { once: false });
    let req = request(&cli.command, cli.agent)?;
    let mut payload = serde_json::to_vec(&req)?;
    payload.push(b'\n');
    loop {
        let mut data = timeout(
            Duration::from_secs(60),
            call(
                &home,
                &payload,
                !cli.no_start && !matches!(cli.command, Command::Stop),
            ),
        )
        .await
        .context("Timed out waiting for the daemon")??;
        if matches!(cli.command, Command::Discover { .. }) {
            data = crate::processes::unmatched(crate::processes::discover()?, &data, &req)?;
        }
        if let Command::List {
            activity: Some(state),
            ..
        } = &cli.command
            && let Some(rows) = data.as_array_mut()
        {
            rows.retain(|a| {
                a["provider"] != "remote"
                    && !matches!(a["status"].as_str(), Some("offline" | "unknown"))
                    && a["activity"].as_str().unwrap_or("unknown") == state
            });
        }
        if let Command::List {
            skill: Some(name), ..
        } = &cli.command
            && let Some(rows) = data.as_array_mut()
        {
            rows.retain(|a| {
                ["skills", "discovered_skills"].iter().any(|key| {
                    a[key]
                        .as_array()
                        .is_some_and(|names| names.iter().any(|s| s == name))
                })
            });
        }
        if cli.json {
            println!("{data}");
        } else if watch {
            dashboard(&data, repeat && io::stdout().is_terminal());
        } else {
            display(&data);
        }
        if !repeat {
            return Ok(());
        }
        io::stdout().flush()?;
        sleep(Duration::from_secs(1)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use serde_json::json;

    #[test]
    fn cli_contract() {
        Cli::command().debug_assert();
        let cli = Cli::parse_from(["agent-mesh", "inbox", "--as", "alice", "--peek"]);
        assert_eq!(
            request(&cli.command, cli.agent).unwrap(),
            json!({
                "op":"inbox","all":false,"peek":true,"agent":"alice"
            })
        );
        let cli = Cli::parse_from(["agent-mesh", "peer", "remove", "bob"]);
        assert_eq!(
            request(&cli.command, None).unwrap(),
            json!({"op":"peer-remove","id":"bob"})
        );
    }

    #[test]
    fn terminal_controls_are_inert() {
        assert_eq!(field(&json!("hello\x1b[2J\nworld")), "hello [2J world");
    }
}
