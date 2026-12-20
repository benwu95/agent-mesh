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
    net::UnixStream,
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
    /// Print machine-readable JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Serialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
enum Command {
    /// Run in the foreground. A2A HTTP is disabled unless --listen is supplied
    Daemon {
        #[arg(long)]
        listen: Option<SocketAddr>,
        #[arg(long, requires = "listen")]
        public_url: Option<String>,
    },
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
    /// Unregister the calling session
    Unregister,
    /// Show local sessions and remote peers
    List,
    /// Show the calling session
    Whoami,
    /// Inspect a session or peer
    Inspect { id: String },
    /// Send a direct message
    Send { to: String, text: String },
    /// Send a message to all other local sessions
    Broadcast { text: String },
    /// Reply to a received message by message ID
    Reply { id: String, text: String },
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
    Delegate { to: String, text: String },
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
    if matches!(command, Command::Register { .. }) {
        data["workspace"] = serde_json::to_value(env::current_dir()?)?;
    }
    if let Some(agent) = agent {
        data["agent"] = Value::String(agent);
    }
    Ok(data)
}

async fn call(home: &Path, payload: &[u8]) -> Result<Value> {
    let path = home.join("agent.sock");
    let mut stream = UnixStream::connect(&path).await.with_context(|| {
        format!(
            "Cannot connect to {}. Start `agent-mesh daemon` with the same home",
            path.display()
        )
    })?;
    stream.write_all(payload).await?;
    let mut response = String::new();
    BufReader::new(stream).read_line(&mut response).await?;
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
        ("agents", ["id", "provider", "wake", "workspace"]),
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
        for row in rows.iter().take(6) {
            let values = fields.map(|k| match row.get(k) {
                Some(v) if !v.is_null() => field(v),
                _ => "-".to_string(),
            });
            println!(
                "  {:.8}   {:.20}   {:.20}   {:.58}",
                values[0], values[1], values[2], values[3]
            );
        }
    }
    if live {
        println!("\nRefreshing every second. Ctrl-C to exit.");
    }
}

pub async fn run() -> Result<()> {
    let cli = Cli::parse();
    if matches!(cli.command, Command::Skill) {
        let skill = include_str!("../skills/agent-communication/SKILL.md");
        if cli.json {
            println!("{}", serde_json::to_string(skill)?);
        } else {
            print!("{skill}");
        }
        return Ok(());
    }
    let home = cli
        .home
        .or_else(|| env::home_dir().map(|p| p.join(".agent-mesh")))
        .context("Specify --home or AGENT_HOME")?;
    if let Command::Daemon { listen, public_url } = cli.command {
        return crate::serve(home, listen, public_url).await;
    }

    let watch = matches!(cli.command, Command::Watch { .. });
    let repeat = matches!(cli.command, Command::Watch { once: false });
    let mut payload = serde_json::to_vec(&request(&cli.command, cli.agent)?)?;
    payload.push(b'\n');
    loop {
        let data = timeout(Duration::from_secs(60), call(&home, &payload))
            .await
            .context("Timed out waiting for the daemon")??;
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
