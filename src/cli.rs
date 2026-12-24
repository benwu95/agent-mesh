use std::{
    env,
    io::{self, IsTerminal, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use clap::{
    CommandFactory, FromArgMatches, Parser, Subcommand, error::ErrorKind, parser::ValueSource,
};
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
    /// Act on shared tasks and answer questions as the supervisor, the person who directs the sessions
    #[arg(long, global = true)]
    supervisor: bool,
    /// Never launch a missing daemon
    #[arg(long, global = true)]
    no_start: bool,
    /// Print machine-readable JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

impl Cli {
    // AGENT_ID is set in every agent shell, so only an --as typed with --supervisor conflicts.
    fn read<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let matches = Self::command().try_get_matches_from(args)?;
        let cli = Self::from_arg_matches(&matches)?;
        if cli.supervisor {
            let refuse = |reason| Err(Self::command().error(ErrorKind::ArgumentConflict, reason));
            if matches.value_source("agent") == Some(ValueSource::CommandLine) {
                return refuse("--supervisor cannot be used with --as");
            }
            let admitted = matches!(
                cli.command,
                Command::Timeline(_)
                    | Command::Question(
                        Question::Answer { .. } | Question::Show { .. } | Question::List { .. }
                    )
            );
            if !admitted {
                return refuse(
                    "--supervisor acts only on shared tasks and questions. \
                     Use it with timeline, or with question answer, show or list",
                );
            }
        }
        Ok(cli)
    }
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
    /// Wait once for actionable mail in the current native host
    ///
    /// Run agent-mesh wait --as ID as a background task with agent-mesh on PATH.
    /// In agy, set wake = "wait" under [providers.agy] for hook guidance.
    /// Wake and one extra Stop turn to rearm can incur charges. Each launch
    /// needs approval when required unless allowed. Manage approvals in /permissions.
    /// Replies and broadcasts alone do not finish a wait. --json prints a notice object.
    Wait,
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
    /// Send a direct message. --objective opens a shared task
    #[command(allow_missing_positional = true)]
    Send(Delivery),
    /// Start a discussion with one local session. --objective opens a shared task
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
    /// Assign work and return the task ID. --objective opens a shared task
    #[command(allow_missing_positional = true)]
    Delegate(Delegation),
    /// Follow and update shared tasks
    #[command(subcommand)]
    Timeline(Timeline),
    /// Ask and answer questions during an assignment
    #[command(subcommand)]
    Question(Question),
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
    /// Open a shared task with this goal. TEXT is recorded for every participant
    #[arg(long, group = "shared")]
    #[serde(skip_serializing_if = "Option::is_none")]
    objective: Option<String>,
    /// Initial evidence for the shared task
    #[arg(long, requires = "objective", conflicts_with = "timeline")]
    #[serde(skip_serializing_if = "Option::is_none")]
    evidence: Option<String>,
    /// Another local session that can follow the task. Repeat for more
    #[arg(
        long,
        value_name = "ID",
        requires = "objective",
        conflicts_with = "timeline"
    )]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    audience: Vec<String>,
    /// Send within an existing shared task. TEXT is recorded for every participant
    #[arg(long, value_name = "TIMELINE_ID", group = "shared")]
    #[serde(skip_serializing_if = "Option::is_none")]
    timeline: Option<String>,
    /// UUID that makes a retry safe. Generated when omitted
    #[arg(long, value_name = "UUID", requires = "shared")]
    #[serde(skip_serializing_if = "Option::is_none")]
    event_id: Option<String>,
}

#[derive(clap::Args, Serialize)]
struct Delegation {
    #[command(flatten)]
    #[serde(flatten)]
    delivery: Delivery,
    /// Short label of the assignment in the work list of the shared task
    #[arg(long, requires = "shared")]
    #[serde(skip_serializing_if = "Option::is_none")]
    brief: Option<String>,
}

#[derive(clap::Args, Serialize)]
struct Page {
    /// Entries per page, up to 100. Defaults to 100
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<u32>,
    /// Token from the previous page
    #[arg(long, value_name = "TOKEN")]
    #[serde(skip_serializing_if = "Option::is_none")]
    page: Option<String>,
}

