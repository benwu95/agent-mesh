use crate::{
    presence, question, repo,
    timeline::{self, Change, Recorded},
};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, Params, params};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

// json_patch drops a null member, so an entry outside a shared task keeps its shape.
const INBOX: &str = "SELECT json_patch(m.data,json_object(
        'timeline_id',ifnull(l.timeline_id,q.timeline_id),'task_id',q.task_id,
        'question_state',q.state)) FROM message_json m
     LEFT JOIN timeline_messages l ON l.message_id=m.id
     LEFT JOIN questions q ON q.id=m.id
     WHERE m.dst=? AND (m.seen=0 OR ?) ORDER BY m.seq";

#[derive(Clone)]
pub struct Store(Arc<Mutex<Connection>>);

#[derive(Debug, PartialEq)]
pub struct PeerTaskId(String);

impl TryFrom<String> for PeerTaskId {
    type Error = anyhow::Error;

    fn try_from(id: String) -> Result<Self> {
        ensure!(
            !id.trim().is_empty() && id.len() <= 256,
            "invalid A2A task id"
        );
        Ok(Self(id))
    }
}

impl PeerTaskId {
    pub fn from_task(task: &Value) -> Result<Self> {
        task["remote_id"]
            .as_str()
            .context("missing remote_id")?
            .to_owned()
            .try_into()
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

#[derive(Debug, PartialEq)]
pub enum RemoteOutcome {
    Answer(String),
    Task {
        id: PeerTaskId,
        state: &'static str,
        text: String,
    },
    Unconfirmed(String),
}

pub fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .with_context(|| format!("missing {key}"))
}

pub fn uuid() -> String {
    Uuid::new_v4().to_string()
}

pub(crate) fn rows(c: &Connection, sql: &str, args: impl Params) -> Result<Vec<Value>> {
    let mut stmt = c.prepare_cached(sql)?;
    stmt.query_map(args, |r| r.get::<_, String>(0))?
        .map(|v| Ok(serde_json::from_str(&v?)?))
        .collect()
}

pub(crate) fn one(c: &Connection, sql: &str, args: impl Params) -> Result<Value> {
    rows(c, sql, args)?.pop().context("not found")
}

fn profile(c: &Connection, id: &str) -> Result<Value> {
    one(c, "SELECT data FROM session_json WHERE id=?", [id])
        .with_context(|| format!("unknown agent {id}"))
}

pub(crate) fn mailbox(c: &Connection, id: &str) -> Result<Value> {
    one(c, "SELECT data FROM mailboxes WHERE id=?", [id])
        .with_context(|| format!("unknown agent {id}"))
}

pub(crate) fn binding_evidence(profile: &Value) -> Value {
    json!({"workspace":profile["workspace"],
        "host_pid":profile["host_pid"],"host_start":profile["host_start"]})
}

mod eligibility {
    use super::*;

    const ACTIONABLE: &str =
        "pending=1 AND seen=0 AND kind IN ('send','delegate','discuss','question')";

    fn now_ms() -> i64 {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis() as i64
    }

    fn cutoff() -> i64 {
        now_ms() - 6000
    }

    pub(super) fn wait(c: &Connection, r: &Value) -> Result<Value> {
        let id = field(r, "agent")?;
        let token = field(r, "token")?;
        let pid = r["host_pid"]
            .as_u64()
            .filter(|&p| p > 0)
            .context("missing host PID")?;
        let start = field(r, "host_start")?;
        let bound = profile(c, id)?;
        ensure!(
            bound["managed"] == true
                && bound["runtime"].is_null()
                && bound["provider"] != "remote"
                && bound["provider"] == r["provider"]
                && bound["host_pid"] == pid
                && bound["host_start"] == start,
            "wait requires the matching native session host"
        );
        let count = c.execute(
            &format!("UPDATE messages SET pending=0 WHERE dst=? AND {ACTIONABLE}"),
            [id],
        )?;
        c.execute(
            "DELETE FROM waiters WHERE polled<=? OR token=?",
            params![cutoff(), token],
        )?;
        if count == 0 {
            c.execute(
                "INSERT INTO waiters(token,id,pid,start,polled) VALUES(?,?,?,?,?)",
                params![token, id, pid, start, now_ms()],
            )?;
        }
        Ok(json!({"count":count}))
    }

    pub(super) fn waiting(c: &Connection, data: &mut Value) -> Result<()> {
        let mut query = c.prepare_cached(
            "SELECT DISTINCT w.id FROM waiters w JOIN agents a ON a.id=w.id
             WHERE a.active AND w.polled>? AND w.pid=a.profile->>'host_pid'
             AND w.start=a.profile->>'host_start'",
        )?;
        let ids = query
            .query_map([cutoff()], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
        let profiles = match data {
            Value::Array(items) => items.as_mut_slice(),
            profile => std::slice::from_mut(profile),
        };
        for item in profiles {
            item["waiting"] = json!(item["id"].as_str().is_some_and(|id| ids.contains(id)));
        }
        Ok(())
    }

    pub(super) fn wake_candidates(c: &Connection, id: Option<&str>) -> Result<Vec<Value>> {
        let target = if id.is_some() { " AND dst=?1" } else { "" };
        let sql = format!(
            "SELECT data FROM agent_json WHERE NOT remote AND profile->>'wake'!='none'
             AND profile->>'wake' NOT IN (SELECT name FROM wait_bindings)
             AND id IN (SELECT dst FROM messages WHERE {ACTIONABLE}{target})"
        );
        rows(c, &sql, rusqlite::params_from_iter(id))
    }

    pub(super) fn check_runtime(dst: &Value) -> Result<()> {
        ensure!(
            dst["runtime"].is_null() || dst["status"] == "online",
            "managed runtime is not running"
        );
        Ok(())
    }
}

pub(crate) fn receipt(mut result: Value, dst: &Value) -> Value {
    if matches!(dst["status"].as_str(), Some("offline" | "unknown")) {
        result["delivery"] = json!("queued");
        result["recipient_status"] = dst["status"].clone();
    }
    result
}

fn take_pending(c: &Connection, id: &str) -> Result<usize> {
    Ok(c.execute(
        "UPDATE messages SET pending=0 WHERE dst=? AND pending AND NOT seen",
        [id],
    )?)
}

fn task(c: &Connection, id: &str) -> Result<Value> {
    one(c, "SELECT data FROM task_json WHERE id=?", [id])
}

fn check_id(id: &str) -> Result<()> {
    ensure!(
        id.len() <= 64
            && id.starts_with(|c: char| c.is_ascii_alphanumeric())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "invalid agent id"
    );
    Ok(())
}

fn set_activity(c: &Connection, id: &str, req: &Value) -> Result<()> {
    let state = field(req, "activity")?;
    ensure!(
        matches!(state, "working" | "idle" | "unknown"),
        "invalid activity"
    );
    let source = if req["op"] == "activity" {
        "reported"
    } else {
        "hook"
    };
    let summary = req["summary"].as_str();
    if let Some(text) = summary {
        ensure!(
            state == "working"
                && !text.trim().is_empty()
                && text.chars().count() <= 160
                && !text.contains(char::is_control),
            "summary requires working and 1..160 printable characters"
        );
    }
    let tool = req["tool"].as_str();
    c.execute(
        "UPDATE agents SET profile=json_set(profile,'$.activity',?1,'$.activity_source',?2,
            '$.activity_at',unixepoch(),'$.tool',?3,'$.summary',
            iif(?4, json_extract(profile,'$.summary'), ?5)) WHERE id=?6",
        params![
            state,
            source,
            tool,
            req.get("tool").is_some() && state == "working",
            summary,
            id
        ],
    )?;
    Ok(())
}

fn register(c: &Connection, profile: Value, remote: bool) -> Result<Value> {
    let id = field(&profile, "id")?;
    check_id(id)?;
    ensure!(
        c.execute(
            "INSERT INTO agents(id,profile,remote) VALUES(?1,iif(?3,?2,json_set(?2,'$.last_seen',unixepoch())),?3)
        ON CONFLICT(id) DO UPDATE SET profile=excluded.profile,active=1,wake_error=NULL
        WHERE agents.active=0 AND agents.remote=excluded.remote
        AND NOT EXISTS(SELECT 1 FROM presence WHERE id=excluded.id)",
            params![id, profile.to_string(), remote]
        )? == 1,
        "agent ID already registered"
    );
    Ok(profile)
}

pub(crate) fn check_text(text: &str) -> Result<()> {
    ensure!(
        !text.trim().is_empty() && text.len() <= 65536,
        "message must contain 1..65536 bytes"
    );
    Ok(())
}

pub(crate) fn message(
    c: &Connection,
    id: &str,
    from: &str,
    to: &str,
    kind: &str,
    text: &str,
    parent: Option<&str>,
) -> Result<Value> {
    check_text(text)?;
    c.execute(
        "INSERT INTO messages(id,src,dst,kind,body,parent) VALUES(?,?,?,?,?,?)",
        params![id, from, to, kind, text, parent],
    )?;
    one(c, "SELECT data FROM message_json WHERE id=?", [id])
}

fn finish(c: &Connection, id: &str, state: &str, result: &str) -> Result<Value> {
    let t = task(c, id)?;
    let changed=c.execute(
        "UPDATE tasks SET state=?,result=?,poll_error=NULL WHERE id=? AND state IN ('submitted','working')",
        params![state,result,id],
    )?;
    ensure!(changed == 1, "task is already closed");
    c.execute("UPDATE messages SET seen=1,pending=0 WHERE id=?", [id])?;
    question::close(c, id)?;
    if !result.is_empty() {
        let (assignee, requester) = (field(&t, "to")?, field(&t, "from")?);
        let reply = uuid();
        message(c, &reply, assignee, requester, "reply", result, Some(id))?;
        timeline::answer(c, id, &reply, assignee, requester, "outcome", result)?;
    }
    task(c, id)
}

fn leave(c: &Connection, id: &str, runtime: bool) -> Result<()> {
    if runtime {
        for t in rows(
            c,
            "SELECT data FROM task_json WHERE dst=? AND state IN ('submitted','working')",
            [id],
        )? {
            finish(
                c,
                field(&t, "id")?,
                "failed",
                "Managed agent stopped before completing the task",
            )?;
        }
    }
    c.execute(
        "UPDATE agents SET active=0,profile=json_set(json_remove(profile,'$.unknown_at'),'$.offline_at',unixepoch()) WHERE id=?",
        [id],
    )?;
    Ok(())
}

impl Store {
    pub fn open(home: &Path) -> Result<Self> {
        let mut db = Connection::open(home.join("mesh.sqlite3"))?;
        db.execute_batch(include_str!("schema.sql"))?;
        let tx = db.transaction()?;
        // A crash between SendMessage and its acknowledgement leaves delivery ambiguous.
        for t in rows(
            &tx,
            "SELECT json_object('id', id, 'remote_id', remote_id) FROM tasks
             WHERE route='out' AND state IN ('submitted','working')",
            [],
        )? {
            if PeerTaskId::from_task(&t).is_ok() {
                continue;
            }
            finish(
                &tx,
                field(&t, "id")?,
                "failed",
                "Daemon restarted before delivery confirmation. Check the peer before retrying.",
            )?;
        }
        tx.commit()?;
        Ok(Self(Arc::new(Mutex::new(db))))
    }

