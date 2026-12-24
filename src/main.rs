mod a2a;
mod cli;
mod hooks;
mod http;
mod installer;
mod integrations;
#[cfg_attr(windows, path = "ipc_windows.rs")]
mod ipc;
#[cfg_attr(windows, path = "login_windows.rs")]
mod login;
mod manage;
mod marketplace;
mod migration;
mod presence;
mod processes;
mod question;
mod remote;
mod repo;
mod runtime;
mod shell;
mod skills;
mod store;
mod timeline;
mod wake;
#[cfg(windows)]
mod windows_identity;

use anyhow::{Context, Result, bail, ensure};
use remote::Operation;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use store::{PeerTaskId, RemoteOutcome, Store, field};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::{sleep, timeout},
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    cli::run().await
}

async fn serve(
    home: PathBuf,
    listen: Option<SocketAddr>,
    public_url: Option<String>,
    on_demand: bool,
) -> Result<()> {
    private_home(&home)?;
    let home = home.canonicalize()?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join("daemon.lock"))?;
    // During shutdown the socket disappears just before the lock is released.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock)
                if on_demand && tokio::time::Instant::now() < deadline =>
            {
                if ipc::connect(&home).await.is_ok() {
                    return Ok(());
                }
                sleep(Duration::from_millis(20)).await;
            }
            Err(e) => return Err(e).context("another daemon owns AGENT_HOME"),
        }
    }
    let providers = Arc::new(wake::Providers::load(&home)?);
    let listen = listen.or_else(|| providers.listener());
    let db = Store::open(&home)?;
    if let Some(key) = providers.wait_binding() {
        db.set_wait_binding(key)?;
    }
    db.check_hosts().await?;
    let mut listener = ipc::Listener::bind(&home)?;
    let http = async {
        if let Some(addr) = listen {
            let tcp = TcpListener::bind(addr).await?;
            a2a::serve(tcp, db.clone(), public_url).await
        } else {
            ensure!(public_url.is_none(), "--public-url requires --listen");
            std::future::pending::<Result<()>>().await
        }
    };
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let local = async {
        loop {
            let accepted = if on_demand && listen.is_none() {
                match timeout(providers.idle_timeout(), listener.accept()).await {
                    Ok(a) => a?,
                    Err(_) if Arc::strong_count(&providers) == 1 && db.jobs()?.is_empty() => {
                        return Ok(());
                    }
                    Err(_) => continue,
                }
            } else {
                listener.accept().await?
            };
            tokio::spawn(handle(
                accepted,
                db.clone(),
                providers.clone(),
                stop.clone(),
            ));
        }
    };
    tokio::select! {
        result = local => result,
        result = http => result,
        result = background(&db, &home, &providers) => result,
        _ = stopped.changed() => Ok(()),
        // A detached Windows daemon may have no console signal handler.
        Ok(()) = ipc::terminate() => Ok(()),
        Ok(()) = tokio::signal::ctrl_c() => Ok(()),
    }
}

async fn handle(
    mut stream: ipc::Server,
    db: Store,
    providers: Arc<wake::Providers>,
    stop: tokio::sync::watch::Sender<bool>,
) {
    let mut shutdown = false;
    let req = async {
        let mut line = String::new();
        let mut reader = BufReader::new((&mut stream).take(131072));
        timeout(Duration::from_secs(5), reader.read_line(&mut line)).await??;
        ensure!(line.ends_with('\n'), "incomplete or oversized request");
        let req: Value = serde_json::from_str(&line)?;
        timeline::guard(&req)?;
        if req["op"] == "stop" {
            shutdown = true;
            return Ok(json!({"stopped":true}));
        }
        dispatch(&db, &providers, req).await
    };
    let reply = match req.await {
        Ok(data) => json!({"ok":true,"data":data}),
        Err(e) => json!({"ok":false,"error":e.to_string()}),
    };
    let _ = stream.write_all(format!("{reply}\n").as_bytes()).await;
    // Dropping a Windows pipe with a pending overlapped write can discard the reply.
    #[cfg(windows)]
    let _ = timeout(Duration::from_secs(5), stream.read_u8()).await;
    if shutdown {
        let _ = stop.send(true);
    }
}

