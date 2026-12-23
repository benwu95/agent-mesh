use crate::store::{check_text, field, mailbox, one, rows, uuid};
use anyhow::{Context, Result, anyhow, bail, ensure};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use uuid::Uuid;

const CONFLICT: &str = "event ID already used for a different request";
const UNKNOWN: &str = "unknown timeline";
const EVENTS_PAGE: &str =
    "SELECT json_patch(json_object('event_id',e.event_id,'origin_id',e.origin_id,
            'origin_seq',CAST(e.origin_seq AS TEXT),
            'membership_revision',CAST(e.membership_revision AS TEXT),
            'author',e.author_id,'kind',e.kind,'reply_to',e.parent_event_id,'task_id',e.task_id,
            'assignee',e.assignee_id,'state',t.state,'created',e.created),e.payload)
         FROM timeline_events e LEFT JOIN tasks t ON t.id=e.task_id
         WHERE e.timeline_id=?1 AND e.origin_id=(SELECT id FROM timeline_origin)
         AND e.origin_seq>max(?2,ifnull((SELECT f.origin_seq-1 FROM timeline_events f
             WHERE f.timeline_id=?1 AND f.origin_id=(SELECT id FROM timeline_origin)
             AND f.membership_revision>=(SELECT min(added_revision) FROM timeline_members
                 WHERE timeline_id=?1 AND member_id=?4)
             ORDER BY f.membership_revision,f.origin_seq LIMIT 1),0))
         AND e.origin_seq<=?3
         AND EXISTS(SELECT 1 FROM timeline_members m WHERE m.timeline_id=?1 AND m.member_id=?4
             AND m.added_revision<=e.membership_revision
             AND (m.removed_revision IS NULL OR m.removed_revision>e.membership_revision))
         ORDER BY e.origin_seq LIMIT ?5";
const OPEN_ASSIGNMENT: &str =
    "SELECT EXISTS(SELECT 1 FROM tasks t CROSS JOIN timeline_events e ON e.task_id=t.id
         WHERE t.route='local' AND t.state IN ('submitted','working')
         AND e.kind='assignment' AND e.timeline_id=? AND e.assignee_id=?)";
const PARTICIPATING: &str =
    "SELECT json_object('id',t.id,'objective',t.objective,'opener',t.opener,'created',t.created)
         FROM timelines t JOIN timeline_members m ON m.timeline_id=t.id
         WHERE m.member_id=? AND m.removed_revision IS NULL ORDER BY t.rowid DESC LIMIT 100";

struct Request {
    event_id: String,
    fingerprint: String,
}

impl Request {
    // Fields added by the daemon, such as ttl, must not turn a retry into a conflict.
    fn parse(r: &Value) -> Result<Self> {
        let op = field(r, "op")?;
        let submitted = json!([
            op.strip_prefix("repo-").unwrap_or(op),
            r["to"],
            r["repo"],
            r["provider"],
            r["text"],
            r["objective"],
            r["evidence"],
            audience(r)?,
            r["timeline"],
            r["brief"],
            r["reply_to"],
            r["assignment"],
        ]);
        Ok(Self {
            event_id: event_id(field(r, "event_id")?)?,
            fingerprint: digest(&submitted),
        })
    }