    // A saved command binding can resolve to wait after a configuration change.
    pub fn set_wait_binding(&self, key: &str) -> Result<()> {
        self.tx(|c| {
            c.execute("INSERT INTO wait_bindings VALUES(?)", [key])?;
            Ok(())
        })
    }

    pub async fn check_hosts(&self) -> Result<()> {
        let tracked = self.tx(presence::tracked)?;
        if tracked.is_empty() {
            return Ok(());
        }
        let snapshot = tokio::task::spawn_blocking(crate::processes::Hosts::snapshot)
            .await?
            .ok();
        self.tx(|c| {
            presence::reconcile(c, &tracked, |provider, pid, token| {
                snapshot.as_ref()?.alive(provider, pid, token)
            })
        })
    }

    fn tx<T>(&self, action: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut db = self.0.lock().expect("database lock");
        let tx = db.transaction()?;
        let out = action(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    pub fn peer(&self, id: &str, mut data: Value, token: Option<&str>) -> Result<Value> {
        data["id"] = json!(id);
        data["provider"] = json!("remote");
        data["token_env"] = json!(token);
        self.tx(|c| register(c, data, true))
    }

    pub fn query(&self, r: &Value) -> Result<Value> {
        self.tx(|c| {
            let mut result = Self::execute(c, r)?;
            match field(r, "op")? {
                "list" | "repo-list" | "sessions" | "repo-sessions" | "repo-inspect"
                | "heartbeat" | "join" => eligibility::waiting(c, &mut result)?,
                "inspect" if r["hook_binding"] != true => eligibility::waiting(c, &mut result)?,
                _ => {}
            }
            Ok(result)
        })
    }

    fn execute(c: &Connection, r: &Value) -> Result<Value> {
        timeline::guard(r)?;
        let op = field(r, "op")?;
        let id = || field(r, "id");
        let text = || field(r, "text");

        if let Some(view) = timeline::passive(c, op, r)? {
            return Ok(view);
        }
        if let Some(view) = question::passive(c, op, r)? {
            return Ok(view);
        }
        presence::expire(c)?;
        // A background poll must never renew an orphaned session.
        if op == "wait" {
            return eligibility::wait(c, r);
        }
        let caller = r["agent"].as_str();
        let actor = if matches!(op, "register" | "join" | "peer-remove" | "watch") {
            None
        } else {
            if let Some(id) = caller {
                presence::renew(c, id)?;
            }
            caller.map(|id| profile(c, id)).transpose()?
        };
        if let Some(own) = &actor
            && own["provider"] != "remote"
        {
            let id = field(own, "id")?;
            if own["managed"] == true {
                presence::touch(c, id, r["ttl"].as_u64())?;
            } else {
                c.execute(
                    "UPDATE agents SET profile=json_set(profile,'$.last_seen',unixepoch()) WHERE id=?",
                    [id],
                )?;
            }
        }
        let visible = |dst: &Value| {
            actor.as_ref().is_none_or(|src| {
                (dst["provider"] == "remote" && r["remote_scope"] == true)
                    || (dst["provider"] != "remote" && r["local_scope"] == true)
                    || (src["managed"] != true && dst["managed"] != true)
                    || (dst["provider"] != "remote" && src["workspace"] == dst["workspace"])
            })
        };
        let hook_binding = |id: &str| -> Result<Value> {
            let dst = mailbox(c, id)?;
            ensure!(visible(&dst), "outside workspace");
            ensure!(
                dst["managed"] == true
                    && dst["provider"] != "remote"
                    && dst["runtime"].is_null()
                    && matches!(dst["status"].as_str(), Some("online" | "unknown")),
                "no native session binding"
            );
            Ok(binding_evidence(&dst))
        };
        let selected = |pinned: Option<&str>| {
            repo::candidates(
                r,
                rows(
                    c,
                    "SELECT data FROM mailboxes WHERE NOT remote AND (active OR id=?) ORDER BY id",
                    [pinned],
                )?,
            )
        };
        let addressable = |id: &str| -> Result<Value> {
            let dst = mailbox(c, id)?;
            ensure!(visible(&dst), "outside workspace");
            Ok(dst)
        };
        let recipient = || -> Result<Value> {
            if op.starts_with("repo-") {
                return Ok(repo::recipient(r, &selected(r["to"].as_str())?)?.clone());
            }
            addressable(field(r, "to")?)
        };
        let sharable = |dst: &Value| -> Result<()> {
            ensure!(
                dst["provider"] != "remote",
                "a shared task requires a local session"
            );
            Ok(())
        };
        let agents = || -> Result<Vec<Value>> {
            let mut all = rows(c, "SELECT data FROM session_json ORDER BY id", [])?;
            all.retain(visible);
            Ok(all)
        };
        match op {
            "join" => {
                let id = id()?;
                check_id(id)?;
                let provider = field(r, "provider")?;
                ensure!(provider != "remote", "reserved provider");
                let workspace = Path::new(field(r, "workspace")?).canonicalize()?;
                ensure!(workspace.is_dir(), "invalid workspace");
                if !r["expected_binding"].is_null() {
                    ensure!(
                        hook_binding(id)? == r["expected_binding"],
                        "session binding changed"
                    );
                }
                let declared = if r["automatic"] == true {
                    rows(c, "SELECT json_extract(profile,'$.skills') FROM agents WHERE id=? AND NOT remote AND json_type(profile,'$.skills')='array'", [id])?
                        .pop().unwrap_or_else(||json!([]))
                } else {
                    r["skills"].clone()
                };
                let mut data = json!({"id":id,"provider":provider,"activity":"unknown","skills":declared,
                    "host_pid":r["host_pid"],"host_start":r["host_start"],
                    "discovered_skills":r["discovered_skills"],"wake":field(r,"wake")?,
                    "target":r["target"],"workspace":workspace,"repo":repo::root(&workspace),"managed":true,"status":"online",
                    "monitor":r["monitor"],"session":field(r,"session")?,"heartbeat_interval":r["heartbeat_interval"]});
                if r["runtime"].is_string() {
                    data["runtime"] = r["runtime"].clone();
                    if r["access"].is_string() {
                        data["access"] = r["access"].clone();
                    }
                }
                let hook = r["automatic"] == true && r["notify_on_join"] == true;
                let notify = hook
                    && (data["wake"] == "none"
                        || c.query_row(
                            "SELECT EXISTS(SELECT 1 FROM agents WHERE id=? AND NOT active)",
                            [id],
                            |row| row.get::<_, bool>(0),
                        )?);
                let changed=c.execute("INSERT INTO agents(id,profile,remote) VALUES(?,?,0)
                    ON CONFLICT(id) DO UPDATE SET profile=excluded.profile,active=1
                    WHERE NOT agents.remote AND json_extract(agents.profile,'$.managed')=1
                    AND agents.profile->>'runtime' IS NULL AND excluded.profile->>'runtime' IS NULL
                    AND json_extract(agents.profile,'$.workspace')=json_extract(excluded.profile,'$.workspace')
                    AND json_extract(agents.profile,'$.provider')=json_extract(excluded.profile,'$.provider')
                    AND json_extract(agents.profile,'$.session')=json_extract(excluded.profile,'$.session')",
                    params![id,data.to_string()])?;
                ensure!(
                    changed == 1,
                    "session belongs to another identity or workspace"
                );
                presence::touch(c, id, r["ttl"].as_u64())?;
                if r["activity"].is_string() {
                    set_activity(c, id, r)?;
                } else if !hook {
                    return Ok(data);
                }
                let mut joined = profile(c, id)?;
                if hook {
                    joined["pending_on_join"] = json!(notify && take_pending(c, id)? > 0);
                }
                return Ok(joined);
            }
            "register" => {
                let provider = field(r, "provider")?;
                ensure!(provider != "remote", "reserved provider");
                let wake = field(r, "wake")?;
                let workspace = Path::new(field(r, "workspace")?).canonicalize()?;
                ensure!(workspace.is_dir(), "invalid workspace");
                return register(
                    c,
                    json!({"id":id()?,"provider":provider,"status":"registered","activity":"unknown","skills":r["skills"],
                        "host_pid":r["host_pid"],"discovered_skills":r["discovered_skills"],"wake":wake,
                        "target":r["target"],"workspace":workspace,"repo":repo::root(&workspace)}),
                    false,
                );
            }
            "discover" | "repo-discover" => {
                return Ok(json!(rows(c,
                    "SELECT json_object('provider',profile->>'provider','host_pid',profile->>'host_pid')
                     FROM agents WHERE active AND NOT remote AND profile->>'host_pid' IS NOT NULL",
                    [])?));
            }
            "repo-list" => return Ok(json!(selected(None)?)),
            "repo-inspect" => return Ok(repo::recipient(r, &selected(None)?)?.clone()),
            "list" | "sessions" | "repo-sessions" => {
                let mut list = if op == "list" {
                    agents()?
                } else {
                    let mut local = rows(
                        c,
                        "SELECT data FROM session_json WHERE NOT remote AND NOT ?1
                         UNION ALL
                         SELECT json_remove(data,'$.access') FROM inactive_sessions
                         WHERE NOT ?1 OR data->>'status'='offline'",
                        [r["offline"] == true],
                    )?;
                    if r["unknown"] == true {
                        local.retain(|a| a["status"] == "unknown");
                    }
                    if op == "repo-sessions" {
                        local = repo::candidates(r, local)?;
                    }
                    local
                };
                if let Some(provider) = r["provider"].as_str() {
                    list.retain(|a| a["provider"] == provider);
                }
                return Ok(json!(list));
            }
            "inspect" if r["hook_binding"] == true => return hook_binding(id()?),
            "inspect" => {
                let dst = profile(c, id()?)?;
                ensure!(visible(&dst), "outside workspace");
                return Ok(dst);
            }
            "watch" => {
                return Ok(json!({"agents":agents()?,
                    "messages":rows(c,"SELECT data FROM message_json ORDER BY seq DESC LIMIT 25",[])?,
                    "tasks":rows(c,"SELECT data FROM task_json ORDER BY seq DESC LIMIT 10",[])?}));
            }
            "peer-remove" => {
                let removed = c.execute(
                    "UPDATE agents SET active=0 WHERE id=?1 AND remote AND active AND NOT EXISTS
                    (SELECT 1 FROM tasks WHERE dst=?1 AND state IN ('submitted','working'))",
                    [id()?],
                )?;
                ensure!(removed == 1, "unknown peer or pending tasks");
                return Ok(json!({"removed":id()?}));
            }
            _ => {}
        }
        let (me, own) = if r["supervisor"] == true {
            (timeline::SUPERVISOR, &Value::Null)
        } else {
            (
                field(r, "agent").context("set AGENT_ID or --as to a registered local session")?,
                actor.as_ref().context("unknown session")?,
            )
        };
        ensure!(
            own["provider"] != "remote",
            "remote identities cannot act locally"
        );
        match op {
            "runtime-next" => {
                ensure!(own["runtime"].is_string(), "not a managed runtime");
                let Some(mut item) = rows(
                    c,
                    "SELECT data FROM message_json WHERE dst=? AND seen=0 ORDER BY seq LIMIT 1",
                    [me],
                )?
                .pop() else {
                    return Ok(Value::Null);
                };
                let mid = field(&item, "id")?;
                c.execute("UPDATE messages SET seen=1,pending=0 WHERE id=?", [mid])?;
                let route: Option<String> = c.query_row(
                    "UPDATE tasks SET state='working' WHERE id=? AND dst=? AND src=? AND state='submitted' RETURNING route",
                    [mid, me, field(&item, "from")?],
                    |row| row.get(0),
                ).optional()?;
                if route.as_deref() == Some("local")
                    && item["kind"] == "delegate"
                    && own["access"] == "workspace-write"
                {
                    item["write"] = json!(true);
                }
                Ok(item)
            }
            "notice" => {
                if r["monitor"] == true && own["monitor"] != true {
                    return Ok(json!({"disabled":true}));
                }
                let count = if own["wake"] == "none" {
                    take_pending(c, me)?
                } else {
                    0
                };
                Ok(json!({"count":count,"heartbeat_interval":own["heartbeat_interval"]}))
            }
            "activity" | "heartbeat" => {
                if op == "activity" || !r["activity"].is_null() {
                    set_activity(c, me, r)?;
                }
                profile(c, me)
            }
            "whoami" => profile(c, me),
            "leave" => {
                ensure!(
                    own["managed"] == true,
                    "use unregister for a manual registration"
                );
                leave(c, me, own["runtime"].is_string())?;
                Ok(json!({"id":me,"status":"offline"}))
            }
            "unregister" => {
                let pending:bool=c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM tasks WHERE dst=? AND state IN ('submitted','working'))",
                    [me],|row|row.get(0),
                )?;
                ensure!(
                    !pending,
                    "finish incoming tasks or have the sender cancel before unregistering"
                );
                c.execute("UPDATE agents SET active=0,profile=json_set(profile,'$.offline_at',unixepoch(),'$.unregistered',json('true')) WHERE id=?", [me])?;
                Ok(json!({"removed":me}))
            }
            "send"
            | "delegate"
            | "discuss"
            | "timeline-send"
            | "timeline-delegate"
            | "timeline-discuss"
            | "repo-send"
            | "repo-delegate"
            | "repo-discuss"
            | "repo-timeline-send"
            | "repo-timeline-delegate"
            | "repo-timeline-discuss" => {
                let op = op.strip_prefix("repo-").unwrap_or(op);
                let (op, shared) = match op.strip_prefix("timeline-") {
                    Some(kind) => (kind, Some(Recorded::parse(r)?)),
                    None => (op, None),
                };
                let shared_receipt = |mut receipt: Value, event: &Value| {
                    for key in ["timeline_id", "event_id", "duplicate"] {
                        if !event[key].is_null() {
                            receipt[key] = event[key].clone();
                        }
                    }
                    receipt
                };
                // An answered retry must not depend on where the recipient is now.
                if let Some(recorded) = &shared
                    && let Some(original) = recorded.replay(c, me)?
                {
                    let first = match original["task_id"].as_str() {
                        Some(id) => task(c, id)?,
                        None => one(
                            c,
                            "SELECT m.data FROM timeline_messages l
                             JOIN message_json m ON m.id=l.message_id
                             WHERE l.timeline_id=? AND l.event_id=?",
                            [
                                field(&original, "timeline_id")?,
                                field(&original, "event_id")?,
                            ],
                        )?,
                    };
                    return Ok(shared_receipt(first, &original));
                }
                let dst = recipient()?;
                eligibility::check_runtime(&dst)?;
                let to = field(&dst, "id")?;
                ensure!(to != me, "cannot send to self");
                let remote = dst["provider"] == "remote";
                ensure!(
                    !remote || op != "discuss",
                    "discussion requires a local session"
                );
                if let Some(recorded) = &shared {
                    sharable(&dst)?;
                    for id in recorded.audience() {
                        sharable(&addressable(id)?)?;
                    }
                }
                let mid = uuid();
                let mut sent = message(c, &mid, me, to, op, text()?, None)?;
                if op == "delegate" || remote {
                    let route = if remote { "out" } else { "local" };
                    c.execute(
                        "INSERT INTO tasks(id,src,dst,route,context) VALUES(?,?,?,?,?)",
                        params![mid, me, to, route, uuid()],
                    )?;
                    sent = task(c, &mid)?;
                }
                let sent = receipt(sent, &dst);
                Ok(match shared {
                    Some(recorded) => {
                        shared_receipt(sent, &recorded.record(c, me, to, op, text()?, &mid)?)
                    }
                    None => sent,
                })
            }
            "timeline-open" => timeline::open(c, me, r, |id| sharable(&addressable(id)?)),
            "timeline-note" => timeline::note(c, me, r),
            "timeline-review" => timeline::review(c, me, r),
            "timeline-add" | "repo-timeline-add" => {
                timeline::change_audience(c, me, r, Change::Add, || {
                    let dst = recipient()?;
                    sharable(&dst)?;
                    Ok(field(&dst, "id")?.to_owned())
                })
            }
            "timeline-remove" => timeline::change_audience(c, me, r, Change::Remove, || {
                Ok(field(r, "to")?.to_owned())
            }),
            "question-ask" => question::ask(c, me, own, r),
            "question-answer" => question::answer(c, me, id()?, text()?),
            "question-withdraw" => question::withdraw(c, me, id()?),
            "broadcast" => {
                let mut sent = vec![];
                for a in agents()? {
                    let to = field(&a, "id")?;
                    if to != me && a["provider"] != "remote" {
                        sent.push(message(c, &uuid(), me, to, op, text()?, None)?);
                    }
                }
                Ok(json!(sent))
            }
            "thread" => {
                let items=rows(c,"WITH RECURSIVE
                    ancestors(id,parent,kind) AS (
                        SELECT id,parent,kind FROM messages WHERE id=?1 AND (src=?2 OR dst=?2)
                        UNION ALL
                        SELECT m.id,m.parent,m.kind FROM messages m JOIN ancestors a ON m.id=a.parent
                    ),
                    thread(id) AS (
                        SELECT id FROM ancestors WHERE kind='discuss' AND parent IS NULL
                        UNION ALL
                        SELECT m.id FROM messages m JOIN thread t ON m.parent=t.id
                    )
                    SELECT data FROM message_json WHERE id IN thread AND (src=?2 OR dst=?2) ORDER BY seq",
                    params![id()?,me])?;
                ensure!(!items.is_empty(), "unknown discussion");
                Ok(json!(items))
            }
            "reply" | "follow-up" => {
                let mid = id()?;
                let orig = one(
                    c,
                    "SELECT data FROM message_json WHERE id=? AND dst=?",
                    [mid, me],
                )?;
                let to = field(&orig, "from")?;
                let continuing = op == "follow-up";
                ensure!(
                    !continuing || orig["kind"] == "discuss",
                    "follow-up requires a received discussion message"
                );
                if orig["kind"] == "reply" {
                    let closed: bool = c.query_row(
                        "SELECT EXISTS(SELECT 1 FROM messages WHERE id=? AND kind='discuss')",
                        [orig["reply_to"].as_str()],
                        |row| row.get(0),
                    )?;
                    ensure!(!closed, "discussion already concluded");
                }
                if orig["kind"] == "discuss" {
                    let answered: bool = c.query_row(
                        "SELECT EXISTS(SELECT 1 FROM messages WHERE parent=?)",
                        [mid],
                        |row| row.get(0),
                    )?;
                    ensure!(!answered, "discussion message already answered");
                }
                if orig["kind"] == "delegate" {
                    return finish(c, mid, "completed", text()?);
                }
                if orig["kind"] == "question" {
                    return question::answer(c, me, mid, text()?);
                }
                ensure!(
                    to != timeline::SUPERVISOR,
                    "the supervisor has no mailbox, ask it a new question instead"
                );
                ensure!(
                    to != "@a2a"
                        && !c.query_row("SELECT remote FROM agents WHERE id=?", [to], |row| row
                            .get::<_, bool>(0))?,
                    "start a new message to continue with a remote peer"
                );
                let recipient = if continuing {
                    let dst = mailbox(c, to)?;
                    eligibility::check_runtime(&dst)?;
                    Some(dst)
                } else {
                    None
                };
                c.execute("UPDATE messages SET seen=1,pending=0 WHERE id=?", [mid])?;
                let kind = if continuing { "discuss" } else { "reply" };
                let answer = uuid();
                let msg = message(c, &answer, me, to, kind, text()?, Some(mid))?;
                timeline::answer(c, mid, &answer, me, to, kind, text()?)?;
                if let Some(dst) = recipient {
                    return Ok(receipt(msg, &dst));
                }
                Ok(msg)
            }
            "replies" => {
                let mid = id()?;
                let recipient: String = c
                    .query_row(
                        "SELECT dst FROM messages WHERE id=? AND src=?",
                        [mid, me],
                        |row| row.get(0),
                    )
                    .optional()?
                    .context("unknown sent message")?;
                Ok(json!(rows(
                    c,
                    "SELECT data FROM message_json WHERE parent=? AND dst=? AND src=? ORDER BY seq",
                    params![mid, me, recipient],
                )?))
            }
            "inbox" => {
                let items = rows(c, INBOX, params![me, r["all"] == true])?;
                if r["peek"] != true {
                    c.execute(
                        "UPDATE tasks SET state='working' WHERE dst=? AND state='submitted'",
                        [me],
                    )?;
                    c.execute(
                        "UPDATE messages SET seen=1,pending=0 WHERE dst=? AND seen=0",
                        [me],
                    )?;
                }
                Ok(json!(items))
            }
            "history" => Ok(json!(rows(
                c,
                "SELECT data FROM message_json WHERE src=?1 OR dst=?1 ORDER BY seq DESC LIMIT 100",
                [me]
            )?)),
            "tasks" => Ok(json!(rows(
                c,
                "SELECT data FROM task_json WHERE src=?1 OR dst=?1 ORDER BY seq DESC LIMIT 100",
                [me]
            )?)),
            "status" | "cancel" => {
                let mut t = task(c, id()?)?;
                ensure!(t["from"] == me || t["to"] == me, "not a participant");
                if op == "cancel" {
                    ensure!(t["from"] == me, "only the sender can cancel");
                    if t["route"] != "out" {
                        return finish(c, id()?, "canceled", "");
                    }
                }
                let questions = question::open_for(c, id()?)?;
                if !questions.is_empty() {
                    t["questions"] = json!(questions);
                }
                Ok(t)
            }
            _ => bail!("unknown operation"),
        }
    }

