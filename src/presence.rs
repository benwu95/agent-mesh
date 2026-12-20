use anyhow::Result;
use rusqlite::{Connection, params};

pub struct Host {
    id: String,
    provider: String,
    pid: u32,
    start: String,
}

// A stale signal cannot prove that a terminal without a verified host has closed.
pub fn expire(c: &Connection) -> Result<()> {
    c.execute(
        "UPDATE agents SET active=0,profile=json_set(profile,'$.unknown_at',CAST(presence.expires AS INTEGER))
         FROM presence WHERE agents.id=presence.id AND agents.active
         AND presence.expires<=unixepoch('subsec') AND profile->>'host_start' IS NULL",
        [],
    )?;
    Ok(())
}

pub fn touch(c: &Connection, id: &str, ttl: Option<u64>) -> Result<()> {
    let now: f64 = c.query_row("SELECT unixepoch('subsec')", [], |row| row.get(0))?;
    c.execute(
        "INSERT OR REPLACE INTO presence(id,expires) VALUES(?,?+?)",
        params![id, now, ttl],
    )?;
    c.execute(
        "UPDATE agents SET profile=json_set(profile,'$.last_seen',?) WHERE id=?",
        params![now as i64, id],
    )?;
    Ok(())
}

pub fn renew(c: &Connection, id: &str) -> Result<()> {
    c.execute(
        "UPDATE agents SET active=1,profile=json_remove(
            json_set(profile,'$.activity','unknown'),
            '$.unknown_at','$.activity_source','$.activity_at','$.tool','$.summary')
         WHERE id=? AND NOT active AND profile->>'unknown_at' IS NOT NULL",
        [id],
    )?;
    Ok(())
}

pub fn tracked(c: &Connection) -> Result<Vec<Host>> {
    let mut query = c.prepare_cached(
        "SELECT id,profile->>'provider',profile->>'host_pid',profile->>'host_start'
         FROM agents WHERE (active OR profile->>'unknown_at' IS NOT NULL)
         AND NOT remote AND profile->>'managed'=1 AND profile->>'host_pid' BETWEEN 1 AND 4294967295
         AND json_type(profile,'$.host_start')='text'",
    )?;
    let hosts = query.query_map([], |row| {
        Ok(Host {
            id: row.get(0)?,
            provider: row.get(1)?,
            pid: row.get(2)?,
            start: row.get(3)?,
        })
    })?;
    Ok(hosts.collect::<rusqlite::Result<_>>()?)
}

pub fn reconcile(
    c: &Connection,
    hosts: &[Host],
    alive: impl Fn(&str, u32, &str) -> Option<bool>,
) -> Result<()> {
    for host in hosts {
        // A join or SessionEnd may have happened while the OS snapshot was running.
        let result = alive(&host.provider, host.pid, &host.start);
        let binding = params![host.id, host.pid, host.start];
        if result == Some(false) {
            c.execute(
                "UPDATE agents SET active=0,profile=json_set(json_remove(profile,'$.unknown_at'),
                 '$.offline_at',unixepoch()) WHERE id=?1 AND profile->>'host_pid'=?2
                 AND profile->>'host_start'=?3 AND (active OR profile->>'unknown_at' IS NOT NULL)",
                binding,
            )?;
            continue;
        }
        let exclusive = result == Some(true)
            && !hosts.iter().any(|other| {
                other.pid == host.pid && other.start == host.start && other.id != host.id
            });
        let sql = if exclusive {
            "UPDATE agents SET active=1,profile=json_set(
               json_remove(profile,'$.unknown_at','$.summary','$.tool'),
               '$.activity','away','$.activity_source','process','$.activity_at',CAST(presence.expires AS INTEGER))
             FROM presence WHERE agents.id=?1 AND presence.id=agents.id AND presence.expires<=unixepoch('subsec')
             AND profile->>'host_pid'=?2 AND profile->>'host_start'=?3
             AND (profile->>'unknown_at' IS NOT NULL OR (active AND profile->>'activity' IS NOT 'away'))"
        } else {
            "UPDATE agents SET active=0,profile=json_set(profile,'$.unknown_at',CAST(presence.expires AS INTEGER))
             FROM presence WHERE agents.id=?1 AND presence.id=agents.id AND presence.expires<=unixepoch('subsec')
             AND profile->>'host_pid'=?2 AND profile->>'host_start'=?3 AND active"
        };
        c.execute(sql, binding)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(include_str!("schema.sql")).unwrap();
        c.execute_batch(
            r#"INSERT INTO agents(id,remote,profile) VALUES('a',0,
               '{"managed":true,"status":"online","host_pid":99,"host_start":"first","provider":"agy","activity":"working","summary":"old"}');
               INSERT INTO presence VALUES('a',unixepoch()-1);"#,
        ).unwrap();
        c
    }

    fn count(c: &Connection, view: &str) -> i32 {
        c.query_row(&format!("SELECT count(*) FROM {view}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn ambiguous_hosts_need_independent_signals() {
        let c = db();
        c.execute_batch(
            "INSERT INTO agents(id,remote,profile) SELECT 'b',0,profile FROM agents;
             INSERT INTO presence VALUES('b',unixepoch()-1);",
        )
        .unwrap();
        let hosts = tracked(&c).unwrap();
        reconcile(&c, &hosts, |_, _, _| Some(true)).unwrap();
        assert_eq!(
            count(&c, "inactive_sessions WHERE data->>'status'='unknown'"),
            2
        );
        reconcile(&c, &hosts, |_, _, _| Some(false)).unwrap();
        assert_eq!(
            count(&c, "inactive_sessions WHERE data->>'status'='offline'"),
            2
        );
        assert!(tracked(&c).unwrap().is_empty());
    }

    #[test]
    fn inaccessible_host_can_recover_but_stale_probe_cannot_override_end_or_rejoin() {
        let c = db();
        let hosts = tracked(&c).unwrap();
        reconcile(&c, &hosts, |_, _, _| None).unwrap();
        assert_eq!(
            count(&c, "inactive_sessions WHERE data->>'status'='unknown'"),
            1
        );
        reconcile(&c, &hosts, |_, _, _| Some(true)).unwrap();
        assert_eq!(
            count(
                &c,
                "session_json WHERE data->>'activity'='away' AND data->>'summary' IS NULL"
            ),
            1
        );
        c.execute("UPDATE agents SET active=0", []).unwrap();
        reconcile(&c, &hosts, |_, _, _| Some(true)).unwrap();
        assert_eq!(
            count(&c, "inactive_sessions WHERE data->>'status'='offline'"),
            1
        );
        c.execute(
            "UPDATE agents SET active=1,profile=json_set(profile,'$.host_start','second')",
            [],
        )
        .unwrap();
        reconcile(&c, &hosts, |_, _, _| Some(false)).unwrap();
        assert_eq!(count(&c, "session_json"), 1);
    }
}