    fn replay(&self, c: &Connection, me: &str) -> Result<Option<Value>> {
        let Some((timeline, task, fingerprint)) = c
            .query_row(
                "SELECT timeline_id,task_id,fingerprint FROM timeline_events
                 WHERE author_id=? AND event_id=?",
                [me, &self.event_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .optional()?
        else {
            return Ok(None);
        };
        ensure!(fingerprint.as_ref() == Some(&self.fingerprint), CONFLICT);
        Ok(Some(
            json!({"timeline_id":timeline,"event_id":self.event_id,"task_id":task,"duplicate":true}),
        ))
    }

    fn event<'a>(&'a self, kind: &'a str) -> Event<'a> {
        Event {
            fingerprint: Some(&self.fingerprint),
            ..Event::new(kind, &self.event_id)
        }
    }
}

enum Target {
    Open {
        objective: String,
        evidence: Option<String>,
        audience: BTreeSet<String>,
    },
    Attach(String),
}

pub struct Assignment {
    request: Request,
    brief: Option<String>,
    target: Target,
}

impl Assignment {
    pub fn parse(r: &Value) -> Result<Self> {
        let target = match (short(r, "objective")?, r["timeline"].as_str()) {
            (Some(objective), None) => Target::Open {
                objective,
                evidence: short(r, "evidence")?,
                audience: audience(r)?,
            },
            (None, Some(timeline)) => Target::Attach(timeline.into()),
            _ => bail!("name an objective or an existing timeline"),
        };
        Ok(Self {
            request: Request::parse(r)?,
            brief: short(r, "brief")?,
            target,
        })
    }

    pub fn audience(&self) -> impl Iterator<Item = &String> {
        match &self.target {
            Target::Open { audience, .. } => Some(audience),
            Target::Attach(_) => None,
        }
        .into_iter()
        .flatten()
    }

    pub fn replay(&self, c: &Connection, me: &str) -> Result<Option<Value>> {
        if let Target::Attach(timeline) = &self.target {
            member(c, timeline, me)?.context(UNKNOWN)?;
        }
        self.request.replay(c, me)
    }

    pub fn assign(&self, c: &Connection, me: &str, to: &str, task: &str) -> Result<Value> {
        let timeline = match &self.target {
            Target::Open {
                objective,
                evidence,
                audience,
            } => {
                let id = uuid();
                c.execute(
                    "INSERT INTO timelines(id,opener,objective,evidence) VALUES(?,?,?,?)",
                    params![id, me, objective, evidence],
                )?;
                let mut members: BTreeSet<&str> = audience.iter().map(String::as_str).collect();
                members.extend([me, to]);
                for member in members {
                    join(c, &id, member, 1)?;
                }
                let opened = Event {
                    payload: json!({"text":objective,"evidence":evidence}),
                    ..Event::new("opened", &uuid())
                };
                opened.append(c, &id, me)?;
                id
            }
            Target::Attach(id) => {
                member(c, id, to)?.context("recipient is outside the task audience")?;
                id.clone()
            }
        };
        Event {
            payload: json!({"text":self.brief}),
            task: Some(task),
            assignee: Some(to),
            ..self.request.event("assignment")
        }
        .append(c, &timeline, me)
    }
}

#[derive(Default)]
struct Event<'a> {
    kind: &'a str,
    id: String,
    payload: Value,
    task: Option<&'a str>,
    assignee: Option<&'a str>,
    parent: Option<&'a str>,
    fingerprint: Option<&'a str>,
}

impl<'a> Event<'a> {
    fn new(kind: &'a str, id: &str) -> Self {
        Self {
            kind,
            id: id.into(),
            ..Self::default()
        }
    }

    fn append(self, c: &Connection, timeline: &str, author: &str) -> Result<Value> {
        let (origin, seq): (String, i64) = c.query_row(
            "INSERT INTO timeline_origin_sequences(timeline_id,origin_id,last_seq)
             SELECT ?,id,1 FROM timeline_origin WHERE true
             ON CONFLICT DO UPDATE SET last_seq=last_seq+1 RETURNING origin_id,last_seq",
            [timeline],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        c.execute(
            "INSERT INTO timeline_events(timeline_id,origin_id,origin_seq,event_id,author_id,
             membership_revision,kind,payload,task_id,assignee_id,parent_event_id,fingerprint)
             VALUES(?1,?2,?3,?4,?5,(SELECT membership_revision FROM timelines WHERE id=?1),
             ?6,?7,?8,?9,?10,?11)",
            params![
                timeline,
                origin,
                seq,
                self.id,
                author,
                self.kind,
                self.payload.to_string(),
                self.task,
                self.assignee,
                self.parent,
                self.fingerprint
            ],
        )
        .map_err(|e| match e.sqlite_error_code() {
            Some(ErrorCode::ConstraintViolation) => anyhow!(CONFLICT),
            _ => e.into(),
        })?;
        Ok(json!({"timeline_id":timeline,"event_id":self.id}))
    }
}

pub fn note(c: &Connection, me: &str, r: &Value) -> Result<Value> {
    let timeline = field(r, "timeline")?;
    member(c, timeline, me)?.context(UNKNOWN)?;
    let request = Request::parse(r)?;
    if let Some(original) = request.replay(c, me)? {
        return Ok(original);
    }
    let text = field(r, "text")?;
    check_text(text)?;
    let assignment: Option<String> = match r["assignment"].as_str() {
        Some(task) => Some(
            c.query_row(
                "SELECT event_id FROM timeline_events
                 WHERE timeline_id=? AND task_id=? AND assignee_id=? AND kind='assignment'",
                [timeline, task, me],
                |row| row.get(0),
            )
            .optional()?
            .context("no such assignment for this session on the timeline")?,
        ),
        None => None,
    };
    let reply_to = r["reply_to"].as_str().map(event_id).transpose()?;
    if let Some(parent) = &reply_to {
        let known: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM timeline_events WHERE timeline_id=? AND event_id=?)",
            [timeline, parent],
            |row| row.get(0),
        )?;
        ensure!(known, "unknown reply target");
    }
    Event {
        payload: json!({"text":text}),
        task: r["assignment"].as_str(),
        assignee: assignment.as_ref().map(|_| me),
        parent: reply_to.as_deref().or(assignment.as_deref()),
        ..request.event(if assignment.is_some() {
            "outcome"
        } else {
            "note"
        })
    }
    .append(c, timeline, me)
}