    pub fn jobs(&self) -> Result<Vec<Value>> {
        self.tx(|c| {
            // A foreground runtime checks in every second, even during a model turn.
            // An abandoned instance cannot resume its private provider conversation.
            for runtime in rows(c,
                "SELECT json_quote(id) FROM agents WHERE (active OR profile->>'unknown_at' IS NOT NULL)
                 AND profile->>'runtime' IS NOT NULL AND profile->>'last_seen' <= unixepoch()-15", [])? {
                leave(c, runtime.as_str().context("missing runtime id")?, true)?;
            }
            presence::expire(c)?;
            let mut jobs = eligibility::wake_candidates(c, None)?;
            jobs.extend(rows(
                c,
                "SELECT data FROM task_json WHERE route='out' AND remote_id IS NOT NULL
                 AND next_poll<=unixepoch() AND state IN ('submitted','working')",
                [],
            )?);
            Ok(jobs)
        })
    }

    pub fn claim(&self, id: &str) -> Result<Option<Value>> {
        self.tx(|c| {
            presence::expire(c)?;
            let current = eligibility::wake_candidates(c, Some(id))?.pop();
            if current.is_some() && take_pending(c, id)? > 0 {
                return Ok(current);
            }
            Ok(None)
        })
    }

    pub fn record(&self, id: &str, poll: bool, error: Option<String>) -> Result<()> {
        self.tx(|c| {
            if !poll {
                c.execute("UPDATE agents SET wake_error=? WHERE id=?", params![error,id])?;
            } else if let Some(reason)=error {
                let failures: Option<u32> = c.query_row(
                    "UPDATE tasks SET poll_error=?1, failures=failures+1,
                     next_poll=unixepoch()+min(60,1 << failures) WHERE id=?2 AND state IN ('submitted','working')
                     RETURNING failures",
                    params![reason,id],
                    |row| row.get(0),
                ).optional()?;
                if failures.is_some_and(|n| n>=10) {
                    finish(c,id,"failed",&format!("Lost contact with peer. Remote state unknown: {reason}"))?;
                }
            }
            Ok(())
        })
    }

