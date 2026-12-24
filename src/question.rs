use crate::{
    store::{check_text, field, mailbox, message, one, receipt, rows, uuid},
    timeline,
};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

const QUESTION: &str = "SELECT json_object('id',q.id,'task_id',q.task_id,
        'timeline_id',q.timeline_id,'asker',q.asker,'respondent',q.respondent,'requester',t.src,
        'text',q.body,'state',q.state,'reply_id',q.reply_id,'created',q.created)
     FROM questions q JOIN tasks t ON t.id=q.task_id";

const UNKNOWN: &str = "unknown question";

fn stored(c: &Connection, id: &str) -> Result<Value> {
    one(c, &format!("{QUESTION} WHERE q.id=?"), [id])
}

fn duplicate(c: &Connection, id: &str) -> Result<Value> {
    let mut original = stored(c, id)?;
    original["duplicate"] = json!(true);
    Ok(original)
}

// A question the caller may not act on reads like one that does not exist.
fn own(c: &Connection, id: &str, role: &str, me: &str) -> Result<(String, Value)> {
    let id = timeline::event_id(id).ok().context(UNKNOWN)?;
    let found = rows(c, &format!("{QUESTION} WHERE q.id=?"), [&id])?.pop();
    let question = found.filter(|q| q[role] == me).context(UNKNOWN)?;
    Ok((id, question))
}

// A question counts as open only while its assignment is working, also for a row that an
// earlier daemon left open on an ended assignment.
pub fn open_for(c: &Connection, task: &str) -> Result<Vec<Value>> {
    let newest = format!(
        "{QUESTION} WHERE q.task_id=? AND q.state='open' AND t.state='working'
         ORDER BY q.rowid DESC LIMIT 100"
    );
    rows(c, &newest, [task])
}

pub fn ask(c: &Connection, me: &str, own: &Value, r: &Value) -> Result<Value> {
    let id = timeline::event_id(field(r, "event_id")?)?;
    ensure!(
        own["runtime"].is_null(),
        "a managed agent cannot ask a question"
    );
    let fingerprint = timeline::digest(&json!([r["assignment"], r["respondent"], r["text"]]));
    // An answered retry must not depend on what the assignment or the question is now.
    if let Some((asker, first)) = c
        .query_row(
            "SELECT asker,fingerprint FROM questions WHERE id=?",
            [&id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()?
    {
        ensure!(asker == me && first == fingerprint, timeline::CONFLICT);
        return duplicate(c, &id);
    }
    // The question ID becomes a message ID and, inside a shared task, an event ID.
    let used: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM messages WHERE id=?1)
         OR EXISTS(SELECT 1 FROM timeline_events WHERE author_id=?2 AND event_id=?1)",
        [id.as_str(), me],
        |row| row.get(0),
    )?;
    ensure!(!used, timeline::CONFLICT);
    let task = field(r, "assignment")?;
    let text = field(r, "text")?;
    check_text(text)?;
    let (requester, working): (String, bool) = c
        .query_row(
            "SELECT src,route='local' AND state='working' FROM tasks WHERE id=? AND dst=?",
            [task, me],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .context("no such assignment for this session")?;
    ensure!(working, "a question needs a working local assignment");
    let shared = timeline::assignment(c, task)?;
    let respondent = match &r["respondent"] {
        Value::Null => requester,
        _ => {
            let named = field(r, "respondent")?;
            let participant = match &shared {
                Some((timeline, _)) => timeline::member(c, timeline, named)?.is_some(),
                None => false,
            };
            ensure!(
                named == requester || participant,
                "the respondent must be the requester or a participant of the shared task"
            );
            named.to_owned()
        }
    };
    ensure!(respondent != me, "cannot ask yourself");
    // The workspace rule is not applied: an assignee reached with --repo works in another
    // checkout and must still reach its requester.
    // The supervisor has no agents row and no mailbox, so it gets no mail and no wake.
    let dst = if respondent == timeline::SUPERVISOR {
        None
    } else {
        let dst = mailbox(c, &respondent)?;
        ensure!(
            dst["provider"] != "remote",
            "a question requires a local session"
        );
        ensure!(
            dst["runtime"].is_null(),
            "a managed agent cannot answer a question"
        );
        Some(dst)
    };
    let timeline = shared.as_ref().map(|(timeline, _)| timeline);
    c.execute(
        "INSERT INTO questions(id,task_id,timeline_id,asker,respondent,body,fingerprint)
         VALUES(?,?,?,?,?,?,?)",
        params![id, task, timeline, me, respondent, text, fingerprint],
    )?;
    if dst.is_some() {
        message(c, &id, me, &respondent, "question", text, None)?;
    }
    if let Some((timeline, assignment)) = &shared {
        let payload = json!({"text":text,"to":respondent});
        timeline::question_event(c, timeline, "question", &id, me, assignment, payload)?;
    }
    let question = stored(c, &id)?;
    Ok(match &dst {
        Some(dst) => receipt(question, dst),
        None => question,
    })
}

pub fn answer(c: &Connection, me: &str, id: &str, text: &str) -> Result<Value> {
    let (id, question) = own(c, id, "respondent", me)?;
    // An answered retry must not depend on what the assignment is now.
    if let Some(reply) = question["reply_id"].as_str() {
        let same: bool = c.query_row(
            "SELECT body=? FROM messages WHERE id=?",
            [text, reply],
            |row| row.get(0),
        )?;
        ensure!(same, "question already answered");
        return duplicate(c, &id);
    }
    let reply = uuid();
    // One statement decides between this answer, another answer, a withdrawal and the end of
    // the assignment.
    let accepted = c.execute(
        "UPDATE questions SET state='answered',reply_id=?1 WHERE id=?2 AND state='open'
         AND EXISTS(SELECT 1 FROM tasks t WHERE t.id=questions.task_id
             AND t.route='local' AND t.state='working')",
        [&reply, &id],
    )?;
    if accepted != 1 {
        let state = field(&question, "state")?;
        ensure!(state != "open", "the assignment of this question has ended");
        bail!("question is {state}");
    }
    c.execute("UPDATE messages SET seen=1,pending=0 WHERE id=?", [&id])?;
    let asker = field(&question, "asker")?;
    message(c, &reply, me, asker, "reply", text, Some(&id))?;
    if let Some(timeline) = question["timeline_id"].as_str() {
        let event = uuid();
        let payload = json!({"text":text,"to":asker,"reply_id":reply});
        timeline::question_event(c, timeline, "question-answered", &event, me, &id, payload)?;
        timeline::link(c, &reply, timeline, &event)?;
    }
    stored(c, &id)
}

pub fn withdraw(c: &Connection, me: &str, id: &str) -> Result<Value> {
    let (id, question) = own(c, id, "asker", me)?;
    let state = field(&question, "state")?;
    if state == "withdrawn" {
        return duplicate(c, &id);
    }
    let changed = c.execute(
        "UPDATE questions SET state='withdrawn' WHERE id=? AND asker=? AND state='open'",
        [id.as_str(), me],
    )?;
    ensure!(changed == 1, "question is {state}");
    c.execute("UPDATE messages SET seen=1,pending=0 WHERE id=?", [&id])?;
    if let Some(timeline) = question["timeline_id"].as_str() {
        let (kind, event) = ("question-withdrawn", uuid());
        timeline::question_event(c, timeline, kind, &event, me, &id, json!({}))?;
    }
    stored(c, &id)
}

// Runs in the transaction that ends the task. No event is stored, as a cancellation stores none.
pub fn close(c: &Connection, task: &str) -> Result<()> {
    c.execute(
        "UPDATE messages SET seen=1,pending=0
         WHERE id IN (SELECT id FROM questions WHERE task_id=? AND state='open')",
        [task],
    )?;
    c.execute(
        "UPDATE questions SET state='closed' WHERE task_id=? AND state='open'",
        [task],
    )?;
    Ok(())
}

// These requests return before the caller prelude of Store::execute, so they renew no presence
// and consume no mail. Keep them to SELECT.
pub fn passive(c: &Connection, op: &str, r: &Value) -> Result<Option<Value>> {
    if !matches!(op, "question-show" | "question-list") {
        return Ok(None);
    }
    let me = timeline::reader(c, r)?;
    if op == "question-list" {
        return list(c, me, r).map(Some);
    }
    let id = timeline::event_id(field(r, "id")?).ok().context(UNKNOWN)?;
    let shown = format!("{QUESTION} WHERE q.id=?1 AND ?2 IN (q.asker,q.respondent,t.src)");
    let question = rows(c, &shown, [id.as_str(), me])?.pop();
    question.context(UNKNOWN).map(Some)
}

// Each branch walks one index newest first and stops at the limit, so a page reads no
// question of another reader or assignment. A question has one asker and another respondent,
// so the branches of a reader share no row.
fn page(columns: &[&str]) -> String {
    let branch = |column: &&str| {
        format!(
            "SELECT * FROM (SELECT q.rowid FROM questions q JOIN tasks t ON t.id=q.task_id
             WHERE q.{column}=?2 AND q.rowid<?1
             AND (NOT ?3 OR (q.state='open' AND t.state='working'))
             ORDER BY q.rowid DESC LIMIT ?4)"
        )
    };
    let branches: Vec<_> = columns.iter().map(branch).collect();
    format!(
        "{QUESTION} WHERE q.rowid IN ({}) ORDER BY q.rowid DESC LIMIT ?4",
        branches.join(" UNION ALL ")
    )
}