pub enum Change {
    Add,
    Remove,
}

pub fn change_audience(
    c: &Connection,
    me: &str,
    r: &Value,
    change: Change,
    resolve: impl FnOnce() -> Result<String>,
) -> Result<Value> {
    let timeline = field(r, "timeline")?;
    member(c, timeline, me)?.context(UNKNOWN)?;
    let opener: String =
        c.query_row("SELECT opener FROM timelines WHERE id=?", [timeline], |r| {
            r.get(0)
        })?;
    ensure!(
        opener == me,
        "only the session that opened the task can change its audience"
    );
    let request = Request::parse(r)?;
    if let Some(original) = request.replay(c, me)? {
        return Ok(original);
    }
    let who = resolve()?;
    let current = member(c, timeline, &who)?;
    let kind = match change {
        Change::Add => {
            ensure!(current.is_none(), "already a participant");
            "participant-added"
        }
        Change::Remove => {
            ensure!(current.is_some(), "not a participant");
            ensure!(who != me, "the session that opened the task must stay");
            let open: bool = c.query_row(OPEN_ASSIGNMENT, [timeline, &who], |row| row.get(0))?;
            ensure!(!open, "finish or cancel the participant's assignment first");
            "participant-removed"
        }
    };
    let revision: i64 = c.query_row(
        "UPDATE timelines SET membership_revision=membership_revision+1 WHERE id=?
         RETURNING membership_revision",
        [timeline],
        |row| row.get(0),
    )?;
    if current.is_none() {
        join(c, timeline, &who, revision)?;
    } else {
        c.execute(
            "UPDATE timeline_members SET removed_revision=?
             WHERE timeline_id=? AND member_id=? AND removed_revision IS NULL",
            params![revision, timeline, who],
        )?;
    }
    Event {
        payload: json!({"participant":who}),
        ..request.event(kind)
    }
    .append(c, timeline, me)
}

// These requests must reach neither caller renewal nor mailbox consumption.
pub fn passive(c: &Connection, op: &str, r: &Value) -> Result<Option<Value>> {
    if !matches!(op, "timeline-read" | "timeline-list") {
        return Ok(None);
    }
    let me = field(r, "agent").context("set AGENT_ID or --as to a registered local session")?;
    ensure!(
        mailbox(c, me)?["provider"] != "remote",
        "remote identities cannot act locally"
    );
    if op == "timeline-read" {
        return read(c, me, r).map(Some);
    }
    Ok(Some(json!(rows(c, PARTICIPATING, [me],)?)))
}

fn read(c: &Connection, me: &str, r: &Value) -> Result<Value> {
    let timeline = field(r, "timeline")?;
    let added = member(c, timeline, me)?.context(UNKNOWN)?;
    let limit = r["limit"].as_i64().unwrap_or(50);
    ensure!((1..=100).contains(&limit), "limit must be 1..100");
    let sign = |after: i64, through: i64| {
        digest(&json!([timeline, me, limit, added, after, through]))[..16].to_owned()
    };
    let (after, through) = match r["page"].as_str() {
        None => (
            0,
            c.query_row(
                "SELECT max(last_seq) FROM timeline_origin_sequences WHERE timeline_id=?",
                [timeline],
                |row| row.get(0),
            )?,
        ),
        Some(page) => page
            .strip_prefix("v1.")
            .and_then(|page| {
                let mut parts = page.splitn(3, '.');
                let after = parts.next()?.parse().ok()?;
                let through = parts.next()?.parse().ok()?;
                (parts.next()? == sign(after, through)).then_some((after, through))
            })
            .context("page token does not match this task, reader or limit")?,
    };
    let mut events = rows(
        c,
        EVENTS_PAGE,
        params![timeline, after, through, me, limit + 1],
    )?;
    let more = events.len() as i64 > limit;
    events.truncate(limit as usize);
    let next = match events.last() {
        Some(last) if more => {
            let after = field(last, "origin_seq")?.parse()?;
            Some(format!("v1.{after}.{through}.{}", sign(after, through)))
        }
        _ => None,
    };
    let head = one(
        c,
        "SELECT json_object('id',id,'objective',objective,'evidence',evidence,'opener',opener,
            'membership_revision',CAST(membership_revision AS TEXT),'created',created,
            'participants',(SELECT json_group_array(member_id) FROM timeline_members
                WHERE timeline_id=timelines.id AND removed_revision IS NULL))
         FROM timelines WHERE id=?",
        [timeline],
    )?;
    Ok(json!({"timeline":head,"events":events,"next":next}))
}