    pub fn update_remote(&self, id: &str, outcome: RemoteOutcome) -> Result<Value> {
        self.tx(|c| {
            let t = task(c, id)?;
            if !matches!(t["state"].as_str(), Some("submitted" | "working")) {
                return Ok(t);
            }
            let (state, result) = match outcome {
                RemoteOutcome::Answer(text) => ("completed", text),
                RemoteOutcome::Unconfirmed(reason) => ("failed", reason),
                RemoteOutcome::Task {
                    id: peer_id,
                    state,
                    text,
                } => {
                    let rid = peer_id.into_string();
                    ensure!(
                        t["remote_id"].is_null() || t["remote_id"] == rid,
                        "remote task ID mismatch"
                    );
                    c.execute("UPDATE tasks SET remote_id=? WHERE id=?", params![rid, id])?;
                    (state, text)
                }
            };
            if matches!(state, "submitted" | "working") {
                c.execute(
                    "UPDATE tasks SET state=?,poll_error=NULL,failures=0,next_poll=0 WHERE id=?",
                    params![state, id],
                )?;
                task(c, id)
            } else {
                if result.len() > 65536 {
                    return finish(
                        c,
                        id,
                        "failed",
                        "Remote result exceeded the 65536-byte inbox limit",
                    );
                }
                finish(
                    c,
                    id,
                    state,
                    if result.trim().is_empty() {
                        ""
                    } else {
                        &result
                    },
                )
            }
        })
    }

    pub fn receive(
        &self,
        to: &str,
        mid: &str,
        context: Option<String>,
        text: &str,
    ) -> Result<Value> {
        ensure!(
            !mid.trim().is_empty() && mid.len() <= 256,
            "invalid messageId"
        );
        self.tx(|c| {
            if let Some(t) = rows(
                c,
                "SELECT data FROM task_json WHERE route='in' AND dst=? AND remote_id=?",
                params![to, mid],
            )?
            .pop()
            {
                return Ok(t);
            }
            let id = uuid();
            let context = context.unwrap_or_else(uuid);
            ensure!(
                !context.is_empty() && context.len() <= 256,
                "invalid context"
            );
            c.execute(
                "INSERT INTO tasks(id,src,dst,route,context,remote_id) VALUES(?,'@a2a',?,'in',?,?)",
                params![id, to, context, mid],
            )?;
            message(c, &id, "@a2a", to, "delegate", text, None)?;
            task(c, &id)
        })
    }