// No snapshot is needed: a question is never deleted, so one asked later has a higher row ID
// than every question of the first page. The open filter reads the state as it is now.
fn list(c: &Connection, me: &str, r: &Value) -> Result<Value> {
    let limit = timeline::limit(r, 100)?;
    let assignment = match &r["assignment"] {
        Value::Null => None,
        _ => Some(field(r, "assignment")?),
    };
    if let Some(task) = assignment {
        let party: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND ?2 IN (src,dst))",
            [task, me],
            |row| row.get(0),
        )?;
        ensure!(party, "unknown assignment");
    }
    let open = r["open"] == true;
    let scope = json!(["question-list", me, limit, assignment, open]);
    let before = match r["page"].as_str() {
        None => i64::MAX,
        Some(page) => {
            let [before] = timeline::unseal(page, &scope)
                .context("page token does not match this reader, limit or filter")?;
            before
        }
    };
    let (columns, key): (&[&str], &str) = match assignment {
        Some(task) => (&["task_id"], task),
        None => (&["asker", "respondent"], me),
    };
    let mut questions = rows(c, &page(columns), params![before, key, open, limit + 1])?;
    let more = questions.len() as i64 > limit;
    questions.truncate(limit as usize);
    let next = match questions.last() {
        Some(last) if more => {
            let row: i64 = c.query_row(
                "SELECT rowid FROM questions WHERE id=?",
                [field(last, "id")?],
                |row| row.get(0),
            )?;
            Some(timeline::seal(&scope, &[row]))
        }
        _ => None,
    };
    Ok(json!({"questions":questions,"next":next}))
}

#[cfg(test)]
mod tests {
    use crate::store::{RemoteOutcome, Store, uuid};
    use anyhow::Result;
    use rusqlite::Connection;
    use serde_json::{Value, json};
    use tempfile::TempDir;

    fn string(value: &Value, key: &str) -> String {
        value[key].as_str().unwrap().to_owned()
    }

    // alice works in one directory and bob, carol and dave in another, each as a joined session,
    // so the workspace rule would refuse a request between the two directories.
    struct Mesh {
        home: TempDir,
        near: TempDir,
        far: TempDir,
        db: Store,
        sql: Connection,
    }

    impl Mesh {
        fn new() -> Self {
            let home = tempfile::tempdir().unwrap();
            let db = Store::open(home.path()).unwrap();
            let sql = Connection::open(home.path().join("mesh.sqlite3")).unwrap();
            let mesh = Self {
                home,
                near: tempfile::tempdir().unwrap(),
                far: tempfile::tempdir().unwrap(),
                db,
                sql,
            };
            mesh.join("alice", &mesh.near, "tmux");
            for id in ["bob", "carol", "dave"] {
                mesh.join(id, &mesh.far, "none");
            }
            mesh
        }

        fn join(&self, id: &str, dir: &TempDir, wake: &str) {
            self.db
                .query(&json!({"op":"join","id":id,"session":id,"provider":"agy",
                    "workspace":dir.path(),"wake":wake,"target":"%1"}))
                .unwrap();
        }

