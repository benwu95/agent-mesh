use crate::store::{check_text, field, mailbox, one, rows, uuid};
use anyhow::{Context, Result, anyhow, bail, ensure};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use uuid::Uuid;

pub(crate) const CONFLICT: &str = "event ID already used for a different request";
const UNKNOWN: &str = "unknown timeline";
pub const SUPERVISOR: &str = "@supervisor";
const EVENTS_PAGE: &str =
    "SELECT json_patch(json_object('event_id',e.event_id,'origin_id',e.origin_id,
            'origin_seq',CAST(e.origin_seq AS TEXT),
            'membership_revision',CAST(e.membership_revision AS TEXT),
            'author',e.author_id,
            'author_type',iif(e.author_id='@supervisor','supervisor','session'),
            'kind',e.kind,'reply_to',e.parent_event_id,'task_id',e.task_id,
            'assignee',e.assignee_id,'state',t.state,'question_state',q.state,
            'created',e.created),e.payload)
         FROM timeline_events e LEFT JOIN tasks t ON t.id=e.task_id
         LEFT JOIN questions q ON q.id=e.event_id AND e.kind='question'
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
const TOKEN: &str = "page token does not match this task, reader or limit";
const OPEN_ASSIGNMENT: &str =
    "SELECT EXISTS(SELECT 1 FROM tasks t CROSS JOIN timeline_events e ON e.task_id=t.id
         WHERE t.route='local' AND t.state IN ('submitted','working')
         AND e.kind='assignment' AND e.timeline_id=? AND e.assignee_id=?)";
const PARTICIPATING: &str =
    "SELECT json_object('id',t.id,'objective',t.objective,'opener',t.opener,'created',t.created)
         FROM timelines t JOIN timeline_members m ON m.timeline_id=t.id
         WHERE m.member_id=?1 AND m.removed_revision IS NULL AND t.rowid<?2
         ORDER BY t.rowid DESC LIMIT ?3";
// A summary is the first non-blank line of a text cut at 160 characters, computed here so the
// reply never carries a full text. Marks and counts come from the events up to ?3 only; the state
// is read from the task as it is now. CROSS JOIN fixes the join order: left to the planner, each
// review loops over every event of the task instead of looking up the events it names. SQLite 3.54
// and later return the JSON of a scalar subquery as text, so json() wraps each nested one.
const WORK: &str = "WITH ev AS MATERIALIZED (
        SELECT seq,event_id,author_id,kind,task_id,assignee_id,created,brief,decision,reviewed,
            substr(rtrim(substr(line,1,instr(line||char(10),char(10))-1),char(13)),1,160)
                AS summary
        FROM (SELECT e.origin_seq AS seq,e.event_id,e.author_id,e.kind,e.task_id,e.assignee_id,
                e.created,e.payload->>'brief' AS brief,e.payload->>'decision' AS decision,
                e.payload->'reviewed' AS reviewed,
                ltrim(e.payload->>'text',char(32,9,13,10)) AS line
            FROM timeline_events e
            WHERE e.timeline_id=?1 AND e.origin_id=(SELECT id FROM timeline_origin)
            AND e.origin_seq<=?3 AND e.kind IN ('assignment','outcome','review')
            AND EXISTS(SELECT 1 FROM timeline_members m
                WHERE m.timeline_id=?1 AND m.member_id=?2
                AND m.added_revision<=e.membership_revision
                AND (m.removed_revision IS NULL OR m.removed_revision>e.membership_revision)))
    ), mark AS (
        SELECT task_id,seq AS assigned,0 AS n,0 AS last,0 AS review FROM ev
        WHERE kind='assignment'
        UNION ALL SELECT task_id,0,1,seq,0 FROM ev WHERE kind='outcome'
        UNION ALL SELECT t.task_id,0,0,0,r.seq FROM ev r CROSS JOIN json_each(r.reviewed) j
            CROSS JOIN timeline_events t ON t.timeline_id=?1 AND t.event_id=j.value
            WHERE r.kind='review' AND t.task_id IS NOT NULL
    ), work AS MATERIALIZED (
        SELECT task_id,seq,outcomes,review,NOT ifnull(review>last AND (
            SELECT e.payload->>'decision'='accepted' FROM timeline_events e
            WHERE e.timeline_id=?1 AND e.origin_id=(SELECT id FROM timeline_origin)
            AND e.origin_seq=review),0) AS unresolved
        FROM (SELECT task_id,max(assigned) AS seq,sum(n) AS outcomes,max(last) AS last,
                max(review) AS review
            FROM mark GROUP BY task_id HAVING max(assigned)>0)
    )
    SELECT json_object('counts',json_object('assignments',(SELECT count(*) FROM work),
            'unresolved',(SELECT count(*) FROM work WHERE unresolved)),
        'assignments',json((SELECT json_group_array(json(item)) FROM (SELECT json_object(
            'task_id',w.task_id,'event_id',a.event_id,'requester',a.author_id,
            'assignee',a.assignee_id,'brief',ifnull(a.brief,a.summary),
            'state',(SELECT state FROM tasks WHERE id=w.task_id),'created',a.created,
            'outcome_count',w.outcomes,
            'outcomes',json((SELECT json_group_array(json(item)) FROM (SELECT json_object(
                    'event_id',event_id,'author',author_id,'summary',summary,'created',created)
                    AS item
                FROM ev WHERE kind='outcome' AND task_id=w.task_id ORDER BY seq DESC LIMIT 5))),
            'review',json((SELECT json_object('event_id',event_id,'author',author_id,
                'decision',decision,'summary',summary,'created',created)
                FROM ev WHERE seq=w.review)),
            'unresolved',json(iif(w.unresolved,'true','false'))) AS item
            FROM (SELECT * FROM work ORDER BY unresolved DESC,seq DESC LIMIT ?4 OFFSET ?5) w
            CROSS JOIN ev a ON a.seq=w.seq ORDER BY w.unresolved DESC,w.seq DESC))))";

struct Request {
    event_id: String,
    fingerprint: String,
}