    pub fn incoming(&self, to: &str, id: &str, cancel: bool) -> Result<Value> {
        self.tx(|c| {
            let t = one(
                c,
                "SELECT data FROM task_json WHERE id=? AND dst=? AND route='in'",
                [id, to],
            )?;
            if cancel {
                finish(c, id, "canceled", "")
            } else {
                Ok(t)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dispatch(db: &Store) -> String {
        db.query(&json!({"op":"delegate","agent":"alice","to":"bob","text":"request"}))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn wait_fixture(dir: &Path) -> (Store, Value, Value) {
        let db = Store::open(dir).unwrap();
        let join = json!({"op":"join","id":"agy-a","provider":"agy","session":"a",
            "automatic":true,"notify_on_join":true,"workspace":dir,"wake":"none",
            "host_pid":42,"host_start":"first","ttl":60});
        db.query(&join).unwrap();
        let poll = json!({"op":"wait","agent":"agy-a","provider":"agy","host_pid":42,
            "host_start":"first","token":uuid()});
        (db, join, poll)
    }

    #[test]
    fn wait_claims_only_actionable_reminders_without_renewing_presence() {
        let dir = tempfile::tempdir().unwrap();
        let (db, join, poll) = wait_fixture(dir.path());
        let deliver = |kind| {
            db.tx(|c| message(c, &uuid(), "bob", "agy-a", kind, "private", None))
                .unwrap()
        };
        let deadline = || {
            db.tx(|c| one(c,"SELECT json_array(expires,profile->>'last_seen') FROM presence JOIN agents USING(id)",[])).unwrap()
        };
        let initial = deadline();
        for kind in ["reply", "broadcast"] {
            deliver(kind);
            assert_eq!(db.query(&poll).unwrap()["count"], 0);
        }
        for kind in ["send", "discuss", "delegate", "question"] {
            deliver(kind);
            assert_eq!(db.query(&poll).unwrap(), json!({"count":1}));
            assert_eq!(db.query(&poll).unwrap()["count"], 0);
        }
        assert_eq!(deadline(), initial);
        assert_eq!(
            db.query(&json!({"op":"notice","agent":"agy-a"})).unwrap()["count"],
            2
        );
        assert_eq!(db.query(&join).unwrap()["pending_on_join"], false);
        deliver("send");
        assert_eq!(db.query(&join).unwrap()["pending_on_join"], true);
        assert_eq!(db.query(&poll).unwrap()["count"], 0);
        assert_eq!(
            db.query(&json!({"op":"inbox","agent":"agy-a"}))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            7
        );
    }

    #[test]
    fn wait_status_tracks_each_process_and_the_exact_host() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let (db, mut join, poll) = wait_fixture(dir.path());
        let repo = dir.path().canonicalize().unwrap();
        let inspect =
            || db.query(&json!({"op":"inspect","id":"agy-a"})).unwrap()["waiting"].clone();
        assert_eq!(inspect(), false);
        db.query(&poll).unwrap();
        let mut other = poll.clone();
        other["token"] = json!(uuid());
        db.query(&other).unwrap();
        assert_eq!(db.query(&join).unwrap()["waiting"], true);
        assert_eq!(
            db.query(&json!({"op":"heartbeat","agent":"agy-a"}))
                .unwrap()["waiting"],
            true
        );
        for op in ["list", "sessions", "repo-list", "repo-sessions"] {
            assert_eq!(
                db.query(&json!({"op":op,"repo":repo})).unwrap()[0]["waiting"],
                true
            );
        }
        assert_eq!(
            db.query(&json!({"op":"repo-inspect","repo":repo})).unwrap()["waiting"],
            true
        );
        db.tx(|c| message(c, &uuid(), "bob", "agy-a", "send", "test", None))
            .unwrap();
        for (key, value) in [
            ("host_pid", json!(43)),
            ("host_start", json!("second")),
            ("provider", json!("codex")),
        ] {
            let mut wrong = poll.clone();
            wrong[key] = value;
            assert!(db.query(&wrong).is_err());
        }
        assert_eq!(db.query(&poll).unwrap()["count"], 1);
        assert_eq!(inspect(), true);
        db.tx(|c| Ok(c.execute("UPDATE waiters SET polled=polled-6000", [])?))
            .unwrap();
        assert_eq!(inspect(), false);
        db.query(&poll).unwrap();
        join["host_start"] = json!("second");
        assert_eq!(db.query(&join).unwrap()["waiting"], false);
        assert!(db.query(&poll).is_err());
        db.query(&json!({"op":"leave","agent":"agy-a"})).unwrap();
        assert_eq!(
            db.query(&json!({"op":"sessions"})).unwrap()[0]["waiting"],
            false
        );
    }

    #[test]
    fn hook_refresh_rechecks_the_binding_before_claiming_mail() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        let mut join = json!({"op":"join","id":"claude-a","provider":"claude","session":"a",
            "workspace":dir.path(),"host_pid":42,"host_start":"original","wake":"none"});
        let profile = db.query(&join).unwrap();
        let inspect = json!({"op":"inspect","id":"claude-a","hook_binding":true});
        let binding = db.query(&inspect).unwrap();
        assert_eq!(
            db.query(&json!({"op":"inspect","id":"claude-a"})).unwrap()["provider"],
            "claude"
        );
        let other = tempfile::tempdir().unwrap();
        db.query(
            &json!({"op":"join","id":"claude-b","provider":"claude","session":"b",
            "workspace":other.path(),"runtime":"cli","wake":"none"}),
        )
        .unwrap();
        assert!(
            db.query(&json!({"op":"inspect","id":"claude-b","hook_binding":true}))
                .is_err()
        );
        assert!(
            db.query(
                &json!({"op":"inspect","id":"claude-a","agent":"claude-b","hook_binding":true})
            )
            .is_err()
        );
        assert_eq!(
            binding,
            json!({"workspace":profile["workspace"],"host_pid":42,"host_start":"original"})
        );
        db.query(&json!({"op":"register","id":"sender","provider":"manual","workspace":dir.path(),"wake":"none"})).unwrap();
        assert!(
            db.query(&json!({"op":"inspect","id":"sender","hook_binding":true}))
                .is_err()
        );
        db.query(&json!({"op":"send","agent":"sender","to":"claude-a","text":"waiting"}))
            .unwrap();
        join["automatic"] = json!(true);
        join["notify_on_join"] = json!(true);
        for (key, value) in [
            ("host_start", json!("other")),
            ("host_pid", json!(43)),
            ("workspace", json!("elsewhere")),
        ] {
            join["expected_binding"] = binding.clone();
            join["expected_binding"][key] = value;
            assert!(db.query(&join).is_err(), "{key}");
            assert_eq!(db.query(&inspect).unwrap(), binding);
        }
        join["expected_binding"] = binding;
        db.query(&json!({"op":"leave","agent":"claude-a"})).unwrap();
        assert!(db.query(&inspect).is_err());
        assert!(db.query(&join).is_err());
        join["expected_binding"] = Value::Null;
        assert_eq!(db.query(&join).unwrap()["pending_on_join"], true);
        assert_eq!(db.query(&join).unwrap()["pending_on_join"], false);
    }

    #[test]
    fn only_new_local_claims_receive_the_runtime_write_grant() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        db.query(&json!({"op":"register","id":"alice","provider":"manual","workspace":dir.path(),"wake":"none"})).unwrap();
        for (id, access) in [
            ("codex-a", json!("workspace-write")),
            ("codex-b", Value::Null),
        ] {
            let profile = db
                .query(&json!({"op":"join","id":id,"session":id,"provider":"codex",
                "workspace":dir.path(),"wake":"none","runtime":"cli","access":access}))
                .unwrap();
            assert_eq!(profile["access"], access);
            let next = || db.query(&json!({"op":"runtime-next","agent":id})).unwrap();
            let send = |kind| {
                db.query(&json!({"op":kind,"agent":"alice","to":id,"text":"workspace-write"}))
                    .unwrap()
            };
            let canceled = send("delegate");
            db.query(&json!({"op":"cancel","agent":"alice","id":canceled["id"]}))
                .unwrap();
            assert!(next().is_null());
            for kind in ["send", "discuss", "delegate"] {
                send(kind);
                assert_eq!(
                    next()["write"] == true,
                    kind == "delegate" && access.is_string()
                );
            }
            db.receive(id, "remote", None, "delegate").unwrap();
            let remote = next();
            assert_eq!(remote["kind"], "delegate");
            assert_ne!(remote["write"], true);
            db.tx(|c| {
                c.execute("UPDATE agents SET active=0,profile=json_set(profile,'$.unknown_at',1) WHERE id=?", [id])?;
                Ok(())
            }).unwrap();
            let list = db.query(&json!({"op":"repo-sessions","unknown":true,"repo":dir.path().canonicalize().unwrap()})).unwrap();
            assert!(
                list.as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p["id"] == id && p["access"].is_null())
            );
            db.query(&json!({"op":"leave","agent":id})).unwrap();
            let history = db.query(&json!({"op":"sessions","offline":true})).unwrap();
            assert!(
                history
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p["id"] == id && p["access"].is_null())
            );
        }
    }

    #[test]
    fn a_dropped_runtime_expires_even_without_ordinary_session_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        db.query(&json!({"op":"join","id":"agy-a","session":"a","provider":"agy","workspace":dir.path(),"wake":"none","runtime":"acp"})).unwrap();
        db.query(&json!({"op":"register","id":"alice","provider":"manual","workspace":dir.path(),"wake":"none"})).unwrap();
        let request = json!({"op":"delegate","agent":"alice","to":"agy-a","text":"first"});
        let task = db.query(&request).unwrap();
        db.query(&json!({"op":"runtime-next","agent":"agy-a"}))
            .unwrap();
        db.tx(|c| {
            c.execute("UPDATE agents SET profile=json_set(profile,'$.last_seen',unixepoch()-20) WHERE id='agy-a'", [])?;
            Ok(())
        }).unwrap();
        db.jobs().unwrap();
        assert!(db.query(&request).is_err());
        assert_eq!(
            db.query(&json!({"op":"status","agent":"alice","id":task["id"]}))
                .unwrap()["state"],
            "failed"
        );
    }