fn member(c: &Connection, timeline: &str, id: &str) -> Result<Option<i64>> {
    Ok(c.query_row(
        "SELECT added_revision FROM timeline_members
         WHERE timeline_id=? AND member_id=? AND removed_revision IS NULL",
        [timeline, id],
        |row| row.get(0),
    )
    .optional()?)
}

fn join(c: &Connection, timeline: &str, id: &str, revision: i64) -> Result<()> {
    c.execute(
        "INSERT INTO timeline_members(timeline_id,member_id,added_revision) VALUES(?,?,?)",
        params![timeline, id, revision],
    )?;
    Ok(())
}

fn event_id(raw: &str) -> Result<String> {
    Ok(Uuid::parse_str(raw)
        .context("event ID must be a UUID")?
        .to_string())
}

fn short(r: &Value, key: &str) -> Result<Option<String>> {
    if r[key].is_null() {
        return Ok(None);
    }
    let text = field(r, key)?;
    ensure!(text.len() <= 4096, "{key} must contain 1..4096 bytes");
    Ok(Some(text.into()))
}

fn audience(r: &Value) -> Result<BTreeSet<String>> {
    let ids: BTreeSet<String> = match &r["audience"] {
        Value::Null => BTreeSet::new(),
        ids => serde_json::from_value(ids.clone()).context("invalid audience")?,
    };
    ensure!(ids.len() <= 64, "audience must name at most 64 sessions");
    Ok(ids)
}