impl Request {
    // Fields added by the daemon, such as ttl, must not turn a retry into a conflict.
    fn parse(r: &Value) -> Result<Self> {
        let op = field(r, "op")?;
        let mut submitted = json!([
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
        // Appended only when present, so a fingerprint stored before these fields still matches.
        if let Value::Array(fields) = &mut submitted
            && (!r["decision"].is_null() || !r["reviewed"].is_null())
        {
            fields.extend([r["decision"].clone(), json!(reviewed(r)?)]);
        }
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

pub struct Recorded {
    request: Request,
    brief: Option<String>,
    target: Target,
}

impl Recorded {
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

    pub fn record(
        &self,
        c: &Connection,
        me: &str,
        to: &str,
        kind: &str,
        text: &str,
        message: &str,
    ) -> Result<Value> {
        let timeline = match &self.target {
            Target::Open {
                objective,
                evidence,
                audience,
            } => {
                let members = audience.iter().map(String::as_str).chain([me, to]);
                let opened = Event::new("opened", &uuid());
                let stored = create(c, me, objective, evidence.as_deref(), members, opened)?;
                field(&stored, "timeline_id")?.to_owned()
            }
            Target::Attach(id) => {
                if member(c, id, to)?.is_none() {
                    admit(c, id, to, me, Event::new("participant-added", &uuid()))?;
                }
                id.clone()
            }
        };
        let mut payload = json!({"text":text,"to":to});
        if let Some(brief) = &self.brief {
            payload["brief"] = json!(brief);
        }
        let assigned = kind == "delegate";
        let stored = Event {
            payload,
            task: assigned.then_some(message),
            assignee: assigned.then_some(to),
            ..self
                .request
                .event(if assigned { "assignment" } else { kind })
        }
        .append(c, &timeline, me)?;
        c.execute(
            "INSERT INTO timeline_messages(message_id,timeline_id,event_id) VALUES(?,?,?)",
            params![message, timeline, self.request.event_id],
        )?;
        Ok(stored)
    }
}

fn create<'a>(
    c: &Connection,
    opener: &'a str,
    objective: &str,
    evidence: Option<&str>,
    members: impl Iterator<Item = &'a str>,
    opened: Event,
) -> Result<Value> {
    let id = uuid();
    c.execute(
        "INSERT INTO timelines(id,opener,objective,evidence) VALUES(?,?,?,?)",
        params![id, opener, objective, evidence],
    )?;
    for member in members.chain([opener, SUPERVISOR]).collect::<BTreeSet<_>>() {
        join(c, &id, member, 1)?;
    }
    Event {
        payload: json!({"text":objective,"evidence":evidence}),
        ..opened
    }
    .append(c, &id, opener)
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
        ensure!(known(c, timeline, parent)?, "unknown reply target");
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

pub fn open(
    c: &Connection,
    me: &str,
    r: &Value,
    local: impl Fn(&str) -> Result<()>,
) -> Result<Value> {
    ensure!(
        me == SUPERVISOR,
        "only the supervisor opens a task without a message. \
         Open one with --objective on send, discuss or delegate"
    );
    let request = Request::parse(r)?;
    if let Some(original) = request.replay(c, me)? {
        return Ok(original);
    }
    let objective = short(r, "objective")?.context("missing objective")?;
    let evidence = short(r, "evidence")?;
    let audience = audience(r)?;
    for id in &audience {
        local(id)?;
    }
    create(
        c,
        me,
        &objective,
        evidence.as_deref(),
        audience.iter().map(String::as_str),
        request.event("opened"),
    )
}

pub fn review(c: &Connection, me: &str, r: &Value) -> Result<Value> {
    let timeline = field(r, "timeline")?;
    member(c, timeline, me)?.context(UNKNOWN)?;
    ensure!(
        me == SUPERVISOR,
        "only the supervisor records a review decision"
    );
    let request = Request::parse(r)?;
    if let Some(original) = request.replay(c, me)? {
        return Ok(original);
    }
    let text = field(r, "text")?;
    check_text(text)?;
    let decision = field(r, "decision")?;
    ensure!(
        matches!(decision, "accepted" | "changes-requested"),
        "decision must be accepted or changes-requested"
    );
    let reviewed = reviewed(r)?;
    ensure!(
        (1..=64).contains(&reviewed.len()),
        "name 1 to 64 reviewed events"
    );
    for id in &reviewed {
        ensure!(known(c, timeline, id)?, "unknown reviewed event {id}");
    }
    Event {
        payload: json!({"text":text,"decision":decision,"reviewed":reviewed}),
        ..request.event("review")
    }
    .append(c, timeline, me)
}

// An answer is recorded when it is stored. Its author may have left the audience since it
// received the message, so no membership is checked.
pub fn answer(
    c: &Connection,
    parent: &str,
    message: &str,
    me: &str,
    to: &str,
    kind: &str,
    text: &str,
) -> Result<()> {
    let Some((timeline, answered)) = c
        .query_row(
            "SELECT timeline_id,event_id FROM timeline_messages WHERE message_id=?",
            [parent],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()?
    else {
        return Ok(());
    };
    let id = uuid();
    let outcome = kind == "outcome";
    Event {
        payload: json!({"text":text,"to":to}),
        task: outcome.then_some(parent),
        assignee: outcome.then_some(me),
        parent: Some(&answered),
        ..Event::new(kind, &id)
    }
    .append(c, &timeline, me)?;
    link(c, message, &timeline, &id)
}

pub(crate) fn link(c: &Connection, message: &str, timeline: &str, event: &str) -> Result<()> {
    c.execute(
        "INSERT INTO timeline_messages(message_id,timeline_id,event_id) VALUES(?,?,?)",
        params![message, timeline, event],
    )?;
    Ok(())
}

pub(crate) fn assignment(c: &Connection, task: &str) -> Result<Option<(String, String)>> {
    Ok(c.query_row(
        "SELECT timeline_id,event_id FROM timeline_events WHERE task_id=? AND kind='assignment'",
        [task],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()?)
}

// A question step is recorded when it is stored, like an answer, so no membership is checked.
// It carries no task ID: a review of it must not count for the assignment in the work list.
pub(crate) fn question_event(
    c: &Connection,
    timeline: &str,
    kind: &str,
    id: &str,
    author: &str,
    parent: &str,
    payload: Value,
) -> Result<()> {
    Event {
        payload,
        parent: Some(parent),
        ..Event::new(kind, id)
    }
    .append(c, timeline, author)?;
    Ok(())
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
    if let Change::Remove = change {
        let opener: String =
            c.query_row("SELECT opener FROM timelines WHERE id=?", [timeline], |r| {
                r.get(0)
            })?;
        ensure!(
            opener == me,
            "only the opener of the task can remove a participant"
        );
    }
    let request = Request::parse(r)?;
    if let Some(original) = request.replay(c, me)? {
        return Ok(original);
    }
    let who = resolve()?;
    let current = member(c, timeline, &who)?;
    if let Change::Add = change {
        ensure!(current.is_none(), "already a participant");
        return admit(c, timeline, &who, me, request.event("participant-added"));
    }
    ensure!(current.is_some(), "not a participant");
    ensure!(who != me, "the opener of the task must stay");
    let open: bool = c.query_row(OPEN_ASSIGNMENT, [timeline, &who], |row| row.get(0))?;
    ensure!(!open, "finish or cancel the participant's assignment first");
    c.execute(
        "UPDATE timeline_members SET removed_revision=?
         WHERE timeline_id=? AND member_id=? AND removed_revision IS NULL",
        params![next_revision(c, timeline)?, timeline, who],
    )?;
    Event {
        payload: json!({"participant":who}),
        ..request.event("participant-removed")
    }
    .append(c, timeline, me)
}

fn next_revision(c: &Connection, timeline: &str) -> Result<i64> {
    Ok(c.query_row(
        "UPDATE timelines SET membership_revision=membership_revision+1 WHERE id=?
         RETURNING membership_revision",
        [timeline],
        |row| row.get(0),
    )?)
}

fn admit(c: &Connection, timeline: &str, who: &str, author: &str, event: Event) -> Result<Value> {
    join(c, timeline, who, next_revision(c, timeline)?)?;
    Event {
        payload: json!({"participant":who}),
        ..event
    }
    .append(c, timeline, author)
}

// The supervisor has no agents row, so an operation that reads the caller's profile stays closed
// to it until it is listed here.
pub fn guard(r: &Value) -> Result<()> {
    let named = |key: &str| r[key] == SUPERVISOR;
    let listed = r["audience"]
        .as_array()
        .is_some_and(|ids| ids.iter().any(|id| id == SUPERVISOR));
    ensure!(
        !named("agent") && !named("to") && !listed,
        "the supervisor has no mailbox and joins every shared task by itself"
    );
    if r["supervisor"] != true {
        return Ok(());
    }
    ensure!(
        r["agent"].is_null(),
        "choose a session or the supervisor, not both"
    );
    ensure!(
        matches!(
            r["op"].as_str(),
            Some(
                "timeline-list"
                    | "timeline-read"
                    | "timeline-work"
                    | "timeline-open"
                    | "timeline-note"
                    | "timeline-review"
                    | "timeline-add"
                    | "repo-timeline-add"
                    | "timeline-remove"
                    | "question-answer"
                    | "question-show"
                    | "question-list"
            )
        ),
        "the supervisor acts only on shared tasks and questions"
    );
    Ok(())
}

// These requests must reach neither caller renewal nor mailbox consumption.
pub fn passive(c: &Connection, op: &str, r: &Value) -> Result<Option<Value>> {
    if !matches!(op, "timeline-read" | "timeline-list" | "timeline-work") {
        return Ok(None);
    }
    let me = reader(c, r)?;
    match op {
        "timeline-read" => read(c, me, r),
        "timeline-work" => work(c, me, r),
        _ => list(c, me, r),
    }
    .map(Some)
}

pub(crate) fn reader<'a>(c: &Connection, r: &'a Value) -> Result<&'a str> {
    if r["supervisor"] == true {
        return Ok(SUPERVISOR);
    }
    let me = field(r, "agent").context("set AGENT_ID or --as to a registered local session")?;
    ensure!(
        mailbox(c, me)?["provider"] != "remote",
        "remote identities cannot act locally"
    );
    Ok(me)
}

// No snapshot is needed: a task is never deleted, so one opened later has a higher row ID
// than every task of the first page.
fn list(c: &Connection, me: &str, r: &Value) -> Result<Value> {
    let limit = limit(r, 100)?;
    let scope = json!(["list", me, limit]);
    let before = match r["page"].as_str() {
        None => i64::MAX,
        Some(page) => {
            let [before] =
                unseal(page, &scope).context("page token does not match this reader or limit")?;
            before
        }
    };
    let mut timelines = rows(c, PARTICIPATING, params![me, before, limit + 1])?;
    let more = timelines.len() as i64 > limit;
    timelines.truncate(limit as usize);
    let next = match timelines.last() {
        Some(last) if more => {
            let row: i64 = c.query_row(
                "SELECT rowid FROM timelines WHERE id=?",
                [field(last, "id")?],
                |row| row.get(0),
            )?;
            Some(seal(&scope, &[row]))
        }
        _ => None,
    };
    Ok(json!({"timelines":timelines,"next":next}))
}

fn work(c: &Connection, me: &str, r: &Value) -> Result<Value> {
    let timeline = field(r, "timeline")?;
    let added = member(c, timeline, me)?.context(UNKNOWN)?;
    let limit = limit(r, 100)?;
    let scope = json!(["work", timeline, me, limit, added]);
    let [offset, through] = match r["page"].as_str() {
        None => [0, latest(c, timeline)?],
        Some(page) => unseal(page, &scope).context(TOKEN)?,
    };
    let mut list = one(c, WORK, params![timeline, me, through, limit, offset])?;
    let shown = offset + list["assignments"].as_array().map_or(0, Vec::len) as i64;
    list["next"] = match list["counts"]["assignments"].as_i64() {
        Some(all) if shown < all => json!(seal(&scope, &[shown, through])),
        _ => Value::Null,
    };
    list["timeline"] = head(c, timeline)?;
    Ok(list)
}

pub(crate) fn limit(r: &Value, default: i64) -> Result<i64> {
    let limit = r["limit"].as_i64().unwrap_or(default);
    ensure!((1..=100).contains(&limit), "limit must be 1..100");
    Ok(limit)
}

// A token opens only under the scope it was sealed with, so each command names itself there.
pub(crate) fn seal(scope: &Value, numbers: &[i64]) -> String {
    let signed: Vec<Value> = (scope.as_array().into_iter().flatten().cloned())
        .chain(numbers.iter().map(|n| json!(n)))
        .collect();
    let numbers: Vec<_> = numbers.iter().map(i64::to_string).collect();
    format!("v1.{}.{}", numbers.join("."), &digest(&json!(signed))[..16])
}

pub(crate) fn unseal<const N: usize>(page: &str, scope: &Value) -> Option<[i64; N]> {
    let (numbers, _) = page.strip_prefix("v1.")?.rsplit_once('.')?;
    let numbers: Vec<i64> = (numbers.split('.').map(|n| n.parse().ok())).collect::<Option<_>>()?;
    (seal(scope, &numbers) == page).then_some(numbers.try_into().ok()?)
}

fn latest(c: &Connection, timeline: &str) -> Result<i64> {
    Ok(c.query_row(
        "SELECT max(last_seq) FROM timeline_origin_sequences WHERE timeline_id=?",
        [timeline],
        |row| row.get(0),
    )?)
}

fn head(c: &Connection, timeline: &str) -> Result<Value> {
    one(
        c,
        "SELECT json_object('id',id,'objective',objective,'evidence',evidence,'opener',opener,
            'membership_revision',CAST(membership_revision AS TEXT),'created',created,
            'participants',json((SELECT json_group_array(member_id) FROM timeline_members
                WHERE timeline_id=timelines.id AND removed_revision IS NULL)))
         FROM timelines WHERE id=?",
        [timeline],
    )
}

fn read(c: &Connection, me: &str, r: &Value) -> Result<Value> {
    let timeline = field(r, "timeline")?;
    let added = member(c, timeline, me)?.context(UNKNOWN)?;
    let limit = limit(r, 50)?;
    let scope = json!([timeline, me, limit, added]);
    let [after, through] = match r["page"].as_str() {
        None => [0, latest(c, timeline)?],
        Some(page) => unseal(page, &scope).context(TOKEN)?,
    };
    let mut events = rows(
        c,
        EVENTS_PAGE,
        params![timeline, after, through, me, limit + 1],
    )?;
    let more = events.len() as i64 > limit;
    events.truncate(limit as usize);
    let next = match events.last() {
        Some(last) if more => Some(seal(
            &scope,
            &[field(last, "origin_seq")?.parse()?, through],
        )),
        _ => None,
    };
    Ok(json!({"timeline":head(c, timeline)?,"events":events,"next":next}))
}

fn known(c: &Connection, timeline: &str, event: &str) -> Result<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM timeline_events WHERE timeline_id=? AND event_id=?)",
        [timeline, event],
        |row| row.get(0),
    )?)
}