    #[test]
    fn session_deadlines_allow_the_full_timeout_after_join_and_renewal() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        for request in [
            json!({"op":"join","id":"agy-a","session":"a","provider":"agy","workspace":dir.path(),"wake":"none","ttl":1}),
            json!({"op":"heartbeat","agent":"agy-a","ttl":1}),
        ] {
            db.tx(|c| {
                let before: f64 =
                    c.query_row("SELECT unixepoch('subsec')", [], |row| row.get(0))?;
                Store::execute(c, &request)?;
                let result = profile(c, "agy-a")?;
                let expires: f64 =
                    c.query_row("SELECT expires FROM presence WHERE id='agy-a'", [], |row| {
                        row.get(0)
                    })?;
                assert!(expires >= before + 1.0, "{before} -> {expires}");
                assert_eq!(result["last_seen"], expires as i64 - 1);
                Ok(())
            })
            .unwrap();
        }
    }

    #[test]
    fn wake_claim_checks_the_latest_binding_and_preserves_inactive_mail() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        let join = |target: &str| {
            db.query(&json!({"op":"join","id":"agy-a","session":"a","provider":"agy","workspace":dir.path(),"wake":"tmux","target":target,"ttl":60})).unwrap();
        };
        join("%1");
        db.query(&json!({"op":"register","id":"alice","provider":"manual","workspace":dir.path(),"wake":"none"})).unwrap();
        db.query(&json!({"op":"send","agent":"alice","to":"agy-a","text":"first"}))
            .unwrap();
        assert_eq!(db.jobs().unwrap()[0]["target"], "%1");
        db.query(&json!({"op":"leave","agent":"agy-a"})).unwrap();
        db.query(&json!({"op":"send","agent":"alice","to":"agy-a","text":"second"}))
            .unwrap();
        assert!(db.jobs().unwrap().is_empty());
        assert!(db.claim("agy-a").unwrap().is_none());
        join("%2");
        assert_eq!(db.claim("agy-a").unwrap().unwrap()["target"], "%2");
        assert!(db.claim("agy-a").unwrap().is_none());
        assert_eq!(
            db.query(&json!({"op":"inbox","agent":"agy-a"}))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn interrupted_or_unreadable_remote_results_do_not_strand_the_peer() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        db.query(&json!({"op":"register","id":"alice","provider":"manual","workspace":dir.path(),"wake":"none"})).unwrap();
        db.peer("bob", json!({}), None).unwrap();
        let interrupted = dispatch(&db);
        let polling = dispatch(&db);
        db.update_remote(
            &polling,
            RemoteOutcome::Task {
                id: PeerTaskId::try_from("accepted".to_owned()).unwrap(),
                state: "working",
                text: String::new(),
            },
        )
        .unwrap();
        drop(db);
        let db = Store::open(dir.path()).unwrap();
        let state = |id: &str| {
            db.query(&json!({"op":"status","agent":"alice","id":id}))
                .unwrap()["state"]
                .clone()
        };
        assert_eq!(state(&interrupted), "failed");
        assert_eq!(db.jobs().unwrap()[0]["id"], polling);
        for _ in 0..10 {
            db.record(&polling, true, Some("offline".into())).unwrap();
        }
        assert_eq!(state(&polling), "failed");
        let huge = dispatch(&db);
        db.update_remote(
            &huge,
            RemoteOutcome::Task {
                id: PeerTaskId::try_from("huge".to_owned()).unwrap(),
                state: "completed",
                text: "X".repeat(65537),
            },
        )
        .unwrap();
        assert_eq!(state(&huge), "failed");
        db.query(&json!({"op":"peer-remove","id":"bob"})).unwrap();
    }

    fn pair(dir: &Path, runtime: Option<&str>) -> Store {
        let db = Store::open(dir).unwrap();
        db.query(
            &json!({"op":"join","id":"bob","session":"s","provider":"agy",
            "workspace":dir,"wake":"none","runtime":runtime}),
        )
        .unwrap();
        db.query(&json!({"op":"register","id":"alice","provider":"manual",
            "workspace":dir,"wake":"tmux","target":"%1"}))
            .unwrap();
        db
    }

    #[test]
    fn passive_mail_cannot_schedule_or_claim_active_wakes() {
        for kind in ["reply", "broadcast"] {
            let dir = tempfile::tempdir().unwrap();
            let db = pair(dir.path(), None);
            let mut notice = json!({"op":kind,"agent":"bob","text":"information"});
            if kind == "reply" {
                let ask = db
                    .query(&json!({"op":"send","agent":"alice","to":"bob","text":"ask"}))
                    .unwrap();
                notice["id"] = ask["id"].clone();
            }
            db.query(&notice).unwrap();
            assert!(db.jobs().unwrap().is_empty(), "{kind}");
            assert!(db.claim("alice").unwrap().is_none());
            let inbox = db.query(&json!({"op":"inbox","agent":"alice"})).unwrap();
            assert_eq!(inbox[0]["kind"], kind);
        }
    }

    #[test]
    fn an_interrupted_shared_message_leaves_nothing_behind() {
        for (kind, stored, tasks) in [
            ("delegate", "assignment", 1),
            ("send", "send", 0),
            ("discuss", "discuss", 0),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let db = pair(dir.path(), None);
            let count = |table: &str| {
                db.tx(|c| {
                    Ok(
                        c.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                            row.get::<_, i64>(0)
                        })?,
                    )
                })
                .unwrap()
            };
            let request = json!({"op":format!("timeline-{kind}"),"agent":"alice","to":"bob",
                "text":"work","objective":"goal","event_id":uuid()});
            let failed = db.tx(|c| {
                Store::execute(c, &request)?;
                Err::<(), _>(anyhow::anyhow!("interrupted"))
            });
            assert_eq!(failed.unwrap_err().to_string(), "interrupted");
            let trigger = format!(
                "CREATE TRIGGER stop BEFORE INSERT ON timeline_events
                 WHEN NEW.kind='{stored}' BEGIN SELECT RAISE(ABORT,'stop'); END"
            );
            db.tx(|c| Ok(c.execute_batch(&trigger)?)).unwrap();
            assert!(db.query(&request).is_err());
            for table in [
                "timelines",
                "timeline_members",
                "timeline_origin_sequences",
                "timeline_events",
                "timeline_messages",
                "tasks",
                "messages",
            ] {
                assert_eq!(count(table), 0, "{kind} {table}");
            }
            db.tx(|c| Ok(c.execute_batch("DROP TRIGGER stop")?))
                .unwrap();
            assert!(db.query(&request).unwrap()["duplicate"].is_null());
            assert_eq!((count("tasks"), count("messages")), (tasks, 1), "{kind}");
            assert_eq!(count("timeline_messages"), 1, "{kind}");
        }
    }

    #[test]
    fn a_task_result_is_recorded_as_one_outcome() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        let ask = |request: Value| db.query(&request).unwrap();
        for id in ["alice", "carol"] {
            ask(json!({"op":"register","id":id,"provider":"manual",
                "workspace":dir.path(),"wake":"none"}));
        }
        for session in ["one", "two"] {
            ask(
                json!({"op":"join","id":format!("agy-{session}"),"session":session,
                "provider":"agy","workspace":dir.path(),"wake":"none","runtime":"acp"}),
            );
        }
        db.peer("far", json!({}), None).unwrap();
        let assign = |to: &str, shared: Value| {
            let mut request = json!({"op":"delegate","agent":"alice","to":to,"text":"build"});
            if !shared.is_null() {
                request["op"] = json!("timeline-delegate");
                request["event_id"] = json!(uuid());
                request["timeline"] = shared;
            }
            ask(request)
        };
        let native = ask(
            json!({"op":"timeline-delegate","agent":"alice","to":"carol","text":"build",
            "objective":"goal","event_id":uuid()}),
        );
        let timeline = native["timeline_id"].clone();
        let outcomes = || {
            db.tx(|c| {
                rows(
                    c,
                    "SELECT json_array(task_id,author_id,assignee_id,payload->>'text',
                        payload->>'to',parent_event_id)
                     FROM timeline_events WHERE kind='outcome' ORDER BY origin_seq",
                    [],
                )
            })
            .unwrap()
        };
        let events = || {
            db.tx(|c| {
                Ok(
                    c.query_row("SELECT count(*) FROM timeline_events", [], |row| {
                        row.get::<_, i64>(0)
                    })?,
                )
            })
            .unwrap()
        };

        ask(
            json!({"op":"timeline-note","agent":"carol","timeline":timeline,"text":"report",
            "assignment":native["id"],"event_id":uuid()}),
        );
        ask(json!({"op":"reply","agent":"carol","id":native["id"],"text":"built"}));
        let stopped = assign("agy-one", timeline.clone());
        ask(json!({"op":"runtime-next","agent":"agy-one"}));
        ask(json!({"op":"leave","agent":"agy-one"}));
        let expired = assign("agy-two", timeline.clone());
        ask(json!({"op":"runtime-next","agent":"agy-two"}));
        db.tx(|c| {
            c.execute(
                "UPDATE agents SET profile=json_set(profile,'$.last_seen',unixepoch()-20)
                 WHERE id='agy-two'",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        db.jobs().unwrap();
        let gone = "Managed agent stopped before completing the task";
        assert_eq!(
            outcomes(),
            [
                json!([
                    native["id"],
                    "carol",
                    "carol",
                    "report",
                    null,
                    native["event_id"]
                ]),
                json!([
                    native["id"],
                    "carol",
                    "carol",
                    "built",
                    "alice",
                    native["event_id"]
                ]),
                json!([
                    stopped["id"],
                    "agy-one",
                    "agy-one",
                    gone,
                    "alice",
                    stopped["event_id"]
                ]),
                json!([
                    expired["id"],
                    "agy-two",
                    "agy-two",
                    gone,
                    "alice",
                    expired["event_id"]
                ]),
            ]
        );

        let before = events();
        let canceled = assign("carol", timeline.clone());
        ask(json!({"op":"cancel","agent":"alice","id":canceled["id"]}));
        assert_eq!(events(), before + 1);
        let private = assign("carol", Value::Null);
        ask(json!({"op":"reply","agent":"carol","id":private["id"],"text":"done"}));
        let remote = assign("far", Value::Null);
        db.update_remote(
            remote["id"].as_str().unwrap(),
            RemoteOutcome::Answer("answer".into()),
        )
        .unwrap();
        let silent = assign("far", Value::Null);
        db.update_remote(
            silent["id"].as_str().unwrap(),
            RemoteOutcome::Unconfirmed(" ".into()),
        )
        .unwrap();
        let inbound = db.receive("carol", "m1", None, "inbound").unwrap();
        db.incoming("carol", inbound["id"].as_str().unwrap(), true)
            .unwrap();
        assign("far", Value::Null);
        assert_eq!(events(), before + 1);
        let (count, stored) = (events(), outcomes());
        drop(db);
        let db = Store::open(dir.path()).unwrap();
        let reopened = db
            .tx(|c| {
                rows(
                    c,
                    "SELECT json_array((SELECT count(*) FROM timeline_events),
                        (SELECT count(*) FROM tasks WHERE state='failed'),
                        (SELECT count(*) FROM timeline_events WHERE kind='outcome'))",
                    [],
                )
            })
            .unwrap();
        assert_eq!(reopened, [json!([count, 4, stored.len()])]);
    }

    #[test]
    fn an_inbox_entry_names_its_shared_task() {
        let dir = tempfile::tempdir().unwrap();
        let db = pair(dir.path(), None);
        let shared = db
            .query(
                &json!({"op":"timeline-send","agent":"alice","to":"bob","text":"which port?",
                "objective":"goal","event_id":uuid()}),
            )
            .unwrap();
        db.query(&json!({"op":"send","agent":"alice","to":"bob","text":"hi"}))
            .unwrap();
        let inbox = db
            .query(&json!({"op":"inbox","agent":"bob","peek":true}))
            .unwrap();
        let inbox = inbox.as_array().unwrap();
        assert_eq!(inbox.len(), 2);
        assert_eq!(inbox[0]["id"], shared["id"]);
        assert_eq!(inbox[0]["timeline_id"], shared["timeline_id"]);
        assert_eq!(inbox[1]["text"], "hi");
        assert!(inbox[1].get("timeline_id").is_none());
        let plan = db
            .tx(|c| {
                let mut query = c.prepare(&format!("EXPLAIN QUERY PLAN {INBOX}"))?;
                let details = query
                    .query_map(params![rusqlite::types::Null, false], |row| {
                        row.get::<_, String>("detail")
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(details.join("\n"))
            })
            .unwrap();
        for lookup in [
            "SEARCH l USING PRIMARY KEY (message_id=?)",
            "SEARCH q USING INDEX sqlite_autoindex_questions_1 (id=?)",
        ] {
            assert!(plan.contains(lookup), "{plan}");
        }
    }

    fn stored_state(db: &Store) -> (u64, Value) {
        db.tx(|c| {
            let state = one(
                c,
                "SELECT json_object(
                    'agents',(SELECT json_group_array(json(profile)) FROM agents),
                    'active',(SELECT json_group_array(active) FROM agents),
                    'presence',(SELECT json_group_array(expires) FROM presence),
                    'tasks',(SELECT json_group_array(state) FROM tasks),
                    'messages',(SELECT json_group_array(seen||pending) FROM messages),
                    'questions',(SELECT json_group_array(state) FROM questions))",
                [],
            )?;
            Ok((c.total_changes(), state))
        })
        .unwrap()
    }

    #[test]
    fn passive_question_requests_change_nothing_and_keep_the_wake() {
        let dir = tempfile::tempdir().unwrap();
        let db = pair(dir.path(), None);
        let ask = |agent: &str, op: &str, mut r: Value| {
            r["op"] = json!(op);
            r["agent"] = json!(agent);
            r["event_id"] = json!(uuid());
            db.query(&r).unwrap()
        };
        let task = ask("alice", "delegate", json!({"to":"bob","text":"work"}));
        ask("bob", "inbox", json!({}));
        let asked = json!({"assignment":task["id"],"text":"which port?"});
        let question = ask("bob", "question-ask", asked);
        db.tx(|c| {
            c.execute("UPDATE presence SET expires=1 WHERE id='bob'", [])?;
            Ok(())
        })
        .unwrap();
        let before = stored_state(&db);
        for _ in 0..10 {
            for id in ["alice", "bob"] {
                let shown = ask(id, "question-show", json!({"id":question["id"]}));
                assert_eq!(shown["state"], "open");
                for filter in [json!({}), json!({"open":true,"assignment":task["id"]})] {
                    let list = ask(id, "question-list", filter);
                    assert_eq!(list["questions"], json!([shown]));
                }
            }
        }
        assert_eq!(stored_state(&db), before);
        assert_eq!(db.jobs().unwrap().len(), 1);
        let offline = ask("bob", "question-show", json!({"id":question["id"]}));
        assert_eq!(offline["text"], "which port?");
        assert_eq!(db.tx(|c| mailbox(c, "bob")).unwrap()["status"], "unknown");
        assert!(db.claim("alice").unwrap().is_some());
    }

    #[test]
    fn passive_timeline_requests_change_nothing_and_wake_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let db = pair(dir.path(), None);
        let ask = |agent: &str, op: &str, mut r: Value| {
            r["op"] = json!(op);
            r["agent"] = json!(agent);
            r["event_id"] = json!(uuid());
            db.query(&r).unwrap()
        };
        db.query(&json!({"op":"register","id":"carol","provider":"manual",
            "workspace":dir.path(),"wake":"tmux","target":"%2"}))
            .unwrap();
        let task = ask(
            "alice",
            "timeline-delegate",
            json!({"to":"bob","text":"work","objective":"goal"}),
        );
        let timeline = &task["timeline_id"];
        ask(
            "alice",
            "timeline-add",
            json!({"timeline":timeline,"to":"carol"}),
        );
        ask(
            "bob",
            "timeline-note",
            json!({"timeline":timeline,"text":"progress"}),
        );
        db.tx(|c| {
            c.execute("UPDATE presence SET expires=1 WHERE id='bob'", [])?;
            Ok(())
        })
        .unwrap();
        let snapshot = || stored_state(&db);
        let before = snapshot();
        for _ in 0..10 {
            for id in ["alice", "bob"] {
                let page = ask(id, "timeline-read", json!({"timeline":timeline}));
                assert_eq!(page["events"].as_array().unwrap().len(), 4);
                let list = ask(id, "timeline-list", json!({"limit":1}));
                assert_eq!(list["timelines"].as_array().unwrap().len(), 1);
                assert!(list["next"].is_null());
                let work = ask(id, "timeline-work", json!({"timeline":timeline,"limit":1}));
                assert_eq!(work["counts"]["unresolved"], 1);
            }
        }
        assert_eq!(snapshot(), before);
        assert!(db.jobs().unwrap().is_empty());
        for id in ["alice", "carol"] {
            assert!(db.claim(id).unwrap().is_none());
        }
        let offline = ask("bob", "timeline-read", json!({"timeline":timeline}));
        assert_eq!(offline["events"][1]["state"], "submitted");
        assert_eq!(db.tx(|c| mailbox(c, "bob")).unwrap()["status"], "unknown");
    }

    #[test]
    fn opening_an_existing_home_adds_the_timeline_without_touching_mail() {
        let dir = tempfile::tempdir().unwrap();
        let db = pair(dir.path(), None);
        dispatch(&db);
        db.query(&json!({"op":"send","agent":"alice","to":"bob","text":"hi"}))
            .unwrap();
        let mail = |db: &Store| {
            db.tx(|c| {
                let mut all = rows(c, "SELECT data FROM message_json ORDER BY seq", [])?;
                all.extend(rows(c, "SELECT data FROM task_json ORDER BY seq", [])?);
                Ok(all)
            })
            .unwrap()
        };
        let before = mail(&db);
        assert_eq!(before.len(), 3);
        db.tx(|c| {
            for table in rows(
                c,
                "SELECT json_quote(name) FROM sqlite_master WHERE type='table' AND name LIKE 'timeline%'",
                [],
            )? {
                c.execute(&format!("DROP TABLE {}", table.as_str().unwrap()), [])?;
            }
            Ok(())
        })
        .unwrap();
        drop(db);
        let origin = || {
            let db = Store::open(dir.path()).unwrap();
            assert_eq!(mail(&db), before);
            db.tx(|c| rows(c, "SELECT json_quote(id) FROM timeline_origin", []))
                .unwrap()
        };
        let first = origin();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].as_str().unwrap().len(), 32);
        assert_eq!(origin(), first);
    }

    #[test]
    fn reopening_a_home_replaces_the_session_view_of_an_earlier_release() {
        let dir = tempfile::tempdir().unwrap();
        let db = pair(dir.path(), None);
        db.tx(|c| {
            Ok(c.execute_batch(
                "DROP VIEW session_json;
                 CREATE VIEW session_json AS
                 SELECT a.id, a.remote, iif(a.remote,a.data,json_set(a.data,'$.mesh_tasks',(
                     SELECT json_group_array(json_object('id',t.id,'summary',substr(m.body,1,160)))
                     FROM tasks t JOIN messages m ON m.id=t.id
                     WHERE t.dst=a.id AND t.state='working' AND t.route!='out'
                 ))) AS data FROM agent_json a;",
            )?)
        })
        .unwrap();
        drop(db);
        let db = Store::open(dir.path()).unwrap();
        let bob = db.query(&json!({"op":"whoami","agent":"bob"})).unwrap();
        assert_eq!(bob["mesh_tasks"], json!([]));
    }

    #[test]
    fn reopening_a_home_admits_the_supervisor_to_every_stored_task() {
        let dir = tempfile::tempdir().unwrap();
        let db = pair(dir.path(), None);
        for goal in ["one", "two"] {
            db.query(
                &json!({"op":"timeline-delegate","agent":"alice","to":"bob","text":"work",
                "objective":goal,"event_id":uuid()}),
            )
            .unwrap();
        }
        let stored = |db: &Store| {
            db.tx(|c| {
                let mut all = rows(c, "SELECT data FROM message_json ORDER BY seq", [])?;
                all.extend(rows(c, "SELECT data FROM task_json ORDER BY seq", [])?);
                all.extend(rows(
                    c,
                    "SELECT json_array(timeline_id,origin_seq,event_id,author_id,kind,payload)
                     FROM timeline_events ORDER BY timeline_id,origin_seq",
                    [],
                )?);
                Ok(all)
            })
            .unwrap()
        };
        let members = |db: &Store, filter: &str| {
            db.tx(|c| {
                Ok(c.query_row(
                    &format!("SELECT count(*) FROM timeline_members WHERE {filter}"),
                    [],
                    |row| row.get::<_, i64>(0),
                )?)
            })
            .unwrap()
        };
        let supervisor =
            "member_id='@supervisor' AND added_revision=1 AND removed_revision IS NULL";
        let forget = |db: Store, which: &str| {
            db.tx(|c| {
                Ok(c.execute_batch(&format!(
                    "DELETE FROM timeline_members WHERE member_id='@supervisor' {which}"
                ))?)
            })
            .unwrap();
        };
        let before = stored(&db);
        assert_eq!(before.len(), 8);
        forget(db, "");
        let db = Store::open(dir.path()).unwrap();
        assert_eq!(members(&db, supervisor), 2);
        assert_eq!(members(&db, "true"), 6);
        forget(db, "AND timeline_id=(SELECT min(id) FROM timelines)");
        for _ in 0..2 {
            let db = Store::open(dir.path()).unwrap();
            assert_eq!(members(&db, supervisor), 2);
            assert_eq!(members(&db, "true"), 6);
            assert_eq!(stored(&db), before);
        }
    }

    #[test]
    fn wake_rechecks_actionable_mail_before_coalescing() {
        let dir = tempfile::tempdir().unwrap();
        let db = pair(dir.path(), None);
        let send = |kind| {
            db.query(&json!({"op":kind,"agent":"bob","to":"alice","text":"work"}))
                .unwrap()
        };
        send("broadcast");
        let task = send("delegate");
        assert_eq!(db.jobs().unwrap().len(), 1);
        db.query(&json!({"op":"cancel","agent":"bob","id":task["id"]}))
            .unwrap();
        assert!(db.claim("alice").unwrap().is_none());
        for kind in ["send", "discuss", "delegate"] {
            send(kind);
            assert_eq!(db.jobs().unwrap().len(), 1);
            assert!(db.claim("alice").unwrap().is_some());
            assert!(db.claim("alice").unwrap().is_none());
        }
        let inbox = db.query(&json!({"op":"inbox","agent":"alice"})).unwrap();
        assert_eq!(inbox.as_array().unwrap().len(), 4);
        assert!(inbox.as_array().unwrap().iter().all(|m| m["read"] == false));
    }

    #[test]
    fn a_question_wakes_its_respondent_like_a_send() {
        let dir = tempfile::tempdir().unwrap();
        let db = pair(dir.path(), None);
        let assign = |from: &str, to: &str| {
            let task = db
                .query(&json!({"op":"delegate","agent":from,"to":to,"text":"work"}))
                .unwrap();
            db.query(&json!({"op":"inbox","agent":to})).unwrap();
            task
        };
        let ask = |agent: &str, task: &Value| {
            db.query(
                &json!({"op":"question-ask","agent":agent,"assignment":task["id"],
                "text":"which port?","event_id":uuid()}),
            )
            .unwrap()
        };
        let open = || {
            db.tx(|c| {
                Ok(c.query_row(
                    "SELECT count(*) FROM questions WHERE state='open'",
                    [],
                    |row| row.get::<_, i64>(0),
                )?)
            })
            .unwrap()
        };
        let task = assign("alice", "bob");
        assert!(db.jobs().unwrap().is_empty());
        ask("bob", &task);
        ask("bob", &task);
        let jobs = db.jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["id"], "alice");
        assert!(db.claim("alice").unwrap().is_some());
        assert!(db.claim("alice").unwrap().is_none());
        assert!(db.jobs().unwrap().is_empty());
        let peek = json!({"op":"inbox","agent":"alice","peek":true});
        let unread = db.query(&peek).unwrap();
        assert_eq!(unread.as_array().unwrap().len(), 2);
        assert!(
            unread
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["read"] == false)
        );

        // A question that was read without an answer stays open and wakes nobody again.
        ask("bob", &task);
        assert_eq!(db.jobs().unwrap().len(), 1);
        db.query(&json!({"op":"inbox","agent":"alice"})).unwrap();
        assert!(db.jobs().unwrap().is_empty());
        assert!(db.claim("alice").unwrap().is_none());
        assert_eq!(open(), 3);

        let back = assign("bob", "alice");
        ask("alice", &back);
        assert!(db.jobs().unwrap().is_empty());
        assert!(db.claim("bob").unwrap().is_none());
        let notice = db.query(&json!({"op":"notice","agent":"bob"})).unwrap();
        assert_eq!(notice["count"], 1);
        assert_eq!(open(), 4);
    }

    #[test]
    fn follow_up_requires_an_online_runtime_or_resumable_partner() {
        for (runtime, leave) in [(Some("acp"), false), (None, true), (Some("acp"), true)] {
            let dir = tempfile::tempdir().unwrap();
            let db = pair(dir.path(), runtime);
            let root = db
                .query(&json!({"op":"discuss","agent":"bob","to":"alice","text":"ask"}))
                .unwrap();
            if leave {
                db.query(&json!({"op":"leave","agent":"bob"})).unwrap();
            }
            let thread = || {
                db.query(&json!({"op":"thread","agent":"alice","id":root["id"]}))
                    .unwrap()
            };
            let before = thread();
            let answer =
                db.query(&json!({"op":"follow-up","agent":"alice","id":root["id"],"text":"more"}));
            if leave && runtime.is_some() {
                assert!(
                    answer
                        .unwrap_err()
                        .to_string()
                        .contains("managed runtime is not running")
                );
                assert_eq!(thread(), before);
                assert!(db.claim("alice").unwrap().is_some());
                assert_eq!(
                    db.query(&json!({"op":"inbox","agent":"alice"})).unwrap(),
                    json!([root])
                );
            } else {
                let sent = answer.unwrap();
                assert_eq!(sent["to"], "bob");
                assert_eq!(sent["reply_to"], root["id"]);
                assert_eq!(sent["delivery"] == "queued", leave);
                assert_eq!(thread().as_array().unwrap().len(), 2);
            }
        }
    }

    #[test]
    fn reopening_fails_invalid_peer_ids_once_without_replaying_work() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        db.query(&json!({"op":"register","id":"alice","provider":"manual","workspace":dir.path(),"wake":"none"})).unwrap();
        db.peer("bob", json!({}), None).unwrap();
        let invalid = ["", " \t\u{2003}", &"a".repeat(257)];
        for rid in invalid.into_iter().chain([" padded "]) {
            let id = dispatch(&db);
            db.tx(|c| {
                c.execute(
                    "UPDATE tasks SET remote_id=?, state='working' WHERE id=?",
                    params![rid, id],
                )?;
                Ok(())
            })
            .unwrap();
        }
        drop(db);
        for _ in 0..2 {
            let db = Store::open(dir.path()).unwrap();
            let jobs = db.jobs().unwrap();
            assert_eq!(jobs.len(), 1);
            assert_eq!(jobs[0]["remote_id"], " padded ");
            let inbox = db
                .query(&json!({"op":"inbox","agent":"alice","peek":true}))
                .unwrap();
            assert_eq!(inbox.as_array().unwrap().len(), invalid.len());
            let tasks = db.query(&json!({"op":"tasks","agent":"alice"})).unwrap();
            assert_eq!(
                tasks
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|t| t["state"] == "failed")
                    .count(),
                invalid.len()
            );
        }
    }
}