#[derive(clap::Args, Serialize)]
struct EventId {
    /// UUID that makes a retry safe. Generated when omitted
    #[arg(long, value_name = "UUID")]
    #[serde(skip_serializing_if = "Option::is_none")]
    event_id: Option<String>,
}

#[derive(Subcommand, Serialize)]
#[serde(tag = "op")]
enum Timeline {
    /// Open a shared task without sending a message. Only with --supervisor
    #[serde(rename = "timeline-open")]
    Open {
        /// Goal of the task, visible to its participants
        objective: String,
        /// Initial evidence for the shared task
        #[arg(long)]
        #[serde(skip_serializing_if = "Option::is_none")]
        evidence: Option<String>,
        /// A local session that can follow the task. Repeat for more
        #[arg(long, value_name = "ID")]
        #[serde(skip_serializing_if = "Vec::is_empty")]
        audience: Vec<String>,
        #[command(flatten)]
        #[serde(flatten)]
        event: EventId,
    },
    /// List the shared tasks you participate in, newest first
    #[serde(rename = "timeline-list")]
    List {
        #[command(flatten)]
        #[serde(flatten)]
        page: Page,
    },
    /// List the assignments of a shared task with their outcomes and latest review
    #[serde(rename = "timeline-work")]
    Work {
        #[arg(value_name = "TIMELINE_ID")]
        timeline: String,
        #[command(flatten)]
        #[serde(flatten)]
        page: Page,
    },
    /// Record a review decision on events of a shared task. Only with --supervisor
    #[serde(rename = "timeline-review")]
    Review {
        #[arg(value_name = "TIMELINE_ID")]
        timeline: String,
        text: String,
        #[arg(long, value_parser = ["accepted", "changes-requested"])]
        decision: String,
        /// Assignment or outcome event this decision covers. Repeat for more
        #[arg(long, value_name = "EVENT_ID", required = true)]
        reviewed: Vec<String>,
        #[command(flatten)]
        #[serde(flatten)]
        event: EventId,
    },
    /// Read a shared task without changing mail, tasks or presence
    #[serde(rename = "timeline-read")]
    Read {
        #[arg(value_name = "TIMELINE_ID")]
        timeline: String,
        /// Events per page, up to 100. Defaults to 50
        #[arg(long)]
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
        /// Token from the previous page
        #[arg(long, value_name = "TOKEN")]
        #[serde(skip_serializing_if = "Option::is_none")]
        page: Option<String>,
    },
    /// Share a note without sending mail or waking anyone
    #[serde(rename = "timeline-note")]
    Note {
        #[arg(value_name = "TIMELINE_ID")]
        timeline: String,
        text: String,
        /// Event this note answers
        #[arg(long, value_name = "EVENT_ID")]
        #[serde(skip_serializing_if = "Option::is_none")]
        reply_to: Option<String>,
        /// Publish the outcome of your assignment
        #[arg(long, value_name = "TASK_ID")]
        #[serde(skip_serializing_if = "Option::is_none")]
        assignment: Option<String>,
        #[command(flatten)]
        #[serde(flatten)]
        event: EventId,
    },
    /// Add a participant. Any participant can do this
    #[serde(rename = "timeline-add")]
    Add {
        #[arg(value_name = "TIMELINE_ID")]
        timeline: String,
        /// Session ID. With --repo, defaults to a unique active match
        #[arg(required_unless_present = "repo")]
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[command(flatten)]
        #[serde(flatten)]
        repository: Repository,
        #[command(flatten)]
        #[serde(flatten)]
        event: EventId,
    },
    /// Remove a participant. Only the opener can do this. Earlier events keep their author
    #[serde(rename = "timeline-remove")]
    Remove {
        #[arg(value_name = "TIMELINE_ID")]
        timeline: String,
        to: String,
        #[command(flatten)]
        #[serde(flatten)]
        event: EventId,
    },
}

