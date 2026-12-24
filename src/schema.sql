PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS agents(
    id TEXT PRIMARY KEY, profile TEXT NOT NULL, remote INTEGER NOT NULL,
    active INTEGER DEFAULT 1, wake_error TEXT
);
CREATE TABLE IF NOT EXISTS tasks(
    id TEXT PRIMARY KEY, src TEXT NOT NULL, dst TEXT NOT NULL, route TEXT NOT NULL,
    context TEXT NOT NULL, remote_id TEXT, state TEXT NOT NULL DEFAULT 'submitted',
    result TEXT NOT NULL DEFAULT '', created INTEGER DEFAULT(unixepoch()),
    poll_error TEXT, failures INTEGER DEFAULT 0, next_poll INTEGER DEFAULT 0
);
CREATE UNIQUE INDEX IF NOT EXISTS inbound_id ON tasks(dst,remote_id) WHERE route='in';
CREATE TABLE IF NOT EXISTS messages(
    id TEXT PRIMARY KEY, src TEXT NOT NULL, dst TEXT NOT NULL, kind TEXT NOT NULL,
    body TEXT NOT NULL, parent TEXT, seen INTEGER DEFAULT 0, pending INTEGER DEFAULT 1,
    created INTEGER DEFAULT(unixepoch())
);
CREATE INDEX IF NOT EXISTS message_parent ON messages(parent) WHERE parent IS NOT NULL;
CREATE INDEX IF NOT EXISTS inbox ON messages(dst, seen);
CREATE INDEX IF NOT EXISTS queue ON messages(pending, dst);
CREATE INDEX IF NOT EXISTS poll ON tasks(route,state);
CREATE VIEW IF NOT EXISTS message_json AS
SELECT rowid AS seq, *, json_object('id',id,'from',src,'to',dst,'kind',kind,'text',body,
    'reply_to',parent,'read',json(iif(seen,'true','false')),'created',created) AS data FROM messages;
CREATE VIEW IF NOT EXISTS task_json AS
SELECT rowid AS seq, *, json_object('id',id,'from',src,'to',dst,'state',state,
    'route',route,'remote_id',remote_id,'result',result,'created',created,
    'context',context,'poll_error',poll_error) AS data FROM tasks;
CREATE VIEW IF NOT EXISTS agent_json AS
SELECT *, json_set(profile,'$.wake_error',wake_error) AS data FROM agents WHERE active;
CREATE TEMP TABLE IF NOT EXISTS wait_bindings(name TEXT PRIMARY KEY);
CREATE TEMP TABLE IF NOT EXISTS waiters(
    token TEXT PRIMARY KEY, id TEXT NOT NULL, pid INTEGER NOT NULL,
    start TEXT NOT NULL, polled INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS presence(id TEXT PRIMARY KEY, expires INTEGER);
CREATE INDEX IF NOT EXISTS working_tasks ON tasks(dst) WHERE state='working';
-- Dropped first because IF NOT EXISTS keeps the definition an earlier release stored. json() is
-- needed because SQLite 3.54 and later return the JSON of a scalar subquery as text.
DROP VIEW IF EXISTS session_json;
CREATE VIEW IF NOT EXISTS session_json AS
SELECT a.id, a.remote, iif(a.remote,a.data,json_set(a.data,'$.mesh_tasks',json((
    SELECT json_group_array(json_object('id',t.id,'summary',substr(m.body,1,160)))
    FROM tasks t JOIN messages m ON m.id=t.id
    WHERE t.dst=a.id AND t.state='working' AND t.route!='out'
)))) AS data FROM agent_json a;
CREATE VIEW IF NOT EXISTS inactive_sessions AS
SELECT id, json_remove(json_set(profile,'$.status',
    iif(profile->>'unknown_at' IS NULL,'offline','unknown')),
    '$.activity','$.activity_source','$.activity_at','$.summary','$.tool') AS data
FROM agents WHERE NOT active AND NOT remote;
CREATE VIEW IF NOT EXISTS mailboxes AS
SELECT id, remote, 1 AS active, data FROM session_json
UNION ALL
SELECT id, 0, 0, data FROM inactive_sessions
WHERE data->>'managed'=1 AND data->>'unregistered' IS NULL;
CREATE TABLE IF NOT EXISTS timeline_origin(id TEXT NOT NULL);
INSERT INTO timeline_origin SELECT lower(hex(randomblob(16)))
WHERE NOT EXISTS(SELECT 1 FROM timeline_origin);
CREATE TABLE IF NOT EXISTS timelines(
    id TEXT PRIMARY KEY, opener TEXT NOT NULL, objective TEXT NOT NULL, evidence TEXT,
    membership_revision INTEGER NOT NULL DEFAULT 1, created INTEGER DEFAULT(unixepoch())
);
CREATE TABLE IF NOT EXISTS timeline_members(
    timeline_id TEXT NOT NULL, member_id TEXT NOT NULL,
    added_revision INTEGER NOT NULL, removed_revision INTEGER,
    PRIMARY KEY(timeline_id,member_id,added_revision)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS timeline_participant ON timeline_members(member_id)
WHERE removed_revision IS NULL;
CREATE TABLE IF NOT EXISTS timeline_origin_sequences(
    timeline_id TEXT NOT NULL, origin_id TEXT NOT NULL, last_seq INTEGER NOT NULL,
    PRIMARY KEY(timeline_id,origin_id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS timeline_events(
    timeline_id TEXT NOT NULL, origin_id TEXT NOT NULL,
    origin_seq INTEGER NOT NULL CHECK(origin_seq>0), event_id TEXT NOT NULL,
    author_id TEXT NOT NULL, membership_revision INTEGER NOT NULL, kind TEXT NOT NULL,
    payload TEXT NOT NULL, task_id TEXT, assignee_id TEXT, parent_event_id TEXT,
    fingerprint TEXT, created INTEGER DEFAULT(unixepoch()),
    PRIMARY KEY(timeline_id,origin_id,origin_seq)
) WITHOUT ROWID;
CREATE UNIQUE INDEX IF NOT EXISTS timeline_event_author ON timeline_events(author_id,event_id);
CREATE UNIQUE INDEX IF NOT EXISTS timeline_event_id ON timeline_events(timeline_id,event_id);
CREATE INDEX IF NOT EXISTS timeline_revision
ON timeline_events(timeline_id,origin_id,membership_revision);
CREATE UNIQUE INDEX IF NOT EXISTS timeline_assignment ON timeline_events(task_id)
WHERE kind='assignment';
CREATE TABLE IF NOT EXISTS timeline_messages(
    message_id TEXT PRIMARY KEY, timeline_id TEXT NOT NULL, event_id TEXT NOT NULL,
    UNIQUE(timeline_id,event_id)
) WITHOUT ROWID;
INSERT OR IGNORE INTO timeline_members(timeline_id,member_id,added_revision)
SELECT id,'@supervisor',1 FROM timelines;
CREATE TABLE IF NOT EXISTS questions(
    id TEXT PRIMARY KEY, task_id TEXT NOT NULL, timeline_id TEXT, asker TEXT NOT NULL,
    respondent TEXT NOT NULL, body TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'open'
        CHECK(state IN ('open','answered','withdrawn','closed')),
    reply_id TEXT, fingerprint TEXT NOT NULL, created INTEGER DEFAULT(unixepoch())
);
CREATE INDEX IF NOT EXISTS question_task ON questions(task_id);
CREATE INDEX IF NOT EXISTS question_asker ON questions(asker);
CREATE INDEX IF NOT EXISTS question_respondent ON questions(respondent);
