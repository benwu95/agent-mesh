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
CREATE TABLE IF NOT EXISTS presence(id TEXT PRIMARY KEY, expires INTEGER);
CREATE INDEX IF NOT EXISTS working_tasks ON tasks(dst) WHERE state='working';
CREATE VIEW IF NOT EXISTS session_json AS
SELECT a.id, a.remote, iif(a.remote,a.data,json_set(a.data,'$.mesh_tasks',(
    SELECT json_group_array(json_object('id',t.id,'summary',substr(m.body,1,160)))
    FROM tasks t JOIN messages m ON m.id=t.id
    WHERE t.dst=a.id AND t.state='working' AND t.route!='out'
))) AS data FROM agent_json a;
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