        fn ask(&self, agent: &str, op: &str, mut request: Value) -> Result<Value> {
            request["op"] = json!(op);
            if agent == crate::timeline::SUPERVISOR {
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

        // Every rejected request must leave each table exactly as it was.
        fn fails(&self, agent: &str, op: &str, request: Value) -> String {
            let before = self.state();
            let error = self.ask(agent, op, request).unwrap_err().to_string();
            assert_eq!(self.state(), before, "{agent} {op}");
            error
        }

        // alice delegates to bob in the other directory, and bob reads its inbox.
        fn assign(&self, shared: bool) -> Value {
            let task = self.delegate("bob", shared);
            self.ok("bob", "inbox", json!({}));
            task
        }

        fn delegate(&self, to: &str, shared: bool) -> Value {
            let mut request = json!({"to":to,"text":"build it","local_scope":true});
            if shared {
                request["objective"] = json!("ship it");
                request["audience"] = json!(["carol"]);
            }
            let op = if shared {
                "timeline-delegate"
            } else {
                "delegate"
            };
            self.ok("alice", op, request)
        }

        // An open question on a task no public operation lets a session ask about.
        fn seed(&self, task: &str) -> String {
            let id = uuid();
            self.sql
                .execute(
                    "INSERT INTO questions(id,task_id,asker,respondent,body,fingerprint)
                     VALUES(?,?,'bob','alice','seeded','f')",
                    [&id, task],
                )
                .unwrap();
            id
        }

        fn stored(&self, question: &str) -> String {
            self.sql
                .query_row(
                    "SELECT state FROM questions WHERE id=?",
                    [question],
                    |row| row.get(0),
                )
                .unwrap()
        }

        fn set(&self, sql: &str) {
            assert_eq!(self.sql.execute(sql, []).unwrap(), 1, "{sql}");
        }

        // The request carries no local_scope, so the workspace rule would refuse it.
        fn question(&self, task: &Value, mut request: Value) -> Value {
            request["assignment"] = task["id"].clone();
            self.ok("bob", "question-ask", request)
        }

        fn answer(&self, agent: &str, question: &Value, text: &str) -> Result<Value> {
            let request = json!({"id":question["id"],"text":text});
            self.ask(agent, "question-answer", request)
        }

        fn refused(&self, agent: &str, question: &Value, text: &str) -> String {
            let request = json!({"id":question["id"],"text":text});
            self.fails(agent, "question-answer", request)
        }

        fn open(&self, task: &Value) -> Value {
            let status = self.ok("alice", "status", json!({"id":task["id"]}));
            status.get("questions").cloned().unwrap_or(json!([]))
        }

        fn waking(&self) -> Vec<String> {
            let jobs = self.db.jobs().unwrap();
            jobs.iter().map(|job| string(job, "id")).collect()
        }

        fn inbox(&self, agent: &str) -> Vec<Value> {
            let inbox = self.ok(agent, "inbox", json!({"peek":true}));
            inbox.as_array().unwrap().clone()
        }

        fn events(&self, timeline: &Value) -> Vec<Value> {
            let read = self.ok("alice", "timeline-read", json!({"timeline":timeline}));
            read["events"].as_array().unwrap().clone()
        }

        fn task_state(&self, task: &Value) -> String {
            string(&self.ok("bob", "status", json!({"id":task["id"]})), "state")
        }

        fn count(&self, of: &str) -> i64 {
            self.sql
                .query_row(&format!("SELECT {of}"), [], |row| row.get(0))
                .unwrap()
        }

        fn state(&self) -> Vec<i64> {
            [
                "count(*) FROM questions",
                "count(*) FROM questions WHERE state='open'",
                "count(reply_id) FROM questions",
                "count(*) FROM messages",
                "coalesce(sum(seen),0) FROM messages",
                "coalesce(sum(pending),0) FROM messages",
                "count(*) FROM tasks",
                "count(*) FROM tasks WHERE state='working'",
                "count(*) FROM timeline_events",
                "count(*) FROM timeline_messages",
                "count(*) FROM timeline_members",
            ]
            .map(|of| self.count(of))
            .to_vec()
        }
    }

    #[test]
    fn a_home_from_before_questions_gains_the_table_on_reopening() {
        let mesh = Mesh::new();
        mesh.assign(true);
        let Mesh { home, db, sql, .. } = mesh;
        drop(db);
        sql.execute_batch("DROP TABLE questions").unwrap();
        let stored = |sql: &Connection| {
            ["messages", "tasks", "timeline_events", "timeline_members"].map(|table| {
                sql.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap()
            })
        };
        let before = stored(&sql);
        assert_eq!(before, [1, 1, 2, 4]);

        let db = Store::open(home.path()).unwrap();
        assert_eq!(stored(&sql), before);
        let questions: i64 = sql
            .query_row("SELECT count(*) FROM questions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(questions, 0);
        let listed = db.query(&json!({"op":"tasks","agent":"bob"})).unwrap();
        assert_eq!(listed[0]["state"], "working");
    }

    #[test]
    fn an_assignment_holds_several_open_questions() {
        let mesh = Mesh::new();
        let task = mesh.assign(false);
        for _ in 0..2 {
            mesh.sql
                .execute(
                    "INSERT INTO questions(id,task_id,asker,respondent,body,fingerprint)
                     VALUES(?,?,'bob','alice','which port?','f')",
                    [uuid(), task["id"].as_str().unwrap().to_owned()],
                )
                .unwrap();
        }
        assert_eq!(mesh.state()[..2], [2, 2]);
        let unknown = mesh.sql.execute("UPDATE questions SET state='lost'", []);
        assert!(unknown.is_err());
    }

    #[test]
    fn the_assignee_asks_its_requester_in_another_directory() {
        let mesh = Mesh::new();
        let task = mesh.assign(false);
        let id = uuid();
        let first = mesh.question(&task, json!({"text":"which port?","event_id":id}));
        assert_eq!(
            first,
            json!({"id":id,"task_id":task["id"],"timeline_id":null,"asker":"bob",
                "respondent":"alice","requester":"alice","text":"which port?","state":"open",
                "reply_id":null,"created":first["created"]})
        );
        assert!(first["created"].is_i64());
        assert_eq!(mesh.task_state(&task), "working");
        let [mail] = mesh.inbox("alice").try_into().unwrap();
        assert_eq!(mail["id"], id);
        assert_eq!(mail["kind"], "question");
        assert_eq!(mail["from"], "bob");
        assert_eq!(mail["text"], "which port?");
        assert!(mail["reply_to"].is_null());
        let replies = mesh.ok("alice", "replies", json!({"id":task["id"]}));
        assert_eq!(replies, json!([]));

        let second = mesh.question(&task, json!({"text":"which host?"}));
        assert_ne!(second["id"], first["id"]);
        assert_eq!(second["respondent"], "alice");
        assert_eq!(mesh.state()[..4], [2, 2, 0, 3]);
        assert_eq!(mesh.inbox("alice").len(), 2);
        assert_eq!(mesh.task_state(&task), "working");
        assert_eq!(mesh.count("count(*) FROM timeline_events"), 0);
    }

    #[test]
    fn a_question_of_a_shared_task_is_recorded_for_its_respondent() {
        let mesh = Mesh::new();
        let task = mesh.assign(true);
        let before = mesh.events(&task["timeline_id"]).len();
        let named = mesh.question(&task, json!({"text":"which port?","respondent":"carol"}));
        assert_eq!(named["respondent"], "carol");
        assert_eq!(named["requester"], "alice");
        assert_eq!(named["timeline_id"], task["timeline_id"]);
        assert!(mesh.inbox("alice").is_empty());
        let [mail] = mesh.inbox("carol").try_into().unwrap();
        assert_eq!(mail["id"], named["id"]);

        let default = mesh.question(&task, json!({"text":"which host?"}));
        assert_eq!(default["respondent"], "alice");
        let [mail] = mesh.inbox("alice").try_into().unwrap();
        assert_eq!(mail["id"], default["id"]);

        let events = mesh.events(&task["timeline_id"]);
        assert_eq!(events.len(), before + 2);
        for (event, question, text) in [
            (&events[before], &named, "which port?"),
            (&events[before + 1], &default, "which host?"),
        ] {
            assert_eq!(event["kind"], "question");
            assert_eq!(event["event_id"], question["id"]);
            assert_eq!(event["author"], "bob");
            assert_eq!(event["to"], question["respondent"]);
            assert_eq!(event["text"], text);
            assert_eq!(event["reply_to"], task["event_id"]);
            assert!(event["task_id"].is_null());
        }
        assert_eq!(mesh.count("count(*) FROM timeline_messages"), 1);
        assert_eq!(mesh.task_state(&task), "working");
    }

    #[test]
    fn a_question_to_an_offline_respondent_is_queued() {
        let mesh = Mesh::new();
        let task = mesh.assign(false);
        mesh.ok("alice", "leave", json!({}));
        let asked = mesh.question(&task, json!({"text":"which port?"}));
        assert_eq!(asked["delivery"], "queued");
        assert_eq!(asked["recipient_status"], "offline");
        assert_eq!(asked["state"], "open");
        mesh.join("alice", &mesh.near, "tmux");
        assert_eq!(mesh.inbox("alice")[0]["id"], asked["id"]);
    }

    const NO_ASSIGNMENT: &str = "no such assignment for this session";
    const NOT_WORKING: &str = "a question needs a working local assignment";
    const NO_RUNTIME: &str = "a managed agent cannot answer a question";

    #[test]
    fn only_the_assignee_of_a_working_local_assignment_asks() {
        let mesh = Mesh::new();
        let task = mesh.assign(false);
        let ask = |agent: &str, task: &Value, text: &str| {
            let request = json!({"assignment":task["id"],"text":text});
            mesh.fails(agent, "question-ask", request)
        };
        for other in ["alice", "carol"] {
            assert_eq!(ask(other, &task, "which port?"), NO_ASSIGNMENT);
        }
        assert_eq!(
            ask("bob", &json!({"id":uuid()}), "which port?"),
            NO_ASSIGNMENT
        );
        assert_eq!(ask("bob", &task, ""), "missing text");
        let long = "x".repeat(65537);
        assert_eq!(
            ask("bob", &task, &long),
            "message must contain 1..65536 bytes"
        );

        mesh.set("UPDATE tasks SET route='in'");
        assert_eq!(ask("bob", &task, "which port?"), NOT_WORKING);
        mesh.set("UPDATE tasks SET route='local'");
        mesh.set("UPDATE agents SET profile=json_set(profile,'$.runtime','acp') WHERE id='alice'");
        assert_eq!(ask("bob", &task, "which port?"), NO_RUNTIME);
        mesh.set("UPDATE agents SET profile=json_remove(profile,'$.runtime') WHERE id='alice'");

        let submitted = mesh.delegate("carol", false);
        assert_eq!(ask("carol", &submitted, "which port?"), NOT_WORKING);
        mesh.ok("alice", "cancel", json!({"id":submitted["id"]}));
        assert_eq!(ask("carol", &submitted, "which port?"), NOT_WORKING);
        mesh.ok("bob", "reply", json!({"id":task["id"],"text":"done"}));
        assert_eq!(ask("bob", &task, "which port?"), NOT_WORKING);

        mesh.db
            .query(
                &json!({"op":"join","id":"rita","session":"rita","provider":"agy",
                "workspace":mesh.far.path(),"wake":"none","runtime":"acp"}),
            )
            .unwrap();
        let managed = mesh.delegate("rita", false);
        mesh.ok("rita", "runtime-next", json!({}));
        assert_eq!(
            ask("rita", &managed, "which port?"),
            "a managed agent cannot ask a question"
        );
    }

    #[test]
    fn a_named_respondent_takes_part_in_the_shared_task() {
        let mesh = Mesh::new();
        let task = mesh.assign(true);
        let ask = |task: &Value, respondent: &str| {
            let request =
                json!({"assignment":task["id"],"text":"which port?","respondent":respondent});
            mesh.fails("bob", "question-ask", request)
        };
        let outsider = "the respondent must be the requester or a participant of the shared task";
        assert_eq!(ask(&task, "dave"), outsider);
        assert_eq!(ask(&task, "nobody"), outsider);
        assert_eq!(ask(&task, "bob"), "cannot ask yourself");
        mesh.set("UPDATE agents SET profile=json_set(profile,'$.runtime','acp') WHERE id='carol'");
        assert_eq!(ask(&task, "carol"), NO_RUNTIME);

        mesh.db.peer("peer", json!({"name":"peer"}), None).unwrap();
        mesh.sql
            .execute(
                "INSERT INTO timeline_members(timeline_id,member_id,added_revision)
                 VALUES(?,'peer',1)",
                [string(&task, "timeline_id")],
            )
            .unwrap();
        assert_eq!(ask(&task, "peer"), "a question requires a local session");

        let who = json!({"timeline":task["timeline_id"],"to":"dave","local_scope":true});
        mesh.ok("alice", "timeline-add", who.clone());
        let current = mesh.question(&task, json!({"text":"which port?","respondent":"dave"}));
        assert_eq!(current["respondent"], "dave");
        mesh.ok("alice", "timeline-remove", who);
        assert_eq!(ask(&task, "dave"), outsider);

        mesh.ok("bob", "reply", json!({"id":task["id"],"text":"done"}));
        let private = mesh.assign(false);
        assert_eq!(ask(&private, "carol"), outsider);
        let named = mesh.question(&private, json!({"text":"which port?","respondent":"alice"}));
        assert_eq!(named["respondent"], "alice");
        assert!(named["timeline_id"].is_null());
    }

    #[test]
    fn a_repeated_question_returns_the_original() {
        let mesh = Mesh::new();
        let task = mesh.assign(true);
        let id = uuid();
        let request = |text: &str, respondent: Value| {
            json!({"assignment":task["id"],"text":text,"respondent":respondent,
                "event_id":id.to_uppercase()})
        };
        let first = mesh.ok("bob", "question-ask", request("which port?", Value::Null));
        assert_eq!(first["id"], id);
        assert!(first.get("duplicate").is_none());
        let before = mesh.state();
        let again = mesh.ok("bob", "question-ask", request("which port?", Value::Null));
        assert_eq!(again["duplicate"], true);
        assert_eq!(again["id"], id);
        assert_eq!(again["text"], "which port?");
        assert_eq!(mesh.state(), before);

        let conflict = crate::timeline::CONFLICT;
        for (text, respondent) in [
            ("which host?", Value::Null),
            ("which port?", json!("alice")),
            ("which port?", json!("carol")),
        ] {
            let other = request(text, respondent);
            assert_eq!(mesh.fails("bob", "question-ask", other), conflict);
        }
        let same = request("which port?", Value::Null);
        assert_eq!(mesh.fails("carol", "question-ask", same), conflict);
        let theirs = mesh.delegate("carol", false);
        mesh.ok("carol", "inbox", json!({}));
        let stolen = json!({"assignment":theirs["id"],"text":"which port?","event_id":id});
        assert_eq!(mesh.fails("carol", "question-ask", stolen), conflict);
        let second = mesh.assign(false);
        let moved = json!({"assignment":second["id"],"text":"which port?","event_id":id});
        assert_eq!(mesh.fails("bob", "question-ask", moved), conflict);

        let private = mesh.delegate("bob", false);
        mesh.ok("bob", "inbox", json!({}));
        let note = mesh.ok(
            "bob",
            "timeline-note",
            json!({"timeline":task["timeline_id"],"text":"noted"}),
        );
        for used in [&private["id"], &note["event_id"]] {
            let taken = json!({"assignment":private["id"],"text":"which port?","event_id":used});
            assert_eq!(mesh.fails("bob", "question-ask", taken), conflict, "{used}");
        }

        mesh.ok("bob", "reply", json!({"id":task["id"],"text":"done"}));
        let late = mesh.ok("bob", "question-ask", request("which port?", Value::Null));
        assert_eq!(late["duplicate"], true);
        assert_eq!(late["id"], id);
        let other = mesh.fails("bob", "question-ask", request("which host?", Value::Null));
        assert_eq!(other, conflict);
    }

    #[test]
    fn an_inbox_entry_names_the_assignment_of_its_question() {
        let mesh = Mesh::new();
        let private = mesh.assign(false);
        let asked = mesh.question(&private, json!({"text":"which port?"}));
        let shared = mesh.assign(true);
        let recorded = mesh.question(&shared, json!({"text":"which host?"}));
        let plain = json!({"to":"alice","text":"hi","local_scope":true});
        mesh.ok("bob", "send", plain);

        let [first, second, plain] = mesh.inbox("alice").try_into().unwrap();
        assert_eq!(first["id"], asked["id"]);
        assert_eq!(first["task_id"], private["id"]);
        assert_eq!(first["question_state"], "open");
        assert!(first.get("timeline_id").is_none());
        assert_eq!(second["id"], recorded["id"]);
        assert_eq!(second["task_id"], shared["id"]);
        assert_eq!(second["timeline_id"], shared["timeline_id"]);
        assert_eq!(second["question_state"], "open");
        for key in ["task_id", "timeline_id", "question_state"] {
            assert!(plain.get(key).is_none(), "{key}");
        }
    }

    #[test]
    fn status_lists_the_open_questions_of_a_working_assignment() {
        let mesh = Mesh::new();
        let task = mesh.assign(false);
        let listed = |agent: &str| {
            let status = mesh.ok(agent, "status", json!({"id":task["id"]}));
            status.get("questions").cloned()
        };
        assert_eq!(listed("alice"), None);
        assert_eq!(listed("bob"), None);
        let first = mesh.question(&task, json!({"text":"which port?"}));
        for agent in ["alice", "bob"] {
            assert_eq!(listed(agent), Some(json!([first])));
        }
        let second = mesh.question(&task, json!({"text":"which host?"}));
        assert_eq!(listed("alice"), Some(json!([second, first])));

        for n in 2..101 {
            mesh.question(&task, json!({"text":format!("question {n}")}));
        }
        let newest = listed("bob").unwrap();
        let newest = newest.as_array().unwrap();
        assert_eq!(newest.len(), 100);
        assert_eq!(newest[0]["text"], "question 100");
        assert_eq!(newest[99]["id"], second["id"]);

        mesh.ok("bob", "reply", json!({"id":task["id"],"text":"done"}));
        mesh.sql
            .execute("UPDATE questions SET state='open'", [])
            .unwrap();
        assert_eq!(listed("alice"), None);
        assert_eq!(listed("bob"), None);
    }

    const UNKNOWN: &str = "unknown question";

    #[test]
    fn the_respondent_answers_one_open_question() {
        let mesh = Mesh::new();
        mesh.join("bob", &mesh.far, "tmux");
        let task = mesh.assign(true);
        let first = mesh.question(&task, json!({"text":"which port?","event_id":uuid()}));
        let second = mesh.question(&task, json!({"text":"which host?","respondent":"carol"}));
        assert_eq!(mesh.waking(), ["alice"]);
        let events = mesh.events(&task["timeline_id"]).len();
        let links = mesh.count("count(*) FROM timeline_messages");

        let answered = mesh.answer("alice", &first, "8080").unwrap();
        let reply = string(&answered, "reply_id");
        let mut expected = first.clone();
        expected["state"] = json!("answered");
        expected["reply_id"] = json!(reply);
        assert_eq!(answered, expected);
        let [mail] = mesh.inbox("bob").try_into().unwrap();
        assert_eq!(mail["id"], reply);
        assert_eq!(mail["kind"], "reply");
        assert_eq!(mail["from"], "alice");
        assert_eq!(mail["reply_to"], first["id"]);
        assert_eq!(mail["text"], "8080");
        assert!(mesh.inbox("alice").is_empty());
        assert_eq!(mesh.task_state(&task), "working");
        assert_eq!(mesh.open(&task), json!([second]));
        assert!(mesh.waking().is_empty());

        let recorded = mesh.events(&task["timeline_id"]);
        assert_eq!(recorded.len(), events + 1);
        let event = &recorded[events];
        assert_eq!(event["kind"], "question-answered");
        assert_eq!(event["author"], "alice");
        assert_eq!(event["to"], "bob");
        assert_eq!(event["text"], "8080");
        assert_eq!(event["reply_id"], reply);
        assert_eq!(event["reply_to"], first["id"]);
        assert!(event["task_id"].is_null());
        let linked: String = mesh
            .sql
            .query_row(
                "SELECT event_id FROM timeline_messages WHERE message_id=?",
                [&reply],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(event["event_id"], linked);
        assert_eq!(mesh.count("count(*) FROM timeline_messages"), links + 1);

        let before = mesh.state();
        let again = mesh.answer("alice", &first, "8080").unwrap();
        assert_eq!(again["duplicate"], true);
        assert_eq!(again["reply_id"], reply);
        let asked = mesh.question(&task, json!({"text":"which port?","event_id":first["id"]}));
        assert_eq!(asked["duplicate"], true);
        assert_eq!(asked["state"], "answered");
        assert_eq!(mesh.state(), before);
        assert_eq!(
            mesh.refused("alice", &first, "9090"),
            "question already answered"
        );
        assert_eq!(mesh.refused("alice", &first, ""), "missing text");
        let long = "x".repeat(65537);
        assert_eq!(
            mesh.refused("carol", &second, &long),
            "message must contain 1..65536 bytes"
        );
        for (stranger, question) in [
            ("dave", &second),
            ("alice", &second),
            ("bob", &second),
            ("carol", &json!({"id":uuid()})),
            ("carol", &json!({"id":"second"})),
        ] {
            assert_eq!(
                mesh.refused(stranger, question, "8080"),
                UNKNOWN,
                "{stranger}"
            );
        }

        // carol leaves the audience and still answers what it was asked.
        let removed = json!({"timeline":task["timeline_id"],"to":"carol"});
        mesh.ok("alice", "timeline-remove", removed);
        let late = mesh.answer("carol", &second, "localhost").unwrap();
        assert_eq!(late["state"], "answered");
        let recorded = mesh.events(&task["timeline_id"]);
        let event = recorded.last().unwrap();
        assert_eq!(event["kind"], "question-answered");
        assert_eq!(event["author"], "carol");
        assert_eq!(event["reply_to"], second["id"]);
        assert_eq!(mesh.open(&task), json!([]));
        assert_eq!(mesh.task_state(&task), "working");

        mesh.ok("bob", "reply", json!({"id":task["id"],"text":"done"}));
        let before = mesh.state();
        let ended = mesh.answer("alice", &first, "8080").unwrap();
        assert_eq!(ended["duplicate"], true);
        assert_eq!(mesh.state(), before);
        assert_eq!(
            mesh.refused("alice", &first, "9090"),
            "question already answered"
        );
    }

    #[test]
    fn a_reply_to_the_question_mail_answers_it() {
        let mesh = Mesh::new();
        for shared in [true, false] {
            let task = mesh.assign(shared);
            let question = mesh.question(&task, json!({"text":"which port?"}));
            let reply = json!({"id":question["id"],"text":"8080"});
            assert_eq!(mesh.fails("dave", "reply", reply.clone()), "not found");
            assert_eq!(mesh.open(&task), json!([question]));

            let answered = mesh.ok("alice", "reply", reply.clone());
            assert_eq!(answered["id"], question["id"]);
            assert_eq!(answered["state"], "answered");
            assert_eq!(mesh.open(&task), json!([]));
            assert_eq!(mesh.ok("alice", "reply", reply)["duplicate"], true);
            let [answer] = mesh.inbox("bob").try_into().unwrap();
            assert_eq!(answer["id"], answered["reply_id"]);
            assert_eq!(answer["reply_to"], question["id"]);

            // The asker replies to the answer: ordinary mail that changes no question.
            let before = mesh.state();
            let events = mesh.count("count(*) FROM timeline_events");
            let thanks = json!({"id":answer["id"],"text":"thanks"});
            let sent = mesh.ok("bob", "reply", thanks);
            assert_eq!(sent["kind"], "reply");
            assert_eq!(sent["to"], "alice");
            assert_eq!(sent["reply_to"], answer["id"]);
            assert_eq!(mesh.state()[..3], before[..3]);
            assert_eq!(mesh.count("count(*) FROM messages"), before[3] + 1);
            if !shared {
                assert_eq!(mesh.count("count(*) FROM timeline_events"), events);
                continue;
            }
            let recorded = mesh.events(&task["timeline_id"]);
            let [.., told, event] = recorded.as_slice() else {
                panic!("{recorded:?}");
            };
            assert_eq!(told["kind"], "question-answered");
            assert_eq!(event["kind"], "reply");
            assert_eq!(event["author"], "bob");
            assert_eq!(event["text"], "thanks");
            assert_eq!(event["reply_to"], told["event_id"]);
            assert_eq!(mesh.count("count(*) FROM timeline_events"), events + 1);
            mesh.ok("bob", "reply", json!({"id":task["id"],"text":"done"}));
            mesh.ok("alice", "inbox", json!({}));
        }
    }

    #[test]
    fn a_passive_reminder_announces_the_answer_once() {
        let mesh = Mesh::new();
        let task = mesh.assign(false);
        let asked = mesh.question(&task, json!({"text":"which port?"}));
        mesh.answer("alice", &asked, "8080").unwrap();
        assert!(mesh.waking().is_empty());
        let pending = || mesh.ok("bob", "notice", json!({}))["count"].clone();
        assert_eq!(pending(), 1);
        assert_eq!(pending(), 0);
    }

    #[test]
    fn the_asker_withdraws_one_open_question() {
        let mesh = Mesh::new();
        let task = mesh.assign(true);
        let first = mesh.question(&task, json!({"text":"which port?"}));
        let second = mesh.question(&task, json!({"text":"which host?","respondent":"carol"}));
        assert_eq!(mesh.waking(), ["alice"]);
        let events = mesh.events(&task["timeline_id"]).len();
        let withdraw = |agent: &str, question: &Value| {
            mesh.ask(agent, "question-withdraw", json!({"id":question["id"]}))
        };
        let refused = |agent: &str, question: &Value| {
            mesh.fails(agent, "question-withdraw", json!({"id":question["id"]}))
        };

        let withdrawn = withdraw("bob", &first).unwrap();
        let mut expected = first.clone();
        expected["state"] = json!("withdrawn");
        assert_eq!(withdrawn, expected);
        assert!(mesh.inbox("alice").is_empty());
        assert_eq!(
            mesh.count("sum(seen) FROM messages WHERE kind='question'"),
            1
        );
        assert_eq!(mesh.task_state(&task), "working");
        assert_eq!(mesh.open(&task), json!([second]));
        assert!(mesh.waking().is_empty());
        let recorded = mesh.events(&task["timeline_id"]);
        assert_eq!(recorded.len(), events + 1);
        let event = &recorded[events];
        assert_eq!(event["kind"], "question-withdrawn");
        assert_eq!(event["author"], "bob");
        assert_eq!(event["reply_to"], first["id"]);
        assert!(event["task_id"].is_null());

        let before = mesh.state();
        let again = withdraw("bob", &first).unwrap();
        assert_eq!(again["duplicate"], true);
        assert_eq!(again["state"], "withdrawn");
        assert_eq!(mesh.state(), before);
        assert_eq!(
            mesh.refused("alice", &first, "8080"),
            "question is withdrawn"
        );
        for stranger in ["carol", "alice", "dave"] {
            assert_eq!(refused(stranger, &second), UNKNOWN, "{stranger}");
        }
        assert_eq!(refused("bob", &json!({"id":uuid()})), UNKNOWN);
        assert_eq!(mesh.open(&task), json!([second]));

        let third = mesh.question(&task, json!({"text":"which path?"}));
        mesh.answer("alice", &third, "/srv").unwrap();
        assert_eq!(refused("bob", &third), "question is answered");
        mesh.answer("carol", &second, "localhost").unwrap();

        let private = mesh.assign(false);
        let quiet = mesh.question(&private, json!({"text":"which port?"}));
        let events = mesh.count("count(*) FROM timeline_events");
        assert_eq!(withdraw("bob", &quiet).unwrap()["state"], "withdrawn");
        assert_eq!(mesh.count("count(*) FROM timeline_events"), events);
        assert!(mesh.inbox("alice").is_empty());
    }

    #[test]
    fn the_end_of_an_assignment_closes_its_open_questions() {
        for cancel in [false, true] {
            let mesh = Mesh::new();
            mesh.join("carol", &mesh.far, "tmux");
            let task = mesh.assign(true);
            let first = mesh.question(&task, json!({"text":"which port?"}));
            let second = mesh.question(&task, json!({"text":"which host?","respondent":"carol"}));
            assert_eq!(mesh.waking(), ["alice", "carol"]);
            let events = mesh.events(&task["timeline_id"]);

            if cancel {
                mesh.ok("alice", "cancel", json!({"id":task["id"]}));
            } else {
                mesh.ok("bob", "reply", json!({"id":task["id"],"text":"done"}));
            }
            for question in [&first, &second] {
                assert_eq!(mesh.stored(question["id"].as_str().unwrap()), "closed");
            }
            let read = "count(*) FROM messages WHERE kind='question' AND seen AND NOT pending";
            assert_eq!(mesh.count(read), 2);
            assert!(mesh.waking().is_empty());
            for agent in ["alice", "bob"] {
                let status = mesh.ok(agent, "status", json!({"id":task["id"]}));
                assert!(status.get("questions").is_none());
            }
            let after = mesh.events(&task["timeline_id"]);
            let added: Vec<_> = after[events.len()..].iter().map(|e| &e["kind"]).collect();
            assert_eq!(
                json!(added),
                if cancel {
                    json!([])
                } else {
                    json!(["outcome"])
                }
            );

            let withdraw = json!({"id":first["id"]});
            assert_eq!(
                mesh.fails("bob", "question-withdraw", withdraw),
                "question is closed"
            );
            assert_eq!(mesh.refused("alice", &first, "8080"), "question is closed");
            assert_eq!(
                mesh.refused("carol", &second, "localhost"),
                "question is closed"
            );
            // A row that an earlier daemon left open on an ended assignment takes no answer.
            mesh.set("UPDATE questions SET state='open' WHERE respondent='alice'");
            assert_eq!(
                mesh.refused("alice", &first, "8080"),
                "the assignment of this question has ended"
            );
        }
    }

    #[test]
    fn every_way_an_assignment_ends_closes_its_questions() {
        let mesh = Mesh::new();
        let plain = mesh.assign(false);
        mesh.ok("bob", "reply", json!({"id":plain["id"],"text":"done"}));
        assert_eq!(mesh.count("count(*) FROM questions"), 0);

        mesh.db
            .query(
                &json!({"op":"join","id":"rita","session":"rita","provider":"agy",
                "workspace":mesh.far.path(),"wake":"none","runtime":"acp"}),
            )
            .unwrap();
        let managed = mesh.delegate("rita", false);
        mesh.ok("rita", "runtime-next", json!({}));
        let stopped = mesh.seed(managed["id"].as_str().unwrap());
        mesh.ok("rita", "leave", json!({}));
        assert_eq!(mesh.stored(&stopped), "closed");

        mesh.db.peer("peer", json!({}), None).unwrap();
        let outbound = || {
            let request = json!({"to":"peer","text":"build it","remote_scope":true});
            string(&mesh.ok("alice", "delegate", request), "id")
        };
        let answered = outbound();
        let remote = mesh.seed(&answered);
        let outcome = RemoteOutcome::Answer("answer".into());
        assert_eq!(
            mesh.db.update_remote(&answered, outcome).unwrap()["state"],
            "completed"
        );
        assert_eq!(mesh.stored(&remote), "closed");

        let unconfirmed = mesh.seed(&outbound());
        assert_eq!(mesh.stored(&unconfirmed), "open");
        let Mesh { home, db, sql, .. } = mesh;
        drop(db);
        let _db = Store::open(home.path()).unwrap();
        let state: String = sql
            .query_row(
                "SELECT state FROM questions WHERE id=?",
                [&unconfirmed],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(state, "closed");
    }

    #[test]
    fn a_read_reports_the_state_of_each_question() {
        let mesh = Mesh::new();
        let task = mesh.assign(true);
        let timeline = &task["timeline_id"];
        let answered = mesh.question(&task, json!({"text":"which port?"}));
        let withdrawn = mesh.question(&task, json!({"text":"which host?"}));
        mesh.question(&task, json!({"text":"which path?"}));
        mesh.answer("alice", &answered, "8080").unwrap();
        mesh.ok("bob", "question-withdraw", json!({"id":withdrawn["id"]}));
        let states = || {
            let events = mesh.events(timeline);
            let states = events
                .iter()
                .map(|e| json!([e["kind"], e["question_state"]]));
            json!(states.collect::<Vec<_>>())
        };
        let mut expected = json!([
            ["opened", null],
            ["assignment", null],
            ["question", "answered"],
            ["question", "withdrawn"],
            ["question", "open"],
            ["question-answered", null],
            ["question-withdrawn", null],
        ]);
        assert_eq!(states(), expected);

        // A review of a question step counts for no assignment in the work list.
        let work = || mesh.ok("alice", "timeline-work", json!({"timeline":timeline}));
        let before = work();
        let steps: Vec<Value> = mesh.events(timeline)[2..].to_vec();
        assert!(steps.iter().all(|step| step["task_id"].is_null()));
        let reviewed: Vec<&Value> = steps.iter().map(|step| &step["event_id"]).collect();
        mesh.ok(
            crate::timeline::SUPERVISOR,
            "timeline-review",
            json!({"timeline":timeline,"text":"read","decision":"accepted","reviewed":reviewed}),
        );
        assert_eq!(work(), before);

        mesh.ok("bob", "reply", json!({"id":task["id"],"text":"done"}));
        expected[4][1] = json!("closed");
        for kind in ["review", "outcome"] {
            expected.as_array_mut().unwrap().push(json!([kind, null]));
        }
        assert_eq!(states(), expected);

        // A question outside a shared task has no event, also when a later event takes its ID.
        let private = mesh.assign(false);
        let quiet = mesh.question(&private, json!({"text":"which port?"}));
        let note = json!({"timeline":timeline,"text":"noted","event_id":quiet["id"]});
        mesh.ok("alice", "timeline-note", note);
        expected.as_array_mut().unwrap().push(json!(["note", null]));
        assert_eq!(states(), expected);
        assert_eq!(
            mesh.events(timeline).last().unwrap()["event_id"],
            quiet["id"]
        );

        let before = mesh.state();
        let discuss = json!({"to":"alice","text":"which port?","local_scope":true});
        mesh.ok("bob", "discuss", discuss);
        let after = mesh.state();
        assert_eq!(after[..3], before[..3]);
        assert_eq!(after[8], before[8]);
    }

    #[test]
    fn the_supervisor_answers_a_question_addressed_to_it() {
        const SUPERVISOR: &str = crate::timeline::SUPERVISOR;
        const GUARDED: &str = "the supervisor acts only on shared tasks and questions";
        let outsider = "the respondent must be the requester or a participant of the shared task";
        let mesh = Mesh::new();
        mesh.join("bob", &mesh.far, "tmux");
        let task = mesh.assign(true);
        let messages = mesh.count("count(*) FROM messages");
        let ask = |task: &Value, text: &str| json!({"assignment":task["id"],"text":text,"respondent":SUPERVISOR});

        let asked = mesh.ok("bob", "question-ask", ask(&task, "may I ship?"));
        assert_eq!(asked["respondent"], SUPERVISOR);
        assert_eq!(asked["state"], "open");
        assert!(asked.get("delivery").is_none());
        assert_eq!(mesh.count("count(*) FROM messages"), messages);
        assert!(mesh.waking().is_empty());
        let events = mesh.events(&task["timeline_id"]);
        let event = events.last().unwrap();
        assert_eq!(event["kind"], "question");
        assert_eq!(event["event_id"], asked["id"]);
        assert_eq!(event["to"], SUPERVISOR);
        assert_eq!(event["question_state"], "open");
        assert_eq!(mesh.open(&task), json!([asked]));

        let long = "x".repeat(65537);
        assert_eq!(
            mesh.fails("bob", "question-ask", ask(&task, &long)),
            "message must contain 1..65536 bytes"
        );
        for session in ["alice", "carol", "bob"] {
            assert_eq!(mesh.refused(session, &asked, "yes"), UNKNOWN, "{session}");
        }
        let other = mesh.question(&task, json!({"text":"which port?"}));
        assert_eq!(mesh.refused(SUPERVISOR, &other, "8080"), UNKNOWN);
        assert_eq!(
            mesh.fails(SUPERVISOR, "question-ask", ask(&task, "again?")),
            GUARDED
        );
        let withdraw = json!({"id":asked["id"]});
        assert_eq!(
            mesh.fails(SUPERVISOR, "question-withdraw", withdraw),
            GUARDED
        );

        let answered = mesh.answer(SUPERVISOR, &asked, "yes").unwrap();
        assert_eq!(answered["state"], "answered");
        let [mail] = mesh.inbox("bob").try_into().unwrap();
        assert_eq!(mail["id"], answered["reply_id"]);
        assert_eq!(mail["kind"], "reply");
        assert_eq!(mail["from"], SUPERVISOR);
        assert_eq!(mail["reply_to"], asked["id"]);
        assert_eq!(mail["text"], "yes");
        // alice still holds the other question, and the answer starts no active wake.
        assert_eq!(mesh.waking(), ["alice"]);
        let events = mesh.events(&task["timeline_id"]);
        let event = events.last().unwrap();
        assert_eq!(event["kind"], "question-answered");
        assert_eq!(event["author"], SUPERVISOR);
        assert_eq!(event["author_type"], "supervisor");
        assert_eq!(event["to"], "bob");
        assert_eq!(event["reply_id"], answered["reply_id"]);
        assert_eq!(event["reply_to"], asked["id"]);
        assert_eq!(
            mesh.answer(SUPERVISOR, &asked, "yes").unwrap()["duplicate"],
            true
        );

        let thanks = json!({"id":mail["id"],"text":"thanks"});
        assert_eq!(
            mesh.fails("bob", "reply", thanks),
            "the supervisor has no mailbox, ask it a new question instead"
        );

        let second = mesh.ok("bob", "question-ask", ask(&task, "and now?"));
        let withdrawn = mesh.ok("bob", "question-withdraw", json!({"id":second["id"]}));
        assert_eq!(withdrawn["state"], "withdrawn");
        let private = mesh.assign(false);
        assert_eq!(
            mesh.fails("bob", "question-ask", ask(&private, "may I ship?")),
            outsider
        );
    }

    #[test]
    fn a_question_is_shown_to_its_parties_only() {
        const SUPERVISOR: &str = crate::timeline::SUPERVISOR;
        let mesh = Mesh::new();
        let task = mesh.assign(true);
        let named = mesh.question(&task, json!({"text":"which host?","respondent":"carol"}));
        let asked = mesh.question(&task, json!({"text":"may I?","respondent":SUPERVISOR}));
        let show = |agent: &str, id: &Value| mesh.ask(agent, "question-show", json!({"id":id}));
        for party in ["bob", "carol", "alice"] {
            assert_eq!(show(party, &named["id"]).unwrap(), named, "{party}");
        }
        assert_eq!(show(SUPERVISOR, &asked["id"]).unwrap(), asked);
        let upper = json!(string(&named, "id").to_uppercase());
        assert_eq!(show("bob", &upper).unwrap(), named);
        for (stranger, id) in [
            ("dave", &named["id"]),
            (SUPERVISOR, &named["id"]),
            ("carol", &asked["id"]),
            ("bob", &json!(uuid())),
            ("bob", &json!("first")),
        ] {
            let request = json!({"id":id});
            assert_eq!(
                mesh.fails(stranger, "question-show", request),
                UNKNOWN,
                "{stranger}"
            );
        }
        assert!(show("nobody", &named["id"]).is_err());

        mesh.answer("carol", &named, "localhost").unwrap();
        let answered = show("alice", &named["id"]).unwrap();
        assert_eq!(answered["state"], "answered");
        assert!(answered["reply_id"].is_string());
        let Mesh { home, db, .. } = mesh;
        drop(db);
        let db = Store::open(home.path()).unwrap();
        let read = |caller: &str, who: Value, id: &Value| {
            let mut request = json!({"op":"question-show","id":id});
            request[caller] = who;
            db.query(&request).unwrap()
        };
        assert_eq!(read("agent", json!("bob"), &named["id"]), answered);
        assert_eq!(read("supervisor", json!(true), &asked["id"]), asked);
    }

    #[test]
    fn a_list_holds_the_questions_a_reader_asked_or_answers() {
        const SUPERVISOR: &str = crate::timeline::SUPERVISOR;
        let mesh = Mesh::new();
        let shared = mesh.assign(true);
        let private = mesh.assign(false);
        let first = mesh.question(&shared, json!({"text":"which port?"}));
        let second = mesh.question(&shared, json!({"text":"which host?","respondent":"carol"}));
        let third = mesh.question(&shared, json!({"text":"may I?","respondent":SUPERVISOR}));
        let fourth = mesh.question(&private, json!({"text":"which path?"}));
        let list = |agent: &str, filter: Value| {
            let page = mesh.ok(agent, "question-list", filter);
            assert!(page["next"].is_null(), "{page}");
            page["questions"].clone()
        };
        assert_eq!(
            list("bob", json!({})),
            json!([fourth, third, second, first])
        );
        assert_eq!(list("alice", json!({})), json!([fourth, first]));
        assert_eq!(list("carol", json!({})), json!([second]));
        assert_eq!(list(SUPERVISOR, json!({})), json!([third]));
        assert_eq!(list("dave", json!({})), json!([]));
        let of = |task: &Value| json!({"assignment":task["id"]});
        for party in ["alice", "bob"] {
            assert_eq!(list(party, of(&shared)), json!([third, second, first]));
            assert_eq!(list(party, of(&private)), json!([fourth]));
        }
        for stranger in ["carol", "dave", SUPERVISOR] {
            assert_eq!(
                mesh.fails(stranger, "question-list", of(&shared)),
                "unknown assignment",
                "{stranger}"
            );
        }
        let missing = json!({"assignment":uuid()});
        assert_eq!(
            mesh.fails("bob", "question-list", missing),
            "unknown assignment"
        );
        for limit in [0, 101] {
            let page = json!({"limit":limit});
            assert_eq!(
                mesh.fails("bob", "question-list", page),
                "limit must be 1..100"
            );
        }

        let answered = mesh.answer("alice", &first, "8080").unwrap();
        let withdraw = json!({"id":second["id"]});
        let withdrawn = mesh.ok("bob", "question-withdraw", withdraw);
        assert_eq!(list("bob", json!({"open":true})), json!([fourth, third]));
        let mut open = of(&shared);
        open["open"] = json!(true);
        assert_eq!(list("alice", open), json!([third]));
        assert_eq!(list(SUPERVISOR, json!({"open":true})), json!([third]));
        assert_eq!(list("carol", json!({"open":true})), json!([]));
        assert_eq!(list("carol", json!({})), json!([withdrawn]));

        // A row that an earlier daemon left open on an ended assignment is not listed as open.
        mesh.ok("bob", "reply", json!({"id":private["id"],"text":"done"}));
        mesh.set("UPDATE questions SET state='open' WHERE body='which path?'");
        assert_eq!(list("bob", json!({"open":true})), json!([third]));
        let all = list("bob", json!({}));
        assert_eq!(all, json!([fourth, third, withdrawn, answered]));

        let Mesh { home, db, .. } = mesh;
        drop(db);
        let db = Store::open(home.path()).unwrap();
        let again = db
            .query(&json!({"op":"question-list","agent":"bob"}))
            .unwrap();
        assert_eq!(again["questions"], all);
    }

    #[test]
    fn a_question_page_walks_the_index_of_its_filter() {
        let mesh = Mesh::new();
        let plan = |columns: &[&str]| {
            let sql = format!("EXPLAIN QUERY PLAN {}", super::page(columns));
            let mut query = mesh.sql.prepare(&sql).unwrap();
            let unbound = vec![rusqlite::types::Null; query.parameter_count()];
            let steps = query
                .query_map(rusqlite::params_from_iter(unbound), |row| {
                    row.get::<_, String>("detail")
                })
                .unwrap();
            let steps: Vec<_> = steps.map(|step| step.unwrap()).collect();
            steps.join("\n")
        };
        let mine = plan(&["asker", "respondent"]);
        let theirs = plan(&["task_id"]);
        for (plan, searches) in [
            (
                &mine,
                &[
                    "SEARCH q USING INDEX question_asker (asker=? AND rowid<?)",
                    "SEARCH q USING INDEX question_respondent (respondent=? AND rowid<?)",
                ][..],
            ),
            (
                &theirs,
                &["SEARCH q USING INDEX question_task (task_id=? AND rowid<?)"][..],
            ),
        ] {
            for search in searches {
                assert!(plan.contains(search), "{plan}");
            }
            assert!(
                !plan.contains("SCAN q") && !plan.contains("SCAN t"),
                "{plan}"
            );
            assert!(!plan.contains("TEMP B-TREE"), "{plan}");
        }
    }

    #[test]
    fn pages_hold_what_an_unindexed_filter_selects_from_a_mixed_history() {
        let mesh = Mesh::new();
        let shared = mesh.assign(true);
        let theirs = mesh.delegate("carol", false);
        mesh.ok("carol", "inbox", json!({}));
        let mut seed = 7u32;
        let mut pick = |of: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % of
        };
        for n in 0..40 {
            let (asker, mut request) = match pick(3) {
                0 => ("bob", json!({"assignment":shared["id"]})),
                1 => (
                    "bob",
                    json!({"assignment":shared["id"],"respondent":"carol"}),
                ),
                _ => ("carol", json!({"assignment":theirs["id"]})),
            };
            request["text"] = json!(format!("question {n}"));
            let asked = mesh.ok(asker, "question-ask", request);
            match pick(4) {
                0 => drop(
                    mesh.answer(&string(&asked, "respondent"), &asked, "yes")
                        .unwrap(),
                ),
                1 => drop(mesh.ok(asker, "question-withdraw", json!({"id":asked["id"]}))),
                _ => {}
            }
        }
        mesh.ok("carol", "reply", json!({"id":theirs["id"],"text":"done"}));

        let expected = |filter: &str, key: &str, open: bool| -> Vec<String> {
            let sql = format!(
                "SELECT q.id FROM questions q JOIN tasks t ON t.id=q.task_id WHERE {filter}
                 AND (NOT ?2 OR (q.state='open' AND t.state='working')) ORDER BY q.rowid DESC"
            );
            let mut query = mesh.sql.prepare(&sql).unwrap();
            let ids = query.query_map(rusqlite::params![key, open], |row| row.get(0));
            ids.unwrap().map(|id| id.unwrap()).collect()
        };
        let listed = |reader: &str, mut filter: Value| -> Vec<String> {
            let mut ids = vec![];
            for _ in 0..=40 {
                let page = mesh.ok(reader, "question-list", filter.clone());
                let questions = page["questions"].as_array().unwrap();
                ids.extend(questions.iter().map(|q| string(q, "id")));
                if page["next"].is_null() {
                    return ids;
                }
                filter["page"] = page["next"].clone();
            }
            panic!("{reader} {filter}: the pages do not end");
        };
        for open in [false, true] {
            for limit in [1, 7, 100] {
                for reader in ["alice", "bob", "carol", "dave"] {
                    let want = expected("?1 IN (q.asker,q.respondent)", reader, open);
                    let filter = json!({"open":open,"limit":limit});
                    assert_eq!(listed(reader, filter), want, "{reader} {open} {limit}");
                }
                for (party, task) in [("alice", &shared), ("bob", &shared), ("carol", &theirs)] {
                    let id = task["id"].as_str().unwrap();
                    let want = expected("q.task_id=?1", id, open);
                    let filter = json!({"open":open,"limit":limit,"assignment":id});
                    assert_eq!(listed(party, filter), want, "{party} {open} {limit}");
                }
            }
        }
        // The history exercises both branches of a reader and the open filter.
        let count = |filter: &str, key: &str, open: bool| expected(filter, key, open).len();
        assert!(count("q.asker=?1", "carol", false) > 0);
        assert!(count("q.respondent=?1", "carol", false) > 0);
        let mine = "?1 IN (q.asker,q.respondent)";
        assert!(count(mine, "bob", true) > 0);
        assert!(count(mine, "bob", true) < count(mine, "bob", false));
    }

    #[test]
    fn page_tokens_return_each_listed_question_once() {
        let mesh = Mesh::new();
        let task = mesh.assign(false);
        let ids: Vec<String> = (0..5)
            .map(|n| {
                let question = mesh.question(&task, json!({"text":format!("question {n}")}));
                string(&question, "id")
            })
            .collect();
        let page = |agent: &str, mut filter: Value, token: &Value| {
            filter["page"] = token.clone();
            mesh.ask(agent, "question-list", filter)
        };
        let listed = |page: &Value| -> Vec<String> {
            let questions = page["questions"].as_array().unwrap();
            questions.iter().map(|q| string(q, "id")).collect()
        };
        let two = json!({"limit":2});
        let first = page("bob", two.clone(), &Value::Null).unwrap();
        assert_eq!(listed(&first), [ids[4].as_str(), ids[3].as_str()]);
        let token = first["next"].clone();
        assert!(token.is_string());

        // A question stored after the first page appears on no later page.
        mesh.question(&task, json!({"text":"late"}));
        let mut seen = listed(&first);
        let mut next = token.clone();
        for _ in 0..5 {
            if next.is_null() {
                break;
            }
            let more = page("bob", two.clone(), &next).unwrap();
            seen.extend(listed(&more));
            next = more["next"].clone();
        }
        assert!(next.is_null());
        let newest_first: Vec<_> = ids.iter().rev().cloned().collect();
        assert_eq!(seen, newest_first);

        for (reader, filter) in [
            ("alice", two.clone()),
            ("bob", json!({"limit":3})),
            ("bob", json!({"limit":2,"open":true})),
            ("bob", json!({"limit":2,"assignment":task["id"]})),
        ] {
            assert_eq!(
                page(reader, filter, &token).unwrap_err().to_string(),
                "page token does not match this reader, limit or filter"
            );
        }
        for bad in ["", "v1.3", "v1.3.0000000000000000", "v2.3.x"] {
            assert!(page("bob", two.clone(), &json!(bad)).is_err(), "{bad}");
        }

        // A question that closes between two pages is skipped by the open filter.
        let open = json!({"limit":2,"open":true});
        let first = page("bob", open.clone(), &Value::Null).unwrap();
        assert_eq!(listed(&first).len(), 2);
        mesh.ok("bob", "question-withdraw", json!({"id":ids[3]}));
        let second = page("bob", open.clone(), &first["next"]).unwrap();
        assert_eq!(listed(&second), [ids[2].as_str(), ids[1].as_str()]);
        let third = page("bob", open, &second["next"]).unwrap();
        assert_eq!(listed(&third), [ids[0].as_str()]);
        assert!(third["next"].is_null());
    }
}