async fn dispatch(db: &Store, providers: &wake::Providers, mut req: Value) -> Result<Value> {
    req["remote_scope"] = json!(providers.scope_remote());
    req["local_scope"] = json!(providers.scope_local());
    req["ttl"] = json!(providers.session_ttl());
    if req["op"] == "join" {
        req["runtime"] = Value::Null;
        req["access"] = Value::Null;
    }
    let write = req["op"] == "runtime-start-write";
    if req["op"] == "runtime-start" || write {
        let native = matches!(field(&req, "provider")?, "claude" | "codex");
        ensure!(
            native || !write,
            "workspace-write requires managed Claude or Codex"
        );
        req["op"] = json!("join");
        req["runtime"] = json!(if native { "cli" } else { "acp" });
        req["access"] = match (native, write) {
            (true, true) => json!("workspace-write"),
            (true, false) => json!("read-only"),
            _ => Value::Null,
        };
        req["wake"] = json!("none");
        req["activity"] = json!("idle");
    }
    if req["op"] == "join" {
        ensure!(
            providers.auto_register() || req["automatic"] != true,
            "automatic registration disabled"
        );
        req["heartbeat_interval"] = json!(providers.heartbeat());
        let provider = field(&req, "provider")?;
        let session = field(&req, "session")?;
        let id = format!("{provider}-{session}");
        if req["automatic"] == true {
            let (wake, target, monitor) = providers.automatic(provider, session);
            req["wake"] = json!(wake);
            req["target"] = json!(target);
            req["monitor"] = json!(monitor);
        }
        req["id"] = json!(id);
    }
    if req["op"] == "register" || req["op"] == "join" {
        let wake = providers.resolve(
            field(&req, "provider")?,
            req["wake"].as_str(),
            req["target"].as_str(),
        )?;
        req["wake"] = json!(wake);
    }
    let op = field(&req, "op")?;
    if op == "peer-add" {
        let token = req["token_env"].as_str();
        let card = remote::discover(field(&req, "url")?, token).await?;
        return db.peer(field(&req, "id")?, card, token);
    }
    let mut t = db.query(&req)?;
    if matches!(op, "join" | "heartbeat")
        && t["provider"] == "agy"
        && t["waiting"] == false
        && providers
            .wait_binding()
            .is_some_and(|key| t["wake"] == "none" || t["wake"] == key)
    {
        t["request_wait"] = json!(true);
    }
    if t["route"] != "out" {
        return Ok(t);
    }
    match op {
        "send" | "delegate" => {
            let id = field(&t, "id")?;
            let op = Operation::Send {
                id,
                text: field(&req, "text")?,
            };
            match exchange(db, &t, op).await {
                Ok(value) => Ok(value),
                Err(e) => {
                    db.update_remote(
                        id,
                        RemoteOutcome::Unconfirmed(format!("Remote delivery unconfirmed: {e}")),
                    )?;
                    bail!("delivery unconfirmed for task {id}: {e}")
                }
            }
        }
        "cancel" => {
            ensure!(
                matches!(t["state"].as_str(), Some("submitted" | "working")),
                "task is already closed"
            );
            let rid = PeerTaskId::from_task(&t).context("delivery still pending")?;
            exchange(db, &t, Operation::Cancel(rid)).await
        }
        _ => Ok(t),
    }
}

async fn exchange(db: &Store, t: &Value, operation: Operation<'_>) -> Result<Value> {
    let peer = db.query(&json!({"op":"inspect","id":t["to"]}))?;
    let outcome = remote::call(
        field(&peer, "endpoint")?,
        peer["token_env"].as_str(),
        operation,
    )
    .await?;
    db.update_remote(field(t, "id")?, outcome)
}

async fn job(db: Store, home: PathBuf, providers: Arc<wake::Providers>, item: Value) -> Result<()> {
    let id = field(&item, "id")?;
    let poll = item["route"] == "out";
    let res = if poll {
        match PeerTaskId::from_task(&item) {
            Ok(rid) => exchange(&db, &item, Operation::Get(rid)).await.map(|_| ()),
            Err(error) => Err(error),
        }
    } else if let Some(item) = db.claim(id)? {
        providers
            .notify(
                &home,
                id,
                field(&item, "workspace")?,
                field(&item, "wake")?,
                item["target"].as_str(),
            )
            .await
    } else {
        return Ok(());
    };
    db.record(id, poll, res.err().map(|e| e.to_string()))
}

async fn background(db: &Store, home: &Path, providers: &Arc<wake::Providers>) -> Result<()> {
    let mut next_probe = tokio::time::Instant::now() + Duration::from_secs(3);
    let mut running = std::collections::HashMap::<String, tokio::task::JoinHandle<()>>::new();
    loop {
        sleep(Duration::from_millis(500)).await;
        if tokio::time::Instant::now() >= next_probe {
            db.check_hosts().await?;
            next_probe = tokio::time::Instant::now() + Duration::from_secs(3);
        }
        running.retain(|_, job| !job.is_finished());
        for item in db.jobs()? {
            let key = format!("{}:{}", item["route"], field(&item, "id")?);
            running.entry(key).or_insert_with(|| {
                let work = job(db.clone(), home.to_path_buf(), providers.clone(), item);
                tokio::spawn(async move {
                    if let Err(e) = work.await {
                        eprintln!("background job: {e}");
                    }
                })
            });
        }
    }
}

fn private_home(home: &Path) -> Result<()> {
    ipc::create_home(home)?;
    ensure!(
        ipc::is_private(home)?,
        "AGENT_HOME must be private to your user (Unix mode 0700 or a private Windows ACL)"
    );
    Ok(())
}