#[derive(Subcommand, Serialize)]
#[serde(tag = "op")]
enum Question {
    /// Ask about an assignment you are working on. The requester answers unless you name another
    #[serde(rename = "question-ask")]
    Ask {
        #[arg(value_name = "TASK_ID")]
        assignment: String,
        text: String,
        /// Participant of the shared task who answers. '@supervisor' asks the supervisor
        #[arg(long, value_name = "ID")]
        #[serde(skip_serializing_if = "Option::is_none")]
        respondent: Option<String>,
        #[command(flatten)]
        #[serde(flatten)]
        event: EventId,
    },
    /// Answer a question addressed to you. The first answer counts
    #[serde(rename = "question-answer")]
    Answer {
        #[arg(value_name = "QUESTION_ID")]
        id: String,
        text: String,
    },
    /// Withdraw an open question you asked
    #[serde(rename = "question-withdraw")]
    Withdraw {
        #[arg(value_name = "QUESTION_ID")]
        id: String,
    },
    /// Show a question without changing mail, tasks or presence
    #[serde(rename = "question-show")]
    Show {
        #[arg(value_name = "QUESTION_ID")]
        id: String,
    },
    /// List the questions you asked or are named to answer, newest first
    #[serde(rename = "question-list")]
    List {
        /// Every question of this assignment, for its requester and its assignee
        #[arg(long, value_name = "TASK_ID")]
        #[serde(skip_serializing_if = "Option::is_none")]
        assignment: Option<String>,
        /// Only open questions of working assignments
        #[arg(long)]
        open: bool,
        #[command(flatten)]
        #[serde(flatten)]
        page: Page,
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

fn request(command: &Command, agent: Option<String>, supervisor: bool) -> Result<Value> {
    let mut data = match command {
        Command::Peer(peer) => serde_json::to_value(peer)?,
        Command::Timeline(timeline) => serde_json::to_value(timeline)?,
        Command::Question(question) => serde_json::to_value(question)?,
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
    if let Command::Send(delivery)
    | Command::Discuss(delivery)
    | Command::Delegate(Delegation { delivery, .. }) = command
        && (delivery.objective.is_some() || delivery.timeline.is_some())
    {
        // Older daemons must reject a shared message rather than delivering it privately.
        data["op"] = Value::String(format!("timeline-{}", data["op"].as_str().unwrap()));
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
    if supervisor {
        data["supervisor"] = Value::Bool(true);
    } else if let Some(agent) = agent {
        data["agent"] = Value::String(agent);
    }
    Ok(data)
}

fn fill_event_id(req: &mut Value) -> Option<String> {
    let op = req["op"].as_str()?;
    if !req["event_id"].is_null()
        || !matches!(
            op.strip_prefix("repo-").unwrap_or(op),
            "timeline-send"
                | "timeline-discuss"
                | "timeline-delegate"
                | "timeline-open"
                | "timeline-note"
                | "timeline-review"
                | "timeline-add"
                | "timeline-remove"
                | "question-ask"
        )
    {
        return None;
    }
    let id = crate::store::uuid();
    req["event_id"] = Value::String(id.clone());
    Some(id)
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

async fn wait(home: &Path, id: &str, json: bool) -> Result<()> {
    let (provider, _) = id
        .split_once('-')
        .context("wait requires a native host session ID")?;
    let token = crate::store::uuid();
    let host = crate::processes::host_identity(provider);
    loop {
        let (pid, start) = host.as_ref().map(|(pid, start)| (pid, start)).unzip();
        let request = serde_json::json!({"op":"wait","agent":id,"provider":provider,
            "host_pid":pid,"host_start":start,"token":token});
        match crate::hooks::rpc(home, request, false).await {
            Ok(status) => {
                if status["count"].as_u64().context("invalid wait response")? > 0 {
                    let notice = crate::hooks::notification(id);
                    if json {
                        println!("{}", serde_json::json!({"notice":notice}));
                    } else {
                        println!("{notice}");
                    }
                    return Ok(());
                }
            }
            Err(e) if e.to_string() == "unknown operation" => {
                bail!(
                    "wait is unsupported. Upgrade both the agent-mesh CLI and daemon, then restart the daemon"
                )
            }
            Err(e)
                if e.is::<io::Error>()
                    || e.is::<tokio::time::error::Elapsed>()
                    || e.downcast_ref::<serde_json::Error>()
                        .is_some_and(|e| e.is_eof()) => {}
            Err(e) => return Err(e),
        }
        anyhow::ensure!(host.is_some(), "wait requires a native host");
        sleep(Duration::from_secs(2)).await;
        if crate::processes::host_identity(provider) != host {
            return Ok(());
        }
    }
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

fn next_page(data: &Value) {
    if let Some(token) = data["next"].as_str() {
        println!("Next page  --page {}", clean(token));
    }
}

fn work(list: &Value) {
    display(&list["timeline"]);
    println!();
    display(&list["counts"]);
    for assignment in list["assignments"].as_array().into_iter().flatten() {
        let mut flat = assignment.clone();
        let (outcomes, review) = (flat["outcomes"].take(), flat["review"].take());
        println!();
        display(&flat);
        for outcome in outcomes.as_array().into_iter().flatten() {
            let [event, author, summary] =
                ["event_id", "author", "summary"].map(|k| field(&outcome[k]));
            println!("{:>12}  {event}  {author}: {summary}", "outcome");
        }
        if !review.is_null() {
            let [event, author, decision, summary] =
                ["event_id", "author", "decision", "summary"].map(|k| field(&review[k]));
            println!("{:>12}  {event}  {author} {decision}: {summary}", "review");
        }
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
    // A debug build of the derived parser needs about 1 MiB of stack, all that Windows gives the main thread.
    let cli = std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| Cli::read(env::args_os()))?
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        .unwrap_or_else(|e| e.exit());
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
        Command::Wait => {
            let id = cli
                .agent
                .as_deref()
                .context("wait requires --as ID or AGENT_ID")?;
            return wait(&home, id, cli.json).await;
        }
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
    let mut req = request(&cli.command, cli.agent, cli.supervisor)?;
    if let Some(id) = fill_event_id(&mut req) {
        eprintln!("To retry this request, repeat it with --event-id {id}");
    }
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
        } else if let Command::Timeline(timeline) = &cli.command {
            match timeline {
                Timeline::Read { .. } => {
                    display(&data["timeline"]);
                    println!();
                    display(&data["events"]);
                }
                Timeline::Work { .. } => work(&data),
                // A daemon that predates the pages answers with the list itself.
                Timeline::List { .. } if data.is_object() => display(&data["timelines"]),
                _ => display(&data),
            }
            next_page(&data);
        } else if let Command::Question(Question::List { .. }) = &cli.command {
            display(&data["questions"]);
            next_page(&data);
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
    use serde_json::json;

    #[test]
    fn cli_contract() {
        Cli::command().debug_assert();
        let cli = Cli::parse_from(["agent-mesh", "inbox", "--as", "alice", "--peek"]);
        assert_eq!(
            request(&cli.command, cli.agent, false).unwrap(),
            json!({
                "op":"inbox","all":false,"peek":true,"agent":"alice"
            })
        );
        let cli = Cli::parse_from(["agent-mesh", "peer", "remove", "bob"]);
        assert_eq!(
            request(&cli.command, None, false).unwrap(),
            json!({"op":"peer-remove","id":"bob"})
        );
    }

    fn parse(args: &[&str]) -> Option<Value> {
        let cli = Cli::read([&["agent-mesh", "--as", "alice"], args].concat()).ok()?;
        Some(request(&cli.command, cli.agent, cli.supervisor).unwrap())
    }

    #[test]
    fn shared_messages_use_their_own_operation() {
        for op in ["send", "discuss", "delegate"] {
            assert_eq!(
                parse(&[op, "bob", "work"]).unwrap().to_string(),
                format!(r#"{{"agent":"alice","op":"{op}","text":"work","to":"bob"}}"#)
            );
            assert_eq!(
                parse(&[op, "--repo", "api", "work"]).unwrap(),
                json!({"op":format!("repo-{op}"),"repo":"api","text":"work","agent":"alice"})
            );
            assert_eq!(
                parse(&[
                    op,
                    "bob",
                    "work",
                    "--objective",
                    "goal",
                    "--evidence",
                    "log",
                    "--audience",
                    "carol",
                    "--audience",
                    "dave",
                    "--event-id",
                    "e"
                ])
                .unwrap(),
                json!({"op":format!("timeline-{op}"),"to":"bob","text":"work","objective":"goal",
                    "evidence":"log","audience":["carol","dave"],"event_id":"e","agent":"alice"})
            );
            assert_eq!(
                parse(&[op, "--repo", "api", "work", "--timeline", "t"]).unwrap(),
                json!({"op":format!("repo-timeline-{op}"),"repo":"api","text":"work",
                    "timeline":"t","agent":"alice"})
            );
            for rejected in [
                &["--evidence", "e"][..],
                &["--audience", "carol"],
                &["--brief", "b"],
                &["--event-id", "e"],
                &["--timeline", "t", "--objective", "o"],
                &["--timeline", "t", "--evidence", "e"],
                &["--timeline", "t", "--audience", "carol"],
            ] {
                assert!(
                    parse(&[&[op, "bob", "work"], rejected].concat()).is_none(),
                    "{op} {rejected:?}"
                );
            }
            let labeled = parse(&[op, "bob", "work", "--timeline", "t", "--brief", "short"]);
            assert_eq!(
                labeled.map(|request| request["brief"].clone()),
                (op == "delegate").then(|| json!("short")),
                "{op}"
            );
        }
    }

    #[test]
    fn the_supervisor_flag_replaces_the_session() {
        let read = |args: &[&str]| {
            Cli::read([&["agent-mesh"], args].concat())
                .map(|cli| request(&cli.command, cli.agent, cli.supervisor).unwrap())
                .map_err(|e| e.to_string())
        };
        for args in [
            &["--supervisor", "timeline", "list"][..],
            &["timeline", "--supervisor", "list"],
            &["timeline", "list", "--supervisor"],
        ] {
            assert_eq!(
                read(args).unwrap(),
                json!({"op":"timeline-list","supervisor":true}),
                "{args:?}"
            );
        }
        let cli = Cli::read(["agent-mesh", "--supervisor", "timeline", "list"]).unwrap();
        assert_eq!(
            request(&cli.command, Some("from-the-environment".into()), true).unwrap(),
            json!({"op":"timeline-list","supervisor":true})
        );
        for args in [
            &["--as", "alice", "--supervisor", "timeline", "list"][..],
            &["--supervisor", "timeline", "list", "--as", "alice"],
            &["timeline", "--as", "alice", "list", "--supervisor"],
        ] {
            let error = read(args).unwrap_err();
            assert!(
                error.contains("--supervisor cannot be used with --as"),
                "{error}"
            );
        }
        let others = [
            &["install-bundle"][..],
            &["install"],
            &["uninstall"],
            &["setup"],
            &["doctor"],
            &["config"],
            &["daemon"],
            &["hook", "claude", "start"],
            &["monitor"],
            &["wait"],
            &["start", "claude"],
            &["shell", "init", "zsh"],
            &["stop"],
            &["skill"],
            &["register", "x"],
            &["join", "claude", "s"],
            &["leave"],
            &["heartbeat"],
            &["activity", "idle"],
            &["unregister"],
            &["list"],
            &["discover"],
            &["whoami"],
            &["inspect", "x"],
            &["send", "bob", "hi"],
            &["discuss", "bob", "hi"],
            &["follow-up", "m", "hi"],
            &["thread", "m"],
            &["broadcast", "hi"],
            &["reply", "m", "hi"],
            &["replies", "m"],
            &["inbox"],
            &["history"],
            &["delegate", "bob", "work"],
            &["question", "ask", "t", "why"],
            &["tasks"],
            &["status", "t"],
            &["cancel", "t"],
            &["peer", "remove", "x"],
            &["watch"],
        ];
        let command = Cli::command();
        let every: Vec<_> = (command.get_subcommands().map(|c| c.get_name()))
            .filter(|name| *name != "timeline")
            .collect();
        assert_eq!(others.map(|args| args[0]).to_vec(), every);
        for args in others {
            assert!(read(args).is_ok(), "{args:?}");
            let error = read(&[&["--supervisor"], args].concat()).unwrap_err();
            assert!(
                error.contains("--supervisor acts only on shared tasks and questions"),
                "{args:?} {error}"
            );
        }
        for (args, expected) in [
            (
                &["question", "answer", "q", "yes"][..],
                json!({"op":"question-answer","id":"q","text":"yes"}),
            ),
            (
                &["question", "show", "q"],
                json!({"op":"question-show","id":"q"}),
            ),
            (
                &["question", "list", "--open"],
                json!({"op":"question-list","open":true}),
            ),
        ] {
            let mut expected = expected;
            expected["supervisor"] = json!(true);
            assert_eq!(read(&[&["--supervisor"], args].concat()).unwrap(), expected);
        }
        let error = read(&["--supervisor", "question", "withdraw", "q"]).unwrap_err();
        assert!(error.contains("question answer, show or list"), "{error}");
        let flag = command
            .get_arguments()
            .find(|flag| flag.get_id() == "supervisor")
            .unwrap();
        let help = flag.get_help().unwrap().to_string();
        assert!(help.contains("answer questions"), "{help}");
    }

    #[test]
    fn timeline_commands_name_the_task_and_session_separately() {
        for (args, expected) in [
            (&["list"][..], json!({"op":"timeline-list"})),
            (
                &["list", "--limit", "5", "--page", "v1"],
                json!({"op":"timeline-list","limit":5,"page":"v1"}),
            ),
            (&["work", "t"], json!({"op":"timeline-work","timeline":"t"})),
            (
                &["work", "t", "--limit", "5", "--page", "v1"],
                json!({"op":"timeline-work","timeline":"t","limit":5,"page":"v1"}),
            ),
            (
                &["open", "goal"],
                json!({"op":"timeline-open","objective":"goal"}),
            ),
            (
                &[
                    "open",
                    "goal",
                    "--evidence",
                    "log",
                    "--audience",
                    "bob",
                    "--audience",
                    "carol",
                    "--event-id",
                    "e",
                ],
                json!({"op":"timeline-open","objective":"goal","evidence":"log",
                    "audience":["bob","carol"],"event_id":"e"}),
            ),
            (
                &[
                    "review",
                    "t",
                    "good",
                    "--decision",
                    "accepted",
                    "--reviewed",
                    "e1",
                    "--reviewed",
                    "e2",
                ],
                json!({"op":"timeline-review","timeline":"t","text":"good",
                    "decision":"accepted","reviewed":["e1","e2"]}),
            ),
            (
                &[
                    "review",
                    "t",
                    "redo",
                    "--decision",
                    "changes-requested",
                    "--reviewed",
                    "e1",
                ],
                json!({"op":"timeline-review","timeline":"t","text":"redo",
                    "decision":"changes-requested","reviewed":["e1"]}),
            ),
            (&["read", "t"], json!({"op":"timeline-read","timeline":"t"})),
            (
                &["read", "t", "--limit", "5", "--page", "v1"],
                json!({"op":"timeline-read","timeline":"t","limit":5,"page":"v1"}),
            ),
            (
                &["note", "t", "hi", "--reply-to", "e", "--assignment", "a"],
                json!({"op":"timeline-note","timeline":"t","text":"hi","reply_to":"e",
                    "assignment":"a"}),
            ),
            (
                &["add", "t", "bob", "--event-id", "e"],
                json!({"op":"timeline-add","timeline":"t","to":"bob","event_id":"e"}),
            ),
            (
                &["add", "t", "--repo", "api", "--provider", "codex"],
                json!({"op":"repo-timeline-add","timeline":"t","repo":"api","provider":"codex"}),
            ),
            (
                &["remove", "t", "bob"],
                json!({"op":"timeline-remove","timeline":"t","to":"bob"}),
            ),
        ] {
            let mut expected = expected;
            expected["agent"] = json!("alice");
            assert_eq!(parse(&[&["timeline"], args].concat()).unwrap(), expected);
        }
        for rejected in [
            &["add", "t"][..],
            &["open"],
            &["review", "t", "good", "--decision", "accepted"],
            &["review", "t", "good", "--reviewed", "e1"],
            &[
                "review",
                "t",
                "good",
                "--decision",
                "rejected",
                "--reviewed",
                "e1",
            ],
            &["work"],
        ] {
            assert!(
                parse(&[&["timeline"], rejected].concat()).is_none(),
                "{rejected:?}"
            );
        }
    }

    #[test]
    fn question_commands_name_the_assignment_and_the_question() {
        for (args, expected) in [
            (
                &["ask", "t", "why"][..],
                json!({"op":"question-ask","assignment":"t","text":"why"}),
            ),
            (
                &[
                    "ask",
                    "t",
                    "why",
                    "--respondent",
                    "@supervisor",
                    "--event-id",
                    "e",
                ],
                json!({"op":"question-ask","assignment":"t","text":"why",
                    "respondent":"@supervisor","event_id":"e"}),
            ),
            (
                &["answer", "q", "because"],
                json!({"op":"question-answer","id":"q","text":"because"}),
            ),
            (
                &["withdraw", "q"],
                json!({"op":"question-withdraw","id":"q"}),
            ),
            (&["show", "q"], json!({"op":"question-show","id":"q"})),
            (&["list"], json!({"op":"question-list","open":false})),
            (
                &[
                    "list",
                    "--assignment",
                    "t",
                    "--open",
                    "--limit",
                    "5",
                    "--page",
                    "v1",
                ],
                json!({"op":"question-list","assignment":"t","open":true,"limit":5,"page":"v1"}),
            ),
        ] {
            let mut expected = expected;
            expected["agent"] = json!("alice");
            assert_eq!(parse(&[&["question"], args].concat()).unwrap(), expected);
        }
        for rejected in [
            &["ask", "t"][..],
            &["ask", "t", "why", "--share"],
            &["answer", "q"],
            &["answer", "q", "because", "--event-id", "e"],
            &["withdraw"],
            &["show"],
            &["list", "t"],
        ] {
            assert!(
                parse(&[&["question"], rejected].concat()).is_none(),
                "{rejected:?}"
            );
        }

        let command = Cli::command();
        let question = command.find_subcommand("question").unwrap();
        assert!(question.get_about().is_some());
        let names: Vec<_> = question.get_subcommands().map(|c| c.get_name()).collect();
        assert_eq!(names, ["ask", "answer", "withdraw", "show", "list"]);
        assert!(question.get_subcommands().all(|c| c.get_about().is_some()));
        let help = |name: &str| {
            let mut command = question.find_subcommand(name).unwrap().clone();
            command.render_help().to_string()
        };
        for named in [
            "TASK_ID",
            "--respondent <ID>",
            "'@supervisor'",
            "--event-id <UUID>",
        ] {
            assert!(help("ask").contains(named), "{named}");
        }
        for named in [
            "--assignment <TASK_ID>",
            "--open",
            "--limit",
            "--page <TOKEN>",
        ] {
            assert!(help("list").contains(named), "{named}");
        }
        assert!(help("answer").contains("QUESTION_ID"));
    }

    #[test]
    fn shared_writes_get_one_event_id() {
        let id = |args: &[&str]| {
            let mut req = parse(args).unwrap();
            let generated = fill_event_id(&mut req);
            (generated, req["event_id"].clone())
        };
        for args in [
            &["delegate", "bob", "work", "--objective", "goal"][..],
            &["delegate", "--repo", "api", "work", "--timeline", "t"],
            &["send", "bob", "hi", "--objective", "goal"],
            &["send", "--repo", "api", "hi", "--timeline", "t"],
            &["discuss", "bob", "hi", "--timeline", "t"],
            &["timeline", "open", "goal"],
            &[
                "timeline",
                "review",
                "t",
                "good",
                "--decision",
                "accepted",
                "--reviewed",
                "e",
            ],
            &["timeline", "note", "t", "hi"],
            &["timeline", "add", "t", "bob"],
            &["timeline", "add", "t", "--repo", "api"],
            &["timeline", "remove", "t", "bob"],
            &["question", "ask", "t", "why"],
            &["question", "ask", "t", "why", "--respondent", "carol"],
        ] {
            let (generated, sent) = id(args);
            assert_eq!(json!(generated.unwrap()), sent);
            assert_eq!(
                id(&[args, &["--event-id", "mine"]].concat()),
                (None, json!("mine"))
            );
        }
        for args in [
            &["delegate", "bob", "work"][..],
            &["send", "bob", "hi"],
            &["discuss", "bob", "hi"],
            &["timeline", "list"],
            &["timeline", "work", "t"],
            &["timeline", "read", "t"],
            &["question", "answer", "q", "because"],
            &["question", "withdraw", "q"],
            &["question", "show", "q"],
            &["question", "list"],
        ] {
            assert_eq!(id(args), (None, Value::Null));
        }
    }

    #[test]
    fn the_skill_names_every_shared_task_command() {
        let skill = include_str!("../skills/agent-communication/SKILL.md").replace("\r\n", "\n");
        let section = skill
            .split_once("## Share a task\n")
            .unwrap()
            .1
            .split_once("\n## ")
            .unwrap()
            .0;
        let used: std::collections::BTreeSet<_> = section
            .split("agent-mesh --json ")
            .skip(1)
            .map(|command| {
                let mut words = command.split([' ', '`']);
                match words.next().unwrap() {
                    "timeline" => words.next().unwrap(),
                    word => word,
                }
            })
            .collect();
        assert_eq!(
            Vec::from_iter(used),
            [
                "add", "delegate", "discuss", "list", "note", "read", "remove", "send", "work"
            ]
        );
        for flag in [
            "--objective",
            "--audience",
            "--timeline",
            "--brief",
            "--event-id",
            "--assignment",
            "--page",
            "Never pass `--supervisor`",
            "one line that states its conclusion",
        ] {
            assert!(section.contains(flag), "{flag}");
        }
        for stale in [
            "left out",
            "must already participate",
            "If you opened the task, add",
        ] {
            assert!(!section.contains(stale), "{stale}");
        }
    }

    #[test]
    fn the_skill_names_every_question_command() {
        let skill = include_str!("../skills/agent-communication/SKILL.md").replace("\r\n", "\n");
        let section = skill
            .split_once("## Ask during an assignment\n")
            .unwrap()
            .1
            .split_once("\n## ")
            .unwrap()
            .0;
        let used: std::collections::BTreeSet<_> = section
            .split("agent-mesh --json ")
            .skip(1)
            .map(|command| {
                let mut words = command.split([' ', '`']);
                match words.next().unwrap() {
                    "question" => words.next().unwrap(),
                    word => word,
                }
            })
            .collect();
        assert_eq!(
            Vec::from_iter(used),
            [
                "answer", "ask", "list", "replies", "reply", "show", "status", "withdraw"
            ]
        );
        for named in [
            "--respondent",
            "--event-id",
            "--open",
            "--assignment",
            "--page",
            "wakes its respondent",
            "Several questions may be open",
            "Never pass `--supervisor`",
        ] {
            assert!(section.contains(named), "{named}");
        }
        // PowerShell reads an unquoted @name as a splat.
        let quoted = section.matches("'@supervisor'").count();
        assert!(quoted > 0);
        assert_eq!(section.matches("@supervisor").count(), quoted);
        for stale in ["--share", "one open question"] {
            assert!(!section.contains(stale), "{stale}");
        }
        assert!(!skill.contains("send a separate question before closing"));
    }

    #[test]
    fn terminal_controls_are_inert() {
        assert_eq!(field(&json!("hello\x1b[2J\nworld")), "hello [2J world");
    }
}