pub(crate) fn member(c: &Connection, timeline: &str, id: &str) -> Result<Option<i64>> {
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

pub(crate) fn event_id(raw: &str) -> Result<String> {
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

fn reviewed(r: &Value) -> Result<BTreeSet<String>> {
    let ids: Vec<String> = match &r["reviewed"] {
        Value::Null => vec![],
        ids => serde_json::from_value(ids.clone()).context("invalid reviewed events")?,
    };
    ids.iter().map(|id| event_id(id)).collect()
}

pub(crate) fn digest(value: &Value) -> String {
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

    fn string(value: &Value, key: &str) -> String {
        value[key].as_str().unwrap().to_owned()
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
            if agent == SUPERVISOR {
                request["supervisor"] = json!(true);
            } else {
                request["agent"] = json!(agent);
            }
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

        fn links(&self) -> Vec<(String, String)> {
            let mut query = self
                .sql
                .prepare("SELECT message_id,event_id FROM timeline_messages ORDER BY message_id")
                .unwrap();
            query
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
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
    fn the_supervisor_is_guarded_on_every_operation() {
        const SHARED: [&str; 12] = [
            "timeline-list",
            "timeline-read",
            "timeline-work",
            "timeline-open",
            "timeline-note",
            "timeline-review",
            "timeline-add",
            "repo-timeline-add",
            "timeline-remove",
            "question-answer",
            "question-show",
            "question-list",
        ];
        const OTHER: [&str; 47] = [
            "join",
            "register",
            "runtime-start",
            "runtime-start-write",
            "discover",
            "repo-discover",
            "repo-list",
            "repo-inspect",
            "list",
            "sessions",
            "repo-sessions",
            "inspect",
            "watch",
            "peer-add",
            "peer-remove",
            "stop",
            "runtime-next",
            "notice",
            "activity",
            "heartbeat",
            "whoami",
            "leave",
            "unregister",
            "send",
            "delegate",
            "discuss",
            "repo-send",
            "repo-delegate",
            "repo-discuss",
            "timeline-send",
            "timeline-delegate",
            "timeline-discuss",
            "repo-timeline-send",
            "repo-timeline-delegate",
            "repo-timeline-discuss",
            "broadcast",
            "thread",
            "reply",
            "follow-up",
            "replies",
            "inbox",
            "history",
            "tasks",
            "status",
            "cancel",
            "question-ask",
            "question-withdraw",
        ];
        for op in SHARED {
            assert!(guard(&json!({"op":op,"supervisor":true})).is_ok(), "{op}");
            assert!(
                guard(&json!({"op":op,"supervisor":true,"agent":"alice"})).is_err(),
                "{op}"
            );
        }
        for op in OTHER.into_iter().chain(["repo-timeline-remove", "unknown"]) {
            assert!(guard(&json!({"op":op,"supervisor":true})).is_err(), "{op}");
        }
        assert!(guard(&json!({"supervisor":true})).is_err());
        for op in SHARED.into_iter().chain(OTHER) {
            assert!(guard(&json!({"op":op,"agent":"alice","to":"bob"})).is_ok());
            assert!(guard(&json!({"op":op,"supervisor":false,"agent":"alice"})).is_ok());
            for named in [
                json!({"agent":SUPERVISOR}),
                json!({"agent":"alice","to":SUPERVISOR}),
                json!({"agent":"alice","to":"bob","audience":["carol",SUPERVISOR]}),
                json!({"supervisor":true,"to":SUPERVISOR}),
                json!({"supervisor":true,"audience":[SUPERVISOR]}),
            ] {
                let mut request = named;
                request["op"] = json!(op);
                assert!(guard(&request).is_err(), "{request}");
            }
        }
        assert!(guard(&json!({"op":"send","agent":"alice","audience":"x"})).is_ok());
        let asked = json!({"op":"question-ask","agent":"alice","respondent":SUPERVISOR});
        assert!(guard(&asked).is_ok());
    }

    #[test]
    fn the_supervisor_follows_every_task_and_holds_no_mailbox() {
        let mesh = Mesh::new();
        let task = mesh.open();
        let timeline = &task["timeline_id"];
        let mail = mesh.state()[7];
        let note = mesh.ok(
            SUPERVISOR,
            "timeline-note",
            json!({"timeline":timeline,"text":"looks right"}),
        );
        assert_eq!(mesh.state()[7], mail);
        let page = mesh.read(SUPERVISOR, timeline);
        let events = page["events"].as_array().unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0]["author_type"], "session");
        assert_eq!(events[2]["event_id"], note["event_id"]);
        assert_eq!(events[2]["author"], SUPERVISOR);
        assert_eq!(events[2]["author_type"], "supervisor");
        assert_eq!(mesh.read("bob", timeline)["events"], page["events"]);

        for (op, request) in [
            ("inbox", json!({})),
            ("whoami", json!({})),
            ("list", json!({})),
            ("broadcast", json!({"text":"t"})),
            ("send", json!({"to":"bob","text":"t"})),
            ("delegate", json!({"to":"bob","text":"t"})),
            (
                "timeline-delegate",
                json!({"to":"bob","text":"t","objective":"o"}),
            ),
        ] {
            assert_eq!(
                mesh.fails(SUPERVISOR, op, request),
                "the supervisor acts only on shared tasks and questions",
                "{op}"
            );
        }
        for (op, request) in [
            ("send", json!({"to":SUPERVISOR,"text":"t"})),
            ("delegate", json!({"to":SUPERVISOR,"text":"t"})),
            ("discuss", json!({"to":SUPERVISOR,"text":"t"})),
            (
                "timeline-delegate",
                json!({"to":SUPERVISOR,"text":"t","objective":"o"}),
            ),
            (
                "timeline-delegate",
                json!({"to":"bob","text":"t","objective":"o","audience":[SUPERVISOR]}),
            ),
            ("timeline-add", json!({"timeline":timeline,"to":SUPERVISOR})),
            (
                "timeline-remove",
                json!({"timeline":timeline,"to":SUPERVISOR}),
            ),
        ] {
            mesh.fails("alice", op, request);
        }
        let before = mesh.state();
        for request in [
            json!({"op":"inbox","agent":SUPERVISOR}),
            json!({"op":"timeline-list","agent":SUPERVISOR}),
            json!({"op":"timeline-list","agent":"alice","supervisor":true}),
        ] {
            assert!(mesh.db.query(&request).is_err(), "{request}");
        }
        assert_eq!(mesh.state(), before);
        let sent = mesh.ok("alice", "broadcast", json!({"text":"all"}));
        assert_eq!(sent.as_array().unwrap().len(), 3);
        let held: i64 = mesh
            .sql
            .query_row(
                "SELECT count(*) FROM messages WHERE ?1 IN (src,dst)",
                [SUPERVISOR],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(held, 0);

        for _ in 0..100 {
            mesh.open();
        }
        let listed = mesh.ok(SUPERVISOR, "timeline-list", json!({}));
        let first = listed["timelines"].as_array().unwrap();
        assert_eq!(first.len(), 100);
        assert!(first.iter().all(|t| t["id"] != *timeline));
        let rest = mesh.ok(SUPERVISOR, "timeline-list", json!({"page":listed["next"]}));
        assert_eq!(
            rest["timelines"],
            json!([{"id":timeline,"objective":"ship it",
            "opener":"alice","created":rest["timelines"][0]["created"]}])
        );
        assert!(rest["next"].is_null());
    }

    #[test]
    fn the_supervisor_opens_a_task_without_a_message() {
        let mesh = Mesh::new();
        mesh.db.peer("remote", json!({}), None).unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        mesh.db
            .query(
                &json!({"op":"join","id":"far","provider":"codex","session":"far",
                "workspace":elsewhere.path(),"wake":"none"}),
            )
            .unwrap();
        let request = json!({"objective":"ship it","evidence":"issue 11",
            "audience":["bob","far"],"event_id":uuid()});
        let before = mesh.state();
        let opened = mesh.ok(SUPERVISOR, "timeline-open", request.clone());
        let grown: Vec<_> = (mesh.state().iter().zip(&before))
            .map(|(now, was)| now - was)
            .collect();
        assert_eq!(grown, [1, 1, 3, 0, 1, 1, 0, 0]);
        assert_eq!(opened["event_id"], request["event_id"]);
        let timeline = &opened["timeline_id"];
        let page = mesh.read("bob", timeline);
        assert_eq!(page["timeline"]["opener"], SUPERVISOR);
        assert_eq!(page["timeline"]["objective"], "ship it");
        assert_eq!(page["timeline"]["evidence"], "issue 11");
        assert_eq!(
            page["timeline"]["participants"],
            json!(["@supervisor", "bob", "far"])
        );
        let events = page["events"].as_array().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["kind"], "opened");
        assert_eq!(events[0]["author"], SUPERVISOR);
        assert_eq!(events[0]["author_type"], "supervisor");
        assert_eq!(events[0]["text"], "ship it");

        let before = mesh.state();
        let repeat = mesh.ok(SUPERVISOR, "timeline-open", request.clone());
        assert_eq!(repeat["duplicate"], true);
        assert_eq!(repeat["timeline_id"], *timeline);
        assert_eq!(mesh.state(), before);
        let mut changed = request;
        changed["objective"] = json!("other");
        assert_eq!(mesh.fails(SUPERVISOR, "timeline-open", changed), CONFLICT);
        for request in [
            json!({"objective":"o","audience":["missing"]}),
            json!({"objective":"o","audience":["remote"],"remote_scope":true}),
            json!({"objective":" "}),
            json!({"evidence":"e"}),
        ] {
            mesh.fails(SUPERVISOR, "timeline-open", request);
        }
        assert!(
            mesh.fails("alice", "timeline-open", json!({"objective":"o"}))
                .contains("--objective")
        );

        let within = |op: &str| {
            mesh.ok(
                "bob",
                op,
                json!({"to":"carol","text":"t","timeline":timeline}),
            )
        };
        within("timeline-send");
        within("timeline-discuss");
        within("timeline-delegate");
        let who = |to: &str| json!({"timeline":timeline,"to":to});
        mesh.ok("bob", "timeline-add", who("dave"));
        assert_eq!(
            mesh.fails("bob", "timeline-remove", who("dave")),
            "only the opener of the task can remove a participant"
        );
        assert_eq!(
            mesh.fails(SUPERVISOR, "timeline-remove", who("carol")),
            "finish or cancel the participant's assignment first"
        );
        mesh.ok(SUPERVISOR, "timeline-remove", who("dave"));
        assert_eq!(
            mesh.read(SUPERVISOR, timeline)["timeline"]["participants"],
            json!(["@supervisor", "bob", "carol", "far"])
        );
        assert_eq!(mesh.kinds(SUPERVISOR, timeline).len(), 7);
    }

    #[test]
    fn the_supervisor_records_review_decisions() {
        let mesh = Mesh::new();
        let task = mesh.open();
        let other = mesh.open();
        let timeline = &task["timeline_id"];
        mesh.ok(
            "bob",
            "reply",
            json!({"id":task["id"],"text":"done, one test fails"}),
        );
        for n in 0..61 {
            mesh.ok(
                "alice",
                "timeline-note",
                json!({"timeline":timeline,"text":n.to_string()}),
            );
        }
        let page = mesh.ok(
            SUPERVISOR,
            "timeline-read",
            json!({"timeline":timeline,"limit":100}),
        );
        let ids: Vec<_> = page["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["event_id"].clone())
            .collect();
        assert_eq!(ids.len(), 64);
        let (opened, assigned, outcome) = (&ids[0], &ids[1], &ids[2]);
        let review = |decision: &str, text: &str, reviewed: Value| {
            json!({"timeline":timeline,"text":text,"decision":decision,"reviewed":reviewed,
                "event_id":uuid()})
        };
        let before = mesh.state();
        let first = review("changes-requested", "fix the test", json!([outcome]));
        let stored = mesh.ok(SUPERVISOR, "timeline-review", first.clone());
        let second = review("accepted", "good", json!([outcome, assigned]));
        mesh.ok(SUPERVISOR, "timeline-review", second.clone());
        mesh.ok(
            SUPERVISOR,
            "timeline-review",
            review("accepted", "noted", json!([opened])),
        );
        mesh.ok(
            SUPERVISOR,
            "timeline-review",
            review("accepted", "all", json!(ids)),
        );
        let grown: Vec<_> = (mesh.state().iter().zip(&before))
            .map(|(now, was)| now - was)
            .collect();
        assert_eq!(grown, [0, 0, 0, 0, 4, 4, 0, 0]);
        assert!(mesh.db.jobs().unwrap().is_empty());
        assert!(mesh.db.claim("bob").unwrap().is_none());

        let reopened = Store::open(mesh.dir.path()).unwrap();
        let page = reopened
            .query(
                &json!({"op":"timeline-read","supervisor":true,"timeline":timeline,
                "limit":100}),
            )
            .unwrap();
        let events = page["events"].as_array().unwrap();
        let mut both = [outcome.clone(), assigned.clone()];
        both.sort_by_key(|id| id.as_str().unwrap().to_owned());
        for (event, decision, text, reviewed) in [
            (
                &events[64],
                "changes-requested",
                "fix the test",
                json!([outcome]),
            ),
            (&events[65], "accepted", "good", json!(both)),
            (&events[66], "accepted", "noted", json!([opened])),
        ] {
            assert_eq!(event["kind"], "review");
            assert_eq!(event["author"], SUPERVISOR);
            assert_eq!(event["author_type"], "supervisor");
            assert_eq!(event["decision"], decision);
            assert_eq!(event["text"], text);
            assert_eq!(event["reviewed"], reviewed);
        }
        assert_eq!(events[64]["event_id"], stored["event_id"]);
        assert_eq!(events[67]["reviewed"].as_array().unwrap().len(), 64);

        let before = mesh.state();
        let mut reordered = second.clone();
        reordered["reviewed"] = json!([assigned, outcome.as_str().unwrap().to_uppercase()]);
        for request in [first.clone(), second, reordered] {
            let repeat = mesh.ok(SUPERVISOR, "timeline-review", request);
            assert_eq!(repeat["duplicate"], true);
        }
        assert_eq!(mesh.state(), before);
        for (key, value) in [
            ("decision", json!("accepted")),
            ("text", json!("other")),
            ("reviewed", json!([assigned])),
        ] {
            let mut changed = first.clone();
            changed[key] = value;
            assert_eq!(
                mesh.fails(SUPERVISOR, "timeline-review", changed),
                CONFLICT,
                "{key}"
            );
        }

        let mut many = ids.clone();
        many.push(stored["event_id"].clone());
        assert_eq!(
            mesh.fails(
                SUPERVISOR,
                "timeline-review",
                review("accepted", "t", json!(many))
            ),
            "name 1 to 64 reviewed events"
        );
        for (agent, request) in [
            ("alice", review("accepted", "t", json!([outcome]))),
            ("dave", review("accepted", "t", json!([outcome]))),
            (SUPERVISOR, review("accepted", "t", json!([]))),
            (SUPERVISOR, review("accepted", "t", Value::Null)),
            (
                SUPERVISOR,
                review("accepted", "t", json!([other["event_id"]])),
            ),
            (
                SUPERVISOR,
                review("accepted", "t", json!([outcome, uuid()])),
            ),
            (SUPERVISOR, review("accepted", "t", json!(["not a uuid"]))),
            (SUPERVISOR, review("accepted", "t", json!("x"))),
            (SUPERVISOR, review("rejected", "t", json!([outcome]))),
            (SUPERVISOR, review("accepted", " ", json!([outcome]))),
            (
                SUPERVISOR,
                review("accepted", &"n".repeat(65537), json!([outcome])),
            ),
        ] {
            mesh.fails(agent, "timeline-review", request);
        }
        let mut undecided = review("accepted", "t", json!([outcome]));
        undecided["decision"] = Value::Null;
        mesh.fails(SUPERVISOR, "timeline-review", undecided);
        mesh.ok(
            SUPERVISOR,
            "timeline-review",
            review("accepted", "t", json!(ids)),
        );
    }

    #[test]
    fn the_work_list_keeps_unjudged_work_unresolved() {
        let mesh = Mesh::new();
        let first = mesh.open();
        let timeline = &first["timeline_id"];
        let change =
            |op: &str, who: &str| mesh.ok("alice", op, json!({"timeline":timeline,"to":who}));
        change("timeline-add", "dave");
        let second = mesh.ok(
            "alice",
            "timeline-delegate",
            json!({"to":"carol","text":"review the change\nin detail","timeline":timeline}),
        );
        let work = |agent: &str| {
            let list = mesh.ok(agent, "timeline-work", json!({"timeline":timeline}));
            let item = |task: &Value| {
                let all = list["assignments"].as_array().unwrap();
                let found = all.iter().find(|a| a["task_id"] == task["id"]);
                found.cloned().unwrap_or_default()
            };
            (item(&first), item(&second), list)
        };
        let review = |decision: &str, reviewed: &Value| {
            mesh.ok(
                SUPERVISOR,
                "timeline-review",
                json!({"timeline":timeline,"text":format!("{decision}\nbecause"),
                    "decision":decision,"reviewed":[reviewed]}),
            )
        };

        let (one, two, list) = work("alice");
        let fields = |value: &Value| {
            value
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(fields(&list), ["assignments", "counts", "next", "timeline"]);
        assert!(!format!("{:?}{:?}", fields(&one), list["counts"]).contains("complete"));
        assert_eq!(list["timeline"]["objective"], "ship it");
        assert_eq!(list["counts"], json!({"assignments":2,"unresolved":2}));
        assert_eq!(list["assignments"], json!([two, one]));
        assert_eq!(
            one,
            json!({"task_id":first["id"],"event_id":first["event_id"],"requester":"alice",
                "assignee":"bob","brief":"write tests","state":"submitted",
                "created":one["created"],"outcome_count":0,"outcomes":[],"review":null,
                "unresolved":true})
        );
        assert_eq!(two["brief"], "review the change");
        assert_eq!(two["assignee"], "carol");

        mesh.ok(
            "bob",
            "reply",
            json!({"id":first["id"],"text":"\n \n  done, but one test fails\r\nsee the log"}),
        );
        let (one, other, list) = work("alice");
        assert_eq!(other, two);
        assert_eq!(list["assignments"], json!([two, one]));
        assert_eq!(one["state"], "completed");
        assert_eq!(one["unresolved"], true);
        assert_eq!(one["outcome_count"], 1);
        assert_eq!(one["outcomes"][0]["summary"], "done, but one test fails");
        assert_eq!(one["outcomes"][0]["author"], "bob");
        let outcome = &one["outcomes"][0]["event_id"];

        let asked = review("changes-requested", outcome);
        let (one, other, list) = work("alice");
        assert_eq!(other, two);
        assert_eq!(one["unresolved"], true);
        assert_eq!(
            one["review"],
            json!({"event_id":asked["event_id"],"author":SUPERVISOR,
                "decision":"changes-requested","summary":"changes-requested",
                "created":one["review"]["created"]})
        );
        assert_eq!(list["counts"]["unresolved"], 2);

        review("accepted", outcome);
        let (one, other, list) = work("bob");
        assert_eq!(other, two);
        assert_eq!(one["unresolved"], false);
        assert_eq!(one["review"]["decision"], "accepted");
        assert_eq!(list["counts"], json!({"assignments":2,"unresolved":1}));
        assert_eq!(list["assignments"], json!([two, one]));

        mesh.ok(
            "bob",
            "timeline-note",
            json!({"timeline":timeline,"text":"one more thing","assignment":first["id"]}),
        );
        let (one, other, _) = work(SUPERVISOR);
        assert_eq!(other, two);
        assert_eq!(one["unresolved"], true);
        assert_eq!(one["review"]["decision"], "accepted");
        assert_eq!(one["outcome_count"], 2);
        assert_eq!(one["outcomes"][0]["summary"], "one more thing");
        assert_eq!(one["outcomes"][1]["event_id"], *outcome);

        review("accepted", &second["event_id"]);
        let (was, two, list) = work("alice");
        assert_eq!(was, one);
        assert_eq!(two["unresolved"], false);
        assert_eq!(two["state"], "submitted");
        assert_eq!(list["assignments"], json!([one, two]));
        mesh.ok(
            "carol",
            "reply",
            json!({"id":second["id"],"text":"looks fine"}),
        );
        let (was, two, _) = work("alice");
        assert_eq!(was, one);
        assert_eq!(two["unresolved"], true);
        assert_eq!(two["state"], "completed");

        let seen = |agent: &str| {
            let (_, two, list) = work(agent);
            (two, list["counts"].clone())
        };
        change("timeline-remove", "dave");
        review("accepted", &two["outcomes"][0]["event_id"]);
        change("timeline-add", "dave");
        let (two, counts) = seen(SUPERVISOR);
        assert_eq!(two["unresolved"], false);
        assert_eq!(counts, json!({"assignments":2,"unresolved":1}));
        let (missed, counts) = seen("dave");
        assert_eq!(missed["unresolved"], true);
        assert_eq!(missed["review"]["summary"], "accepted");
        assert_ne!(missed["review"], two["review"]);
        assert_eq!(counts, json!({"assignments":1,"unresolved":1}));

        change("timeline-remove", "dave");
        let hidden = mesh.ok(
            "carol",
            "timeline-note",
            json!({"timeline":timeline,"text":"final","assignment":second["id"]}),
        );
        change("timeline-add", "dave");
        review("accepted", &hidden["event_id"]);
        let (two, _) = seen(SUPERVISOR);
        assert_eq!(two["unresolved"], false);
        assert_eq!(two["outcome_count"], 2);
        let (named, counts) = seen("dave");
        assert_eq!(named["unresolved"], false);
        assert_eq!(named["outcome_count"], 1);
        assert_eq!(named["review"], two["review"]);
        assert_eq!(counts, json!({"assignments":1,"unresolved":0}));
        change("timeline-remove", "dave");

        for (agent, id) in [("dave", timeline.clone()), ("alice", json!(uuid()))] {
            assert_eq!(
                mesh.fails(agent, "timeline-work", json!({"timeline":id})),
                UNKNOWN
            );
        }
    }

    #[test]
    fn requests_are_bounded_and_fingerprint_only_submitted_fields() {
        let base = json!({"op":"timeline-delegate","event_id":uuid(),"to":"bob","text":"t",
            "objective":"o","audience":["x","y"]});
        let with = |key: &str, value: Value| {
            let mut r = base.clone();
            r[key] = value;
            Recorded::parse(&r)
        };
        let print = |a: Result<Recorded>| a.unwrap().request.fingerprint;
        let original = print(Recorded::parse(&base));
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
            print(Recorded::parse(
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
        // A request stored before a field joined the fingerprint must still match after it.
        let pinned = Request::parse(&json!({"op":"repo-timeline-note","text":"pinned",
            "timeline":"t","event_id":uuid(),"ttl":60}))
        .unwrap();
        assert_eq!(
            pinned.fingerprint,
            "e4ddddcd494a28427260763c12338ce203501269a2d9e9c8d698e99492c37b44"
        );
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
            json!(["@supervisor", "alice", "bob", "carol"])
        );
        let events = page["events"].as_array().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["kind"], "opened");
        assert_eq!(events[0]["author_type"], "session");
        assert_eq!(events[0]["text"], "ship it");
        assert_eq!(events[0]["origin_seq"], "1");
        assert_eq!(events[0]["membership_revision"], "1");
        assert_eq!(events[1]["kind"], "assignment");
        assert_eq!(events[1]["event_id"], event);
        assert_eq!(events[1]["author"], "alice");
        assert_eq!(events[1]["assignee"], "bob");
        assert_eq!(events[1]["text"], "private detail");
        assert_eq!(events[1]["brief"], "write tests");
        assert_eq!(events[1]["to"], "bob");
        assert_eq!(events[1]["task_id"], first["id"]);
        assert_eq!(events[1]["state"], "submitted");
        assert_eq!(events[1]["origin_seq"], "2");
        assert_eq!(
            mesh.links(),
            [(string(&first, "id"), string(&first, "event_id"))]
        );

        let second = mesh.ok(
            "bob",
            "timeline-delegate",
            json!({"to":"carol","text":"review","timeline":timeline}),
        );
        assert_eq!(second["timeline_id"], *timeline);
        let attached = &mesh.read("carol", timeline)["events"][2];
        assert_eq!(attached["kind"], "assignment");
        assert_eq!(attached["text"], "review");
        assert_eq!(attached["to"], "carol");
        assert!(attached["brief"].is_null());
        assert_eq!(mesh.links().len(), 2);
        let inbox = |id: &str| {
            mesh.ok(id, "inbox", json!({"peek":true}))
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!((inbox("alice"), inbox("bob"), inbox("carol")), (0, 1, 1));
        assert_eq!(
            mesh.fails(
                "dave",
                "timeline-delegate",
                json!({"to":"bob","text":"no","timeline":timeline}),
            ),
            UNKNOWN
        );
        mesh.fails(
            "alice",
            "timeline-delegate",
            json!({"to":"bob","text":"no","timeline":uuid()}),
        );
    }

    #[test]
    fn each_kind_of_mail_opens_and_joins_a_task() {
        let mesh = Mesh::new();
        for kind in ["send", "discuss", "delegate"] {
            let op = format!("timeline-{kind}");
            let stored = if kind == "delegate" {
                "assignment"
            } else {
                kind
            };
            let request = json!({"to":"bob","text":format!("{kind} first"),"objective":kind,
                "evidence":"e","audience":["carol"],"event_id":uuid()});
            let before = mesh.state();
            let first = mesh.ok("alice", &op, request.clone());
            let grown: Vec<_> = (mesh.state().iter().zip(&before))
                .map(|(now, was)| now - was)
                .collect();
            let tasks = (kind == "delegate") as i64;
            assert_eq!(grown, [1, 1, 4, 0, 2, 2, tasks, 1], "{kind}");
            assert_eq!(first["event_id"], request["event_id"]);
            assert_eq!(first["to"], "bob");
            assert!(first["duplicate"].is_null());
            let timeline = &first["timeline_id"];
            let joined = mesh.ok(
                "bob",
                &op,
                json!({"to":"carol","text":format!("{kind} second"),"timeline":timeline}),
            );
            assert_eq!(joined["timeline_id"], *timeline);
            let page = mesh.read("carol", timeline);
            assert_eq!(page["timeline"]["objective"], kind);
            let events = page["events"].as_array().unwrap();
            assert_eq!(events.len(), 3);
            for (event, author, to, order) in [
                (&events[1], "alice", "bob", "first"),
                (&events[2], "bob", "carol", "second"),
            ] {
                assert_eq!(event["kind"], stored);
                assert_eq!(event["author"], author);
                assert_eq!(event["to"], to);
                assert_eq!(event["text"], format!("{kind} {order}"));
                assert_eq!(event["assignee"].as_str(), (tasks == 1).then_some(to));
            }
            assert_eq!(events[1]["event_id"], first["event_id"]);
            assert_eq!(events[2]["event_id"], joined["event_id"]);

            let before = mesh.state();
            let repeat = mesh.ok("alice", &op, request.clone());
            assert_eq!(repeat["duplicate"], true);
            for key in ["id", "timeline_id", "event_id", "to"] {
                assert_eq!(repeat[key], first[key], "{kind} {key}");
            }
            assert_eq!(mesh.state(), before);
            let mut changed = request.clone();
            changed["text"] = json!("other");
            assert_eq!(mesh.fails("alice", &op, changed), CONFLICT);
            let other = if kind == "send" {
                "timeline-discuss"
            } else {
                "timeline-send"
            };
            assert_eq!(mesh.fails("alice", other, request), CONFLICT);
        }
        assert_eq!(mesh.links().len(), 6);

        let before = mesh.state();
        for (op, request) in [
            ("send", json!({"to":"bob","text":"t"})),
            ("discuss", json!({"to":"bob","text":"t"})),
            ("delegate", json!({"to":"bob","text":"t"})),
            ("broadcast", json!({"text":"t"})),
        ] {
            let sent = mesh.ok("alice", op, request);
            assert!(sent["timeline_id"].is_null() && sent["event_id"].is_null());
        }
        assert_eq!(mesh.state()[..6], before[..6]);
        assert_eq!(mesh.links().len(), 6);
    }

    #[test]
    fn a_session_joins_by_being_addressed() {
        let mesh = Mesh::new();
        let timeline = &mesh.open()["timeline_id"];
        for id in ["erin", "frank"] {
            mesh.db
                .query(&json!({"op":"register","id":id,"provider":"manual",
                    "workspace":mesh.dir.path(),"wake":"tmux","target":"%1"}))
                .unwrap();
        }
        for (n, (kind, who)) in [("send", "carol"), ("discuss", "dave"), ("delegate", "erin")]
            .into_iter()
            .enumerate()
        {
            let op = format!("timeline-{kind}");
            assert_eq!(
                mesh.fails(
                    "frank",
                    &op,
                    json!({"to":"bob","text":"t","timeline":timeline})
                ),
                UNKNOWN
            );
            let request = json!({"to":who,"text":"join us","timeline":timeline,"event_id":uuid()});
            let before = mesh.state();
            let sent = mesh.ok("bob", &op, request.clone());
            let grown: Vec<_> = (mesh.state().iter().zip(&before))
                .map(|(now, was)| now - was)
                .collect();
            let tasks = (kind == "delegate") as i64;
            assert_eq!(grown, [0, 1, 1, 0, 2, 2, tasks, 1], "{kind}");
            let page = mesh.read(who, timeline);
            let events = page["events"].as_array().unwrap();
            assert_eq!(events.len(), 2);
            let revision = (n + 2).to_string();
            assert_eq!(events[0]["kind"], "participant-added");
            assert_eq!(events[0]["author"], "bob");
            assert_eq!(events[0]["participant"], who);
            assert_ne!(events[0]["event_id"], sent["event_id"]);
            assert_eq!(events[1]["event_id"], sent["event_id"]);
            assert_eq!(events[1]["to"], who);
            for event in events {
                assert_eq!(event["membership_revision"], revision.as_str());
            }
            assert_eq!(page["timeline"]["membership_revision"], revision.as_str());
            let before = mesh.state();
            assert_eq!(mesh.ok("bob", &op, request)["duplicate"], true);
            assert_eq!(mesh.state(), before);
        }
        let jobs = mesh.db.jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["id"], "erin");

        let taken = mesh.ok(
            "alice",
            "timeline-note",
            json!({"timeline":timeline,"text":"mine"}),
        );
        assert_eq!(
            mesh.fails(
                "bob",
                "timeline-send",
                json!({"to":"frank","text":"t","timeline":timeline,
                    "event_id":taken["event_id"]})
            ),
            CONFLICT
        );

        mesh.ok(
            "alice",
            "timeline-remove",
            json!({"timeline":timeline,"to":"carol"}),
        );
        mesh.ok(
            "alice",
            "timeline-note",
            json!({"timeline":timeline,"text":"while out"}),
        );
        mesh.ok(
            "dave",
            "timeline-send",
            json!({"to":"carol","text":"back","timeline":timeline}),
        );
        let page = mesh.read("carol", timeline);
        assert!(!page.to_string().contains("while out"));
        assert!(!page.to_string().contains("participant-removed"));
        let kinds = mesh.kinds("carol", timeline);
        assert_eq!(kinds[kinds.len() - 2..], ["participant-added", "send"]);
        assert_eq!(
            page["timeline"]["participants"],
            json!(["@supervisor", "alice", "bob", "carol", "dave", "erin"])
        );
    }

    #[test]
    fn answers_in_a_recorded_thread_are_recorded() {
        let mesh = Mesh::new();
        let asked = mesh.ok(
            "alice",
            "timeline-send",
            json!({"to":"bob","text":"which port?","objective":"ship"}),
        );
        let timeline = &asked["timeline_id"];
        let reply = |agent: &str, op: &str, to: &Value, text: &str| {
            mesh.ok(agent, op, json!({"id":to["id"],"text":text}))
        };
        let answered = reply("bob", "reply", &asked, "8080");
        reply("alice", "reply", &answered, "thanks");
        let talk = mesh.ok(
            "alice",
            "timeline-discuss",
            json!({"to":"bob","text":"split?","timeline":timeline}),
        );
        let more = reply("bob", "follow-up", &talk, "how?");
        reply("alice", "reply", &more, "by file");
        let page = mesh.read(SUPERVISOR, timeline);
        let events = page["events"].as_array().unwrap();
        let expected = [
            ("send", "alice", "bob", "which port?", None),
            ("reply", "bob", "alice", "8080", Some(1)),
            ("reply", "alice", "bob", "thanks", Some(2)),
            ("discuss", "alice", "bob", "split?", None),
            ("discuss", "bob", "alice", "how?", Some(4)),
            ("reply", "alice", "bob", "by file", Some(5)),
        ];
        assert_eq!(events.len(), expected.len() + 1);
        for (event, (kind, author, to, text, parent)) in events[1..].iter().zip(expected) {
            assert_eq!(event["kind"], kind, "{text}");
            assert_eq!(event["author"], author, "{text}");
            assert_eq!(event["to"], to, "{text}");
            assert_eq!(event["text"], text);
            let parent = parent.map_or(Value::Null, |n: usize| events[n]["event_id"].clone());
            assert_eq!(event["reply_to"], parent, "{text}");
            assert!(event["task_id"].is_null() && event["assignee"].is_null());
        }
        assert_eq!(mesh.links().len(), 6);
        assert_eq!(mesh.state()[7], 6);

        let before = mesh.state();
        let private = mesh.ok("alice", "send", json!({"to":"bob","text":"psst"}));
        reply("bob", "reply", &private, "ok");
        let chat = mesh.ok("alice", "discuss", json!({"to":"bob","text":"aside"}));
        let aside = reply("bob", "follow-up", &chat, "go on");
        reply("alice", "reply", &aside, "done");
        assert_eq!(mesh.state()[..6], before[..6]);
        assert_eq!(mesh.links().len(), 6);

        mesh.ok(
            "alice",
            "timeline-add",
            json!({"timeline":timeline,"to":"carol"}),
        );
        let work = mesh.ok(
            "alice",
            "timeline-delegate",
            json!({"to":"bob","text":"build","timeline":timeline}),
        );
        for (op, id, reason) in [
            ("thread", &talk["id"], "unknown discussion"),
            ("replies", &asked["id"], "unknown sent message"),
            ("status", &work["id"], "not a participant"),
        ] {
            assert_eq!(mesh.fails("carol", op, json!({"id":id})), reason);
        }
    }

    #[test]
    fn an_answer_follows_the_audience_when_it_is_stored() {
        let mesh = Mesh::new();
        mesh.db
            .query(&json!({"op":"register","id":"erin","provider":"manual",
                "workspace":mesh.dir.path(),"wake":"tmux","target":"%1"}))
            .unwrap();
        let opened = mesh.ok(
            "alice",
            "timeline-send",
            json!({"to":"bob","text":"start","objective":"ship"}),
        );
        let timeline = &opened["timeline_id"];
        let within = |agent: &str, op: &str, to: &str, text: &str| {
            mesh.ok(agent, op, json!({"to":to,"text":text,"timeline":timeline}))
        };
        let reply = |agent: &str, op: &str, to: &Value, text: &str| {
            mesh.ok(agent, op, json!({"id":to["id"],"text":text}))
        };
        let remove = |who: &str| {
            mesh.ok(
                "alice",
                "timeline-remove",
                json!({"timeline":timeline,"to":who}),
            )
        };
        let last = || {
            let page = mesh.read("alice", timeline);
            let events = page["events"].as_array().unwrap();
            events[events.len() - 2..].to_vec()
        };

        let asked = within("alice", "timeline-send", "carol", "one");
        remove("carol");
        let late = reply("carol", "reply", &asked, "two");
        let read = json!({"timeline":timeline});
        assert_eq!(mesh.fails("carol", "timeline-read", read.clone()), UNKNOWN);
        assert_eq!(last()[1]["author"], "carol");
        assert_eq!(last()[1]["text"], "two");
        let back = reply("alice", "reply", &late, "three");
        reply("carol", "reply", &back, "four");
        let tail = last();
        assert_eq!(tail[1]["author"], "carol");
        assert_eq!(tail[1]["text"], "four");
        assert_eq!(tail[1]["reply_to"], tail[0]["event_id"]);

        let asked = within("bob", "timeline-send", "dave", "five");
        remove("bob");
        reply("dave", "reply", &asked, "six");
        let tail = last();
        assert_eq!(tail[1]["author"], "dave");
        assert_eq!(tail[1]["to"], "bob");
        assert_eq!(mesh.fails("bob", "timeline-read", read), UNKNOWN);
        let inbox = mesh.ok("bob", "inbox", json!({"peek":true}));
        let mail = inbox.as_array().unwrap().last().unwrap();
        assert_eq!(mail["text"], "six");
        assert_eq!(mail["timeline_id"], *timeline);

        let talk = within("alice", "timeline-discuss", "dave", "seven");
        mesh.ok(
            "alice",
            "timeline-add",
            json!({"timeline":timeline,"to":"erin"}),
        );
        reply("dave", "follow-up", &talk, "eight");
        let page = mesh.read("erin", timeline);
        let seen = page["events"].as_array().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[1]["kind"], "discuss");
        assert_eq!(seen[1]["reply_to"], talk["event_id"]);
        assert!(mesh.db.jobs().unwrap().is_empty());

        let talk = within("erin", "timeline-discuss", "dave", "nine");
        let mail = mesh.state()[7];
        reply("dave", "follow-up", &talk, "ten");
        assert_eq!(mesh.state()[7], mail + 1);
        let jobs = mesh.db.jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["id"], "erin");
    }

    #[test]
    fn a_question_and_a_discussion_are_recorded_with_their_text() {
        let mesh = Mesh::new();
        let timeline = &mesh.open()["timeline_id"];
        for (kind, text) in [("send", "which port?"), ("discuss", "split the work?")] {
            let message = uuid();
            let request = json!({"op":format!("timeline-{kind}"),"to":"bob","text":text,
                "timeline":timeline,"event_id":uuid()});
            let stored = Recorded::parse(&request)
                .unwrap()
                .record(&mesh.sql, "alice", "bob", kind, text, &message)
                .unwrap();
            let page = mesh.read("bob", timeline);
            let event = page["events"].as_array().unwrap().last().unwrap();
            assert_eq!(event["event_id"], stored["event_id"]);
            assert_eq!(event["kind"], kind);
            assert_eq!(event["author"], "alice");
            assert_eq!(event["to"], "bob");
            assert_eq!(event["text"], text);
            for absent in ["task_id", "assignee", "state", "brief"] {
                assert!(event[absent].is_null(), "{absent}");
            }
            assert!(
                mesh.links()
                    .contains(&(message, string(&stored, "event_id")))
            );
        }
        assert_eq!(mesh.links().len(), 3);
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
        let timeline = &mesh.open()["timeline_id"];
        for op in ["timeline-send", "timeline-discuss", "timeline-delegate"] {
            for (id, reason) in [
                ("remote", "a shared task requires a local session"),
                ("far", "outside workspace"),
                ("missing", "unknown agent missing"),
            ] {
                let direct = if (op, id) == ("timeline-discuss", "remote") {
                    "discussion requires a local session"
                } else {
                    reason
                };
                for (request, reason) in [
                    (
                        json!({"to":id,"text":"t","objective":"o","remote_scope":true}),
                        direct,
                    ),
                    (
                        json!({"to":id,"text":"t","timeline":timeline,"remote_scope":true}),
                        direct,
                    ),
                    (
                        json!({"to":"bob","audience":[id],"text":"t","objective":"o",
                            "remote_scope":true}),
                        reason,
                    ),
                ] {
                    assert_eq!(mesh.fails("alice", op, request), reason, "{op} {id}");
                }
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
        mesh.ok("bob", "inbox", json!({}));
        mesh.ok("bob", "reply", json!({"id":first["id"],"text":"done"}));
        let before = mesh.state();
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
        assert_eq!(mesh.state(), before);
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
    fn any_participant_adds_and_only_the_opener_removes() {
        let mesh = Mesh::new();
        let task = mesh.open();
        let timeline = &task["timeline_id"];
        let who = |to: &str| json!({"timeline":timeline,"to":to});
        for (agent, op, to) in [
            ("carol", "timeline-add", "carol"),
            ("carol", "timeline-add", "dave"),
            ("bob", "timeline-remove", "bob"),
            ("bob", "timeline-remove", "alice"),
            (SUPERVISOR, "timeline-remove", "bob"),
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
        assert_eq!(
            page["timeline"]["participants"],
            json!(["@supervisor", "alice", "bob"])
        );
        assert_eq!(page["timeline"]["membership_revision"], "3");
        assert_eq!(page["events"][4]["author"], "carol");
        assert_eq!(page["events"][5]["kind"], "outcome");
        assert_eq!(page["events"][5]["text"], "done");
        assert_eq!(page["events"][6]["participant"], "carol");
        assert_eq!(page["events"][6]["membership_revision"], "3");

        mesh.register("erin");
        mesh.ok("bob", "timeline-add", who("dave"));
        mesh.ok(SUPERVISOR, "timeline-add", who("erin"));
        let added = &mesh.read("erin", timeline)["events"][0];
        assert_eq!(added["kind"], "participant-added");
        assert_eq!(added["author"], SUPERVISOR);
        let sent = json!({"timeline":timeline,"to":"alice","text":"here","event_id":uuid()});
        mesh.ok("dave", "timeline-send", sent.clone());
        for agent in ["bob", "dave", SUPERVISOR] {
            assert_eq!(
                mesh.fails(agent, "timeline-remove", who("dave")),
                "only the opener of the task can remove a participant"
            );
        }
        mesh.ok("alice", "timeline-remove", who("dave"));
        for request in [sent, who("erin")] {
            assert_eq!(mesh.fails("dave", "timeline-send", request), UNKNOWN);
        }
        assert_eq!(mesh.fails("dave", "timeline-add", who("carol")), UNKNOWN);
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
            mesh.ok(id, "timeline-list", json!({}))["timelines"]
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
        let question = "SEARCH q USING INDEX sqlite_autoindex_questions_1 (id=?)";
        assert!(page.contains(question), "{page}");
        let open = plan(OPEN_ASSIGNMENT);
        assert!(!open.contains("(timeline_id=?)"), "{open}");
        assert!(!open.contains("SCAN t"), "{open}");
        let list = plan(PARTICIPATING);
        assert!(!list.contains("SCAN"), "{list}");
        let work = plan(WORK);
        for (table, lookup) in [
            ("e", "USING"),
            ("m", "EXISTS USING"),
            ("t", "USING"),
            ("tasks", "USING"),
        ] {
            assert!(!work.contains(&format!("SCAN {table}\n")), "{work}");
            assert!(work.contains(&format!("SEARCH {table} {lookup}")), "{work}");
        }
        assert!(!work.contains("LEFT-JOIN"), "{work}");
        for search in [
            "SEARCH e USING PRIMARY KEY (timeline_id=? AND origin_id=? AND origin_seq<?)",
            "SEARCH t USING INDEX timeline_event_id (timeline_id=? AND event_id=?)",
        ] {
            assert!(work.contains(search), "{work}");
        }
    }

    #[test]
    fn the_work_list_reads_a_growing_history_in_linear_steps() {
        let mesh = Mesh::new();
        let first = mesh.open();
        let timeline = string(&first, "timeline_id");
        let review = |decision: &str, reviewed: Value| {
            mesh.ok(
                SUPERVISOR,
                "timeline-review",
                json!({"timeline":timeline,"text":"ok","decision":decision,"reviewed":reviewed}),
            );
        };
        let outcome = |task: &Value| {
            mesh.ok(
                "bob",
                "timeline-note",
                json!({"timeline":timeline,"assignment":task["id"],"text":"done"}),
            )["event_id"]
                .clone()
        };
        let mut steps = Vec::new();
        // Every size doubles: the assignments answered and accepted, answered and sent back,
        // answered and unreviewed, and unanswered and accepted 64 at a time, and on the first
        // assignment the outcomes and the reviews of both decisions. A loop over any of them per
        // assignment, outcome or review then costs four times as much. The steps are VM steps,
        // so work inside one function call is not counted.
        for round in 1..=2 {
            let mut unanswered = Vec::new();
            for n in 0..256 {
                let task = mesh.ok(
                    "alice",
                    "timeline-delegate",
                    json!({"to":"bob","text":format!("job {n}"),"timeline":timeline}),
                );
                match n % 4 {
                    0 => review("accepted", json!([outcome(&task)])),
                    1 => {
                        outcome(&task);
                        review("changes-requested", json!([task["event_id"]]));
                    }
                    2 => unanswered.push(task["event_id"].clone()),
                    _ => {
                        outcome(&task);
                    }
                }
                review(
                    ["accepted", "changes-requested"][n % 2],
                    json!([first["event_id"]]),
                );
                outcome(&first);
            }
            review("accepted", json!(unanswered));
            let unresolved = 1 + 128 * round;
            let mut query = mesh.sql.prepare(WORK).unwrap();
            let list: String = query
                .query_row(
                    params![timeline, SUPERVISOR, i64::MAX, 100, unresolved - 100],
                    |row| row.get(0),
                )
                .unwrap();
            let list: Value = serde_json::from_str(&list).unwrap();
            assert_eq!(
                list["counts"],
                json!({"assignments":1 + 256 * round,"unresolved":unresolved})
            );
            let oldest = &list["assignments"][99];
            assert_eq!(oldest["task_id"], first["id"]);
            assert_eq!(oldest["outcome_count"], 256 * round);
            steps.push(query.get_status(rusqlite::StatementStatus::VmStep));
        }
        assert!(steps[1] * 10 < steps[0] * 22, "{steps:?}");
    }

    #[test]
    fn the_work_list_is_bounded_and_summarized() {
        let mesh = Mesh::new();
        let first = mesh.open();
        let timeline = &first["timeline_id"];
        for n in 1..101 {
            mesh.ok(
                "alice",
                "timeline-delegate",
                json!({"to":"bob","text":format!("\n job {n}\r\nin detail"),"timeline":timeline}),
            );
        }
        let wide = "語".repeat(200);
        let long = format!("{}\nrest", "x".repeat(161));
        for text in [
            "zero",
            "one",
            "line one\nline two\nline three",
            "crlf line\r\nnext",
            &wide,
            &long,
            "\n\r\n \t\n  starts late \nmore",
        ] {
            mesh.ok(
                "bob",
                "timeline-note",
                json!({"timeline":timeline,"text":text,"assignment":first["id"]}),
            );
        }
        let list = mesh.ok(SUPERVISOR, "timeline-work", json!({"timeline":timeline}));
        let shown = list["assignments"].as_array().unwrap();
        assert_eq!(shown.len(), 100);
        assert_eq!(list["counts"], json!({"assignments":101,"unresolved":101}));
        assert!(list["next"].is_string());
        let briefs: Vec<_> = shown.iter().map(|a| string(a, "brief")).collect();
        let expected: Vec<_> = (2..101).rev().map(|n| format!("job {n}")).collect();
        assert_eq!(briefs[..99], expected);
        let rest = mesh.ok(
            SUPERVISOR,
            "timeline-work",
            json!({"timeline":timeline,"page":list["next"]}),
        );
        assert!(rest["next"].is_null());
        let [last] = &rest["assignments"].as_array().unwrap()[..] else {
            panic!("{rest}");
        };
        assert_eq!(last["brief"], "write tests");
        assert_eq!(last["outcome_count"], 7);
        let summaries: Vec<_> = (last["outcomes"].as_array().unwrap().iter())
            .map(|o| string(o, "summary"))
            .collect();
        assert_eq!(
            summaries,
            [
                "starts late ",
                &"x".repeat(160),
                &"語".repeat(160),
                "crlf line",
                "line one"
            ]
        );
        assert!(!list.to_string().contains("in detail") && !rest.to_string().contains("rest"));
    }

    #[test]
    fn the_work_list_pages_over_one_snapshot() {
        let mesh = Mesh::new();
        let first = mesh.open();
        let timeline = &first["timeline_id"];
        let change =
            |op: &str, who: &str| mesh.ok("alice", op, json!({"timeline":timeline,"to":who}));
        change("timeline-add", "carol");
        let mut tasks = vec![first.clone()];
        tasks.extend((1..101).map(|n| {
            mesh.ok(
                "alice",
                "timeline-delegate",
                json!({"to":"bob","text":format!("job {n}"),"timeline":timeline}),
            )
        }));
        let accept = |reviewed: &[usize]| {
            let reviewed: Vec<_> = reviewed.iter().map(|n| &tasks[*n]["event_id"]).collect();
            mesh.ok(
                SUPERVISOR,
                "timeline-review",
                json!({"timeline":timeline,"text":"ok","decision":"accepted","reviewed":reviewed}),
            )
        };
        let accepted = [90, 50, 10];
        accept(&accepted);
        let page = |agent: &str, limit: Value, token: &Value| {
            mesh.ask(
                agent,
                "timeline-work",
                json!({"timeline":timeline,"limit":limit,"page":token}),
            )
        };
        let item = |list: &[Value], n: usize| {
            let found = list.iter().find(|a| a["task_id"] == tasks[n]["id"]);
            found.cloned().unwrap()
        };
        let follow = |limit: Value, between: &dyn Fn()| {
            let first = page("alice", limit.clone(), &Value::Null).unwrap();
            between();
            let mut all = first["assignments"].as_array().unwrap().clone();
            let mut sizes = vec![all.len()];
            let mut next = first["next"].clone();
            while !next.is_null() {
                let more = page("alice", limit.clone(), &next).unwrap();
                assert_eq!(more["counts"], first["counts"]);
                let items = more["assignments"].as_array().unwrap();
                sizes.push(items.len());
                all.extend(items.iter().cloned());
                assert!(all.len() <= tasks.len());
                next = more["next"].clone();
            }
            (all, sizes, first)
        };

        let (all, sizes, first_page) = follow(json!(40), &|| {
            mesh.ok(
                "bob",
                "timeline-note",
                json!({"timeline":timeline,"text":"more","assignment":tasks[10]["id"]}),
            );
            accept(&[1]);
            mesh.ok("bob", "reply", json!({"id":tasks[0]["id"],"text":"done"}));
        });
        let token = &first_page["next"];
        assert_eq!(sizes, [40, 40, 21]);
        assert_eq!(
            first_page["counts"],
            json!({"assignments":101,"unresolved":98})
        );
        let listed: Vec<_> = all.iter().map(|a| a["task_id"].clone()).collect();
        let expected: Vec<_> = (0..101)
            .rev()
            .filter(|n| !accepted.contains(n))
            .chain(accepted)
            .map(|n| tasks[n]["id"].clone())
            .collect();
        assert_eq!(listed, expected);
        let marks: Vec<_> = all.iter().map(|a| a["unresolved"] == true).collect();
        assert_eq!(marks.iter().rposition(|mark| *mark), Some(97));
        assert_eq!(item(&all, 10)["outcome_count"], 0);
        assert!(item(&all, 1)["review"].is_null());
        let done = item(&all, 0);
        assert_eq!(done["state"], "completed");
        assert_eq!(done["outcome_count"], 0);
        assert_eq!(done["unresolved"], true);

        let (current, sizes, whole) = follow(Value::Null, &|| ());
        assert_eq!(sizes, [100, 1]);
        assert_eq!(whole["counts"], json!({"assignments":101,"unresolved":98}));
        assert_eq!(item(&current, 10)["unresolved"], true);
        assert_eq!(item(&current, 10)["outcome_count"], 1);
        assert_eq!(item(&current, 1)["unresolved"], false);
        assert_eq!(item(&current, 0)["outcome_count"], 1);

        let other = &mesh.open()["timeline_id"];
        let offer = |agent: &str, op: &str, timeline: &Value, limit: i64| {
            mesh.ask(
                agent,
                op,
                json!({"timeline":timeline,"limit":limit,"page":token}),
            )
        };
        assert!(offer("alice", "timeline-work", timeline, 40).is_ok());
        for (agent, op, task, limit) in [
            ("alice", "timeline-work", timeline, 41),
            ("bob", "timeline-work", timeline, 40),
            (SUPERVISOR, "timeline-work", timeline, 40),
            ("alice", "timeline-work", other, 40),
            ("alice", "timeline-read", timeline, 40),
            ("alice", "timeline-list", timeline, 40),
        ] {
            assert!(
                offer(agent, op, task, limit).is_err(),
                "{agent} {op} {limit}"
            );
        }
        let read = mesh.ok(
            "alice",
            "timeline-read",
            json!({"timeline":timeline,"limit":40}),
        );
        for bad in [
            read["next"].clone(),
            json!(""),
            json!("v1.40"),
            json!("v1.40.99.0000000000000000"),
            json!("v2.3.8.x"),
        ] {
            assert!(page("alice", json!(40), &bad).is_err(), "{bad}");
        }
        for limit in [0, 101] {
            assert!(page("alice", json!(limit), &Value::Null).is_err());
        }
        let held = page("carol", json!(40), &Value::Null).unwrap()["next"].clone();
        assert!(page("carol", json!(40), &held).is_ok());
        change("timeline-remove", "carol");
        change("timeline-add", "carol");
        assert!(page("carol", json!(40), &held).is_err());
        // A token of read sealed before the helper existed must still open.
        assert_eq!(
            seal(&json!(["t", "alice", 3, 1]), &[3, 8]),
            "v1.3.8.93db75f3566ced88"
        );
    }

    #[test]
    fn the_task_list_pages_newest_first() {
        let mesh = Mesh::new();
        let mut ids: Vec<_> = (0..101)
            .map(|_| mesh.open()["timeline_id"].clone())
            .collect();
        ids.reverse();
        let page = |agent: &str, limit: Value, token: &Value| {
            mesh.ask(agent, "timeline-list", json!({"limit":limit,"page":token}))
        };
        let mut token = Value::Null;
        for reader in ["bob", SUPERVISOR] {
            let first = page(reader, json!(40), &Value::Null).unwrap();
            token = first["next"].clone();
            let late = mesh.open()["timeline_id"].clone();
            let mut listed = first["timelines"].as_array().unwrap().clone();
            let mut next = token.clone();
            while !next.is_null() {
                let more = page(reader, json!(40), &next).unwrap();
                let tasks = more["timelines"].as_array().unwrap();
                assert!(tasks.len() == 40 || more["next"].is_null(), "{more}");
                listed.extend(tasks.iter().cloned());
                assert!(listed.len() <= ids.len(), "{reader}");
                next = more["next"].clone();
            }
            let listed: Vec<_> = listed.iter().map(|t| t["id"].clone()).collect();
            assert_eq!(listed, ids, "{reader}");
            ids.insert(0, late);
        }
        let whole = page("alice", Value::Null, &Value::Null).unwrap();
        assert_eq!(whole["timelines"].as_array().unwrap().len(), 100);
        let rest = page("alice", Value::Null, &whole["next"]).unwrap();
        assert_eq!(rest["timelines"].as_array().unwrap().len(), 3);
        assert!(rest["next"].is_null());

        assert!(page(SUPERVISOR, json!(40), &token).is_ok());
        assert!(page(SUPERVISOR, json!(41), &token).is_err());
        assert!(page("bob", json!(40), &token).is_err());
        for op in ["timeline-work", "timeline-read"] {
            let request = json!({"timeline":ids[0],"limit":40,"page":token});
            assert!(mesh.ask(SUPERVISOR, op, request).is_err(), "{op}");
        }
        for bad in [
            "",
            "v1.5",
            "v1.5.0000000000000000",
            "v1.5.8.0000000000000000",
        ] {
            assert!(page("alice", json!(40), &json!(bad)).is_err(), "{bad}");
        }
        for limit in [0, 101] {
            assert!(page("alice", json!(limit), &Value::Null).is_err());
        }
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

    #[test]
    fn a_question_event_links_to_its_parent_without_a_task() {
        let mesh = Mesh::new();
        let opened = mesh.open();
        let timeline = string(&opened, "timeline_id");
        let assigned = string(&opened, "event_id");
        let found = assignment(&mesh.sql, &string(&opened, "id")).unwrap();
        assert_eq!(found, Some((timeline.clone(), assigned.clone())));
        assert_eq!(assignment(&mesh.sql, &timeline).unwrap(), None);
        let work = || mesh.ok("alice", "timeline-work", json!({"timeline":timeline}));
        let before = (work(), mesh.links());

        let (question, answered) = (uuid(), uuid());
        let asked = json!({"text":"which port?","to":"alice"});
        question_event(
            &mesh.sql, &timeline, "question", &question, "bob", &assigned, asked,
        )
        .unwrap();
        // dave is outside the audience: a step is recorded for whoever stored it.
        let told = json!({"text":"8080","to":"bob","reply_id":"reply-1"});
        question_event(
            &mesh.sql,
            &timeline,
            "question-answered",
            &answered,
            "dave",
            &question,
            told,
        )
        .unwrap();
        link(&mesh.sql, "reply-1", &timeline, &answered).unwrap();

        let events = mesh.read("alice", &json!(timeline))["events"].clone();
        let [.., asked, told] = events.as_array().unwrap().as_slice() else {
            panic!("{events}");
        };
        assert_eq!(asked["kind"], "question");
        assert_eq!(asked["event_id"], question);
        assert_eq!(asked["author"], "bob");
        assert_eq!(asked["reply_to"], assigned);
        assert_eq!(asked["text"], "which port?");
        assert_eq!(asked["to"], "alice");
        assert_eq!(told["kind"], "question-answered");
        assert_eq!(told["author"], "dave");
        assert_eq!(told["reply_to"], question);
        assert_eq!(told["reply_id"], "reply-1");
        for event in [asked, told] {
            assert!(event["task_id"].is_null() && event["assignee"].is_null());
        }
        let mut links = before.1;
        links.push(("reply-1".into(), answered.clone()));
        links.sort();
        assert_eq!(mesh.links(), links);
        assert_eq!(work(), before.0);

        let again = question_event(
            &mesh.sql,
            &timeline,
            "question",
            &question,
            "carol",
            &assigned,
            json!({}),
        );
        assert_eq!(again.unwrap_err().to_string(), CONFLICT);
        assert_eq!(
            reader(&mesh.sql, &json!({"supervisor":true})).unwrap(),
            SUPERVISOR
        );
        assert_eq!(reader(&mesh.sql, &json!({"agent":"bob"})).unwrap(), "bob");
        assert!(reader(&mesh.sql, &json!({"agent":"nobody"})).is_err());
        assert!(reader(&mesh.sql, &json!({})).is_err());
    }
}