fn digest(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use tempfile::TempDir;

    struct Mesh {
        dir: TempDir,
        db: Store,
        sql: Connection,
    }

    impl Mesh {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let db = Store::open(dir.path()).unwrap();
            let sql = Connection::open(dir.path().join("mesh.sqlite3")).unwrap();
            let mesh = Self { dir, db, sql };
            for id in ["alice", "bob", "carol", "dave"] {
                mesh.register(id);
            }
            mesh
        }

        fn register(&self, id: &str) {
            self.db
                .query(&json!({"op":"register","id":id,"provider":"manual",
                    "workspace":self.dir.path(),"wake":"none"}))
                .unwrap();
        }

        fn ask(&self, agent: &str, op: &str, mut request: Value) -> Result<Value> {
            request["op"] = json!(op);
            request["agent"] = json!(agent);
            if request["event_id"].is_null() {
                request["event_id"] = json!(uuid());
            }
            self.db.query(&request)
        }

        fn ok(&self, agent: &str, op: &str, request: Value) -> Value {
            self.ask(agent, op, request).unwrap()
        }

        // Every rejected write must leave each table exactly as it was.
        fn fails(&self, agent: &str, op: &str, request: Value) -> String {
            let before = self.state();
            let error = self.ask(agent, op, request).unwrap_err().to_string();
            assert_eq!(self.state(), before, "{agent} {op}");
            error
        }

        fn open(&self) -> Value {
            self.ok(
                "alice",
                "timeline-delegate",
                json!({"to":"bob","text":"private detail","objective":"ship it",
                    "evidence":"issue 10","brief":"write tests"}),
            )
        }

        fn state(&self) -> Vec<i64> {
            [
                "count(*) FROM timelines",
                "coalesce(sum(membership_revision),0) FROM timelines",
                "count(*) FROM timeline_members",
                "count(removed_revision) FROM timeline_members",
                "coalesce(sum(last_seq),0) FROM timeline_origin_sequences",
                "count(*) FROM timeline_events",
                "count(*) FROM tasks",
                "count(*) FROM messages",
            ]
            .map(|count| {
                self.sql
                    .query_row(&format!("SELECT {count}"), [], |row| row.get(0))
                    .unwrap()
            })
            .to_vec()
        }

        fn read(&self, agent: &str, timeline: &Value) -> Value {
            self.ok(agent, "timeline-read", json!({"timeline":timeline}))
        }

        fn kinds(&self, agent: &str, timeline: &Value) -> Vec<String> {
            self.read(agent, timeline)["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["kind"].as_str().unwrap().to_owned())
                .collect()
        }
    }

    #[test]
    fn requests_are_bounded_and_fingerprint_only_submitted_fields() {
        let base = json!({"op":"timeline-delegate","event_id":uuid(),"to":"bob","text":"t",
            "objective":"o","audience":["x","y"]});
        let with = |key: &str, value: Value| {
            let mut r = base.clone();
            r[key] = value;
            Assignment::parse(&r)
        };
        let print = |a: Result<Assignment>| a.unwrap().request.fingerprint;
        let original = print(Assignment::parse(&base));
        for (key, value) in [
            ("op", json!("repo-timeline-delegate")),
            ("audience", json!(["y", "x", "y"])),
            ("ttl", json!(60)),
            ("remote_scope", json!("all")),
            ("local_scope", json!("all")),
        ] {
            assert_eq!(print(with(key, value)), original, "{key}");
        }
        for key in [
            "to",
            "repo",
            "provider",
            "text",
            "objective",
            "evidence",
            "brief",
            "reply_to",
            "assignment",
        ] {
            assert_ne!(print(with(key, json!("other"))), original, "{key}");
        }
        assert_ne!(print(with("audience", json!(["x"]))), original);
        let attached = |timeline: &str| {
            print(Assignment::parse(
                &json!({"op":"timeline-delegate","event_id":uuid(),"timeline":timeline}),
            ))
        };
        assert_ne!(attached("one"), attached("two"));
        for key in ["objective", "evidence", "brief"] {
            assert!(with(key, json!("a".repeat(4096))).is_ok(), "{key}");
            for bad in [" ".to_owned(), "a".repeat(4097)] {
                assert!(with(key, json!(bad)).is_err(), "{key}");
            }
        }
        let ids = |n: usize| json!((0..n).map(|i| i.to_string()).collect::<Vec<_>>());
        assert!(with("audience", ids(64)).is_ok());
        assert!(with("audience", ids(65)).is_err());
        assert!(with("audience", json!("x")).is_err());
        assert!(with("event_id", json!("not a uuid")).is_err());
        assert!(with("event_id", Value::Null).is_err());
        assert!(with("timeline", json!("t")).is_err());
        assert!(with("objective", Value::Null).is_err());
    }

    #[test]
    fn a_delegation_opens_a_task_and_later_ones_attach() {
        let mesh = Mesh::new();
        let event = uuid();
        let first = mesh.ok(
            "alice",
            "timeline-delegate",
            json!({"to":"bob","text":"private detail","objective":"ship it","evidence":"issue 10",
                "brief":"write tests","audience":["carol","alice"],"event_id":event}),
        );
        assert_eq!(first["event_id"], event);
        assert_eq!(first["state"], "submitted");
        assert!(first["duplicate"].is_null());
        let timeline = &first["timeline_id"];
        let page = mesh.read("carol", timeline);
        assert_eq!(page["timeline"]["objective"], "ship it");
        assert_eq!(page["timeline"]["evidence"], "issue 10");
        assert_eq!(page["timeline"]["opener"], "alice");
        assert_eq!(
            page["timeline"]["participants"],
            json!(["alice", "bob", "carol"])
        );
        let events = page["events"].as_array().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["kind"], "opened");
        assert_eq!(events[0]["text"], "ship it");
        assert_eq!(events[0]["origin_seq"], "1");
        assert_eq!(events[0]["membership_revision"], "1");
        assert_eq!(events[1]["kind"], "assignment");
        assert_eq!(events[1]["event_id"], event);
        assert_eq!(events[1]["author"], "alice");
        assert_eq!(events[1]["assignee"], "bob");
        assert_eq!(events[1]["text"], "write tests");
        assert_eq!(events[1]["task_id"], first["id"]);
        assert_eq!(events[1]["state"], "submitted");
        assert_eq!(events[1]["origin_seq"], "2");
        assert!(!page.to_string().contains("private detail"));

        let second = mesh.ok(
            "bob",
            "timeline-delegate",
            json!({"to":"carol","text":"review","timeline":timeline}),
        );
        assert_eq!(second["timeline_id"], *timeline);
        let inbox = |id: &str| {
            mesh.ok(id, "inbox", json!({"peek":true}))
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!((inbox("alice"), inbox("bob"), inbox("carol")), (0, 1, 1));
        for (from, to) in [("alice", "dave"), ("dave", "bob")] {
            mesh.fails(
                from,
                "timeline-delegate",
                json!({"to":to,"text":"no","timeline":timeline}),
            );
        }
        mesh.fails(
            "alice",
            "timeline-delegate",
            json!({"to":"bob","text":"no","timeline":uuid()}),
        );
    }

    #[test]
    fn shared_tasks_reject_unreachable_or_remote_sessions() {
        let mesh = Mesh::new();
        mesh.db.peer("remote", json!({}), None).unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        mesh.db
            .query(
                &json!({"op":"join","id":"far","provider":"codex","session":"far",
                "workspace":elsewhere.path(),"wake":"none"}),
            )
            .unwrap();
        for (id, reason) in [
            ("remote", "a shared task requires a local session"),
            ("far", "outside workspace"),
            ("missing", "unknown agent missing"),
        ] {
            for request in [
                json!({"to":id,"text":"t","objective":"o","remote_scope":true}),
                json!({"to":"bob","audience":[id],"text":"t","objective":"o","remote_scope":true}),
            ] {
                assert_eq!(mesh.fails("alice", "timeline-delegate", request), reason);
            }
        }
        mesh.fails(
            "alice",
            "timeline-delegate",
            json!({"to":"alice","text":"t","objective":"o"}),
        );
    }

    #[test]
    fn repeated_requests_return_the_original_or_conflict() {
        let mesh = Mesh::new();
        let request = json!({"to":"bob","text":"t","objective":"o","brief":"b",
            "audience":["carol"],"event_id":uuid(),"ttl":1800});
        let first = mesh.ok("alice", "timeline-delegate", request.clone());
        let before = mesh.state();
        mesh.ok("bob", "inbox", json!({}));
        mesh.ok("bob", "reply", json!({"id":first["id"],"text":"done"}));
        mesh.ok("bob", "unregister", json!({}));
        let mut again = request.clone();
        again["ttl"] = json!(60);
        for _ in 0..2 {
            let repeat = mesh.ok("alice", "timeline-delegate", again.clone());
            assert_eq!(repeat["duplicate"], true);
            for key in ["id", "timeline_id", "event_id"] {
                assert_eq!(repeat[key], first[key], "{key}");
            }
            assert_eq!(repeat["state"], "completed");
        }
        assert_eq!(mesh.state()[..7], before[..7]);
        for (key, value) in [
            ("to", json!("carol")),
            ("text", json!("other")),
            ("brief", json!("other")),
            ("objective", json!("other")),
            ("audience", json!(["dave"])),
        ] {
            let mut changed = request.clone();
            changed[key] = value;
            assert_eq!(
                mesh.fails("alice", "timeline-delegate", changed),
                CONFLICT,
                "{key}"
            );
        }

        let timeline = &first["timeline_id"];
        let shared = json!({"timeline":timeline,"text":"mine","event_id":uuid()});
        let note = mesh.ok("carol", "timeline-note", shared.clone());
        assert!(note["duplicate"].is_null());
        assert_eq!(
            mesh.fails("alice", "timeline-note", shared.clone()),
            CONFLICT
        );
        let mut elsewhere = shared.clone();
        elsewhere["timeline"] = mesh.ok(
            "carol",
            "timeline-delegate",
            json!({"to":"alice","text":"t","objective":"other"}),
        )["timeline_id"]
            .clone();
        assert_eq!(mesh.fails("carol", "timeline-note", elsewhere), CONFLICT);
        let change = json!({"timeline":timeline,"to":"dave","event_id":uuid()});
        mesh.ok("alice", "timeline-add", change.clone());
        assert_eq!(mesh.fails("alice", "timeline-remove", change), CONFLICT);
        let opened = mesh.read("alice", timeline)["events"][0]["event_id"].clone();
        assert_eq!(
            mesh.fails(
                "alice",
                "timeline-note",
                json!({"timeline":timeline,"text":"o","event_id":opened})
            ),
            CONFLICT
        );
        let before = mesh.state();
        let repeat = mesh.ok("carol", "timeline-note", shared.clone());
        assert_eq!(repeat["event_id"], note["event_id"]);
        assert_eq!(repeat["duplicate"], true);
        assert_eq!(mesh.state(), before);

        mesh.ok(
            "alice",
            "timeline-remove",
            json!({"timeline":timeline,"to":"carol"}),
        );
        let mut changed = shared.clone();
        changed["text"] = json!("changed");
        for request in [shared, changed] {
            assert_eq!(mesh.fails("carol", "timeline-note", request), UNKNOWN);
        }
    }

    #[test]
    fn notes_link_replies_and_outcomes_within_one_task() {
        let mesh = Mesh::new();
        let task = mesh.open();
        let other = mesh.open();
        let timeline = &task["timeline_id"];
        let mail = mesh.state()[7];
        let note = mesh.ok(
            "bob",
            "timeline-note",
            json!({"timeline":timeline,"text":"n".repeat(65536)}),
        );
        mesh.ok(
            "alice",
            "timeline-note",
            json!({"timeline":timeline,"text":"yes",
                "reply_to":note["event_id"].as_str().unwrap().to_uppercase()}),
        );
        mesh.ok(
            "bob",
            "timeline-note",
            json!({"timeline":timeline,"text":"passed","assignment":task["id"]}),
        );
        assert_eq!(mesh.state()[7], mail);
        let page = mesh.read("alice", timeline);
        assert_eq!(page["events"][2]["author"], "bob");
        assert_eq!(page["events"][3]["kind"], "note");
        assert_eq!(page["events"][3]["reply_to"], note["event_id"]);
        assert_eq!(page["events"][4]["kind"], "outcome");
        assert_eq!(page["events"][4]["task_id"], task["id"]);
        assert_eq!(page["events"][4]["assignee"], "bob");
        assert_eq!(page["events"][4]["reply_to"], task["event_id"]);

        for (agent, extra) in [
            ("bob", json!({"text":" "})),
            ("bob", json!({"text":"n".repeat(65537)})),
            ("bob", json!({"text":"x","reply_to":other["event_id"]})),
            ("bob", json!({"text":"x","reply_to":"not a uuid"})),
            ("bob", json!({"text":"x","assignment":other["id"]})),
            ("alice", json!({"text":"x","assignment":task["id"]})),
            ("carol", json!({"text":"x"})),
        ] {
            let mut request = extra;
            request["timeline"] = timeline.clone();
            mesh.fails(agent, "timeline-note", request);
        }
    }

    #[test]
    fn only_the_opener_changes_the_audience_and_history_stays() {
        let mesh = Mesh::new();
        let task = mesh.open();
        let timeline = &task["timeline_id"];
        let who = |to: &str| json!({"timeline":timeline,"to":to});
        for (agent, op, to) in [
            ("bob", "timeline-add", "carol"),
            ("carol", "timeline-add", "carol"),
            ("bob", "timeline-remove", "bob"),
            ("alice", "timeline-add", "bob"),
            ("alice", "timeline-add", "missing"),
            ("alice", "timeline-remove", "carol"),
            ("alice", "timeline-remove", "alice"),
            ("alice", "timeline-remove", "bob"),
        ] {
            mesh.fails(agent, op, who(to));
        }
        mesh.db.peer("remote", json!({}), None).unwrap();
        mesh.fails("alice", "timeline-add", who("remote"));

        let mail = mesh.state()[7];
        let mut add = who("carol");
        add["event_id"] = json!(uuid());
        mesh.ok("alice", "timeline-add", add.clone());
        let before = mesh.state();
        assert_eq!(
            mesh.ok("alice", "timeline-add", add.clone())["duplicate"],
            true
        );
        assert_eq!(mesh.state(), before);
        assert_eq!(before[7], mail);
        assert_eq!(mesh.kinds("carol", timeline), ["participant-added"]);
        let attach = json!({"timeline":timeline,"to":"carol","text":"t","event_id":uuid()});
        let work = mesh.ok("alice", "timeline-delegate", attach.clone());
        mesh.ok(
            "carol",
            "timeline-note",
            json!({"timeline":timeline,"text":"mine"}),
        );
        mesh.fails("alice", "timeline-remove", who("carol"));
        mesh.ok("carol", "inbox", json!({}));
        assert_eq!(
            mesh.fails("alice", "timeline-remove", who("carol")),
            "finish or cancel the participant's assignment first"
        );
        mesh.ok("carol", "reply", json!({"id":work["id"],"text":"done"}));
        let mut remove = who("carol");
        remove["event_id"] = json!(uuid());
        mesh.ok("alice", "timeline-remove", remove.clone());
        let before = mesh.state();
        for (op, request) in [
            ("timeline-remove", remove),
            ("timeline-add", add),
            ("timeline-delegate", attach),
        ] {
            assert_eq!(mesh.ok("alice", op, request)["duplicate"], true, "{op}");
        }
        assert_eq!(mesh.state(), before);
        assert_eq!(
            mesh.fails(
                "carol",
                "timeline-note",
                json!({"timeline":timeline,"text":"x"})
            ),
            UNKNOWN
        );
        let page = mesh.read("alice", timeline);
        assert_eq!(page["timeline"]["participants"], json!(["alice", "bob"]));
        assert_eq!(page["timeline"]["membership_revision"], "3");
        assert_eq!(page["events"][4]["author"], "carol");
        assert_eq!(page["events"][5]["participant"], "carol");
        assert_eq!(page["events"][5]["membership_revision"], "3");
    }

    #[test]
    fn readers_see_only_the_events_of_their_membership() {
        let mesh = Mesh::new();
        let task = mesh.open();
        let other = mesh.open();
        let timeline = &task["timeline_id"];
        let note = |text: &str| {
            mesh.ok(
                "alice",
                "timeline-note",
                json!({"timeline":timeline,"text":text}),
            )
        };
        let change = |op: &str| mesh.ok("alice", op, json!({"timeline":timeline,"to":"carol"}));
        let listed = |id: &str| {
            mesh.ok(id, "timeline-list", json!({}))
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["id"].clone())
                .collect::<Vec<_>>()
        };
        note("before");
        assert!(listed("carol").is_empty());
        change("timeline-add");
        assert_eq!(listed("carol"), std::slice::from_ref(timeline));
        assert_eq!(
            listed("bob"),
            [other["timeline_id"].clone(), timeline.clone()]
        );
        note("during");
        change("timeline-remove");
        assert!(listed("carol").is_empty());
        note("between");
        change("timeline-add");
        note("after");
        let page = mesh.read("carol", timeline);
        let seen: Vec<_> = page["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["kind"].as_str().unwrap(),
                    e["text"].as_str().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("participant-added", ""),
                ("note", "during"),
                ("participant-added", ""),
                ("note", "after")
            ]
        );
        let denied = [timeline.clone(), json!(uuid())]
            .map(|id| mesh.fails("dave", "timeline-read", json!({"timeline":id})));
        assert_eq!(denied, [UNKNOWN, UNKNOWN]);
        mesh.db.peer("remote", json!({}), None).unwrap();
        for op in ["timeline-read", "timeline-list"] {
            assert_eq!(
                mesh.fails("remote", op, json!({"timeline":timeline})),
                "remote identities cannot act locally"
            );
        }
        mesh.ok("carol", "unregister", json!({}));
        mesh.fails("carol", "timeline-read", json!({"timeline":timeline}));
        mesh.fails("carol", "timeline-list", json!({}));
    }

    #[test]
    fn growing_history_keeps_reads_bounded() {
        let mesh = Mesh::new();
        let plan = |sql: &str| {
            let mut query = mesh
                .sql
                .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                .unwrap();
            let ids = vec![rusqlite::types::Null; query.parameter_count()];
            query
                .query_map(rusqlite::params_from_iter(ids), |row| {
                    row.get::<_, String>("detail")
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
                .join("\n")
        };
        let page = plan(EVENTS_PAGE);
        assert!(page.contains("origin_seq>? AND origin_seq<?"), "{page}");
        assert!(!page.contains("TEMP B-TREE"), "{page}");
        assert!(page.contains("timeline_revision"), "{page}");
        let open = plan(OPEN_ASSIGNMENT);
        assert!(!open.contains("(timeline_id=?)"), "{open}");
        assert!(!open.contains("SCAN t"), "{open}");
        let list = plan(PARTICIPATING);
        assert!(!list.contains("SCAN"), "{list}");
        for _ in 0..101 {
            mesh.open();
        }
        let listed = mesh.ok("alice", "timeline-list", json!({}));
        assert_eq!(listed.as_array().unwrap().len(), 100);
    }

    #[test]
    fn page_tokens_fix_one_snapshot_for_one_reader() {
        let mesh = Mesh::new();
        let timeline = &mesh.open()["timeline_id"];
        let change = |op: &str| mesh.ok("alice", op, json!({"timeline":timeline,"to":"carol"}));
        change("timeline-add");
        for i in 0..5 {
            mesh.ok(
                "alice",
                "timeline-note",
                json!({"timeline":timeline,"text":i.to_string()}),
            );
        }
        let page = |agent: &str, timeline: &Value, limit: i64, token: &Value| {
            mesh.ask(
                agent,
                "timeline-read",
                json!({"timeline":timeline,"limit":limit,"page":token}),
            )
        };
        let first = page("alice", timeline, 3, &Value::Null).unwrap();
        let token = &first["next"];
        mesh.ok(
            "bob",
            "timeline-note",
            json!({"timeline":timeline,"text":"late"}),
        );
        let mut events = first["events"].as_array().unwrap().clone();
        let mut next = token.clone();
        while !next.is_null() {
            let more = page("alice", timeline, 3, &next).unwrap();
            events.extend(more["events"].as_array().unwrap().clone());
            next = more["next"].clone();
        }
        let sequence: Vec<_> = events
            .iter()
            .map(|e| e["origin_seq"].as_str().unwrap())
            .collect();
        assert_eq!(sequence, ["1", "2", "3", "4", "5", "6", "7", "8"]);

        let other = &mesh.open()["timeline_id"];
        assert!(page("bob", timeline, 3, token).is_err());
        assert!(page("alice", other, 3, token).is_err());
        assert!(page("alice", timeline, 4, token).is_err());
        for bad in ["", "v1.0.8", "v1.0.99.0000000000000000", "v2.3.8.x"] {
            assert!(page("alice", timeline, 3, &json!(bad)).is_err(), "{bad}");
        }
        for limit in [0, 101] {
            assert!(page("alice", timeline, limit, &Value::Null).is_err());
        }
        let token = page("carol", timeline, 2, &Value::Null).unwrap()["next"].clone();
        assert!(page("carol", timeline, 2, &token).is_ok());
        change("timeline-remove");
        assert!(page("carol", timeline, 2, &token).is_err());
        change("timeline-add");
        assert!(page("carol", timeline, 2, &token).is_err());
    }
}
