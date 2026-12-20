#[cfg(unix)]
use anyhow::ensure;
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Value, json};
#[cfg(unix)]
use std::process::Command;
use std::{collections::BTreeMap, path::Path};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::snapshot;

#[derive(Serialize)]
pub struct Process {
    pub pid: u32,
    pub provider: String,
    pub cwd: Option<String>,
}

struct Entry {
    parent: u32,
    tty: String,
    provider: Option<&'static str>,
}

type Table = BTreeMap<u32, Entry>;

fn provider(command: &str) -> Option<&'static str> {
    if command.contains("/app-server-daemon/") {
        return None;
    }
    match Path::new(command).file_name()?.to_str()? {
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        "agy" => Some("agy"),
        "copilot" => Some("copilot"),
        "gemini" => Some("gemini"),
        "opencode" => Some("opencode"),
        name if command.contains("/claude/versions/")
            && name.bytes().all(|c| c.is_ascii_digit() || c == b'.') =>
        {
            Some("claude")
        }
        _ => None,
    }
}

#[cfg(any(windows, test))]
fn windows_provider(image: &str) -> Option<&'static str> {
    let path = image.replace('\\', "/").to_ascii_lowercase();
    provider(path.strip_suffix(".exe")?)
}

#[cfg(any(windows, test))]
fn retain_local(table: &mut Table, mut pid: u32, mut allowed: impl FnMut(u32, &Entry) -> bool) {
    // Only query tokens for possible agents and the hook's ancestor chain.
    let mut parents = std::collections::BTreeSet::new();
    while let Some(entry) = table.get(&pid) {
        if !parents.insert(pid) {
            break;
        }
        pid = entry.parent;
    }
    table.retain(|&pid, entry| {
        (entry.provider.is_some() || parents.contains(&pid)) && allowed(pid, entry)
    });
}

#[cfg(any(unix, test))]
fn parse(uid: &str, ps: &str) -> Table {
    ps.lines()
        .filter_map(|line| {
            let mut rest = line;
            let mut field = || {
                let (field, next) = rest.trim_start().split_once(char::is_whitespace)?;
                rest = next;
                Some(field)
            };
            if field()? != uid {
                return None;
            }
            let pid = field()?.parse().ok()?;
            let parent = field()?.parse().ok()?;
            let tty = field()?.to_owned();
            Some((
                pid,
                Entry {
                    parent,
                    tty,
                    provider: provider(rest.trim()),
                },
            ))
        })
        .collect()
}

#[cfg(unix)]
fn snapshot() -> Result<Table> {
    let id = Command::new("/usr/bin/id").arg("-u").output()?;
    let uid = std::str::from_utf8(&id.stdout)?.trim();
    ensure!(
        id.status.success() && uid.parse::<u32>().is_ok(),
        "cannot determine user ID"
    );
    // comm is the executable name. args and command can contain conversation text.
    let ps = Command::new("/bin/ps")
        .args(["-U", uid, "-ww", "-o", "uid=,pid=,ppid=,tty=,comm="])
        .output()
        .context("cannot inspect local processes")?;
    ensure!(ps.status.success(), "local process listing unavailable");
    Ok(parse(uid, &String::from_utf8_lossy(&ps.stdout)))
}

fn root(table: &Table, mut pid: u32) -> Option<u32> {
    let entry = table.get(&pid)?;
    for _ in 0..table.len() {
        let parent = table.get(&pid)?.parent;
        if !table
            .get(&parent)
            .is_some_and(|p| p.provider == entry.provider && p.tty == entry.tty)
        {
            return Some(pid);
        }
        pid = parent;
    }
    None
}

fn ancestor(table: &Table, mut pid: u32, provider: &str) -> Option<u32> {
    for _ in 0..table.len() {
        let entry = table.get(&pid)?;
        if let Some(name) = entry.provider {
            return if name == provider {
                root(table, pid)
            } else {
                None
            };
        }
        pid = entry.parent;
    }
    None
}

pub fn host_pid(provider: &str) -> Option<u32> {
    ancestor(&snapshot().ok()?, std::process::id(), provider)
}

fn candidates(table: &Table) -> Vec<Process> {
    table
        .iter()
        .filter_map(|(&pid, entry)| {
            let name = entry.provider?;
            if entry.tty.starts_with('?') || root(table, pid) != Some(pid) {
                return None;
            }
            Some(Process {
                pid,
                provider: name.to_owned(),
                cwd: None,
            })
        })
        .collect()
}

#[cfg(any(target_os = "macos", test))]
fn read_lsof(processes: &mut [Process], bytes: &[u8]) {
    let mut pid = None;
    for field in bytes.split(|&c| c == 0) {
        let Ok(field) = std::str::from_utf8(field) else {
            continue;
        };
        let field = field.trim_start_matches('\n');
        if let Some(value) = field.strip_prefix('p') {
            pid = value.parse().ok();
        } else if let Some(path) = field.strip_prefix('n')
            && path.starts_with('/')
            && let Some(index) =
                pid.and_then(|pid| processes.binary_search_by_key(&pid, |p| p.pid).ok())
        {
            processes[index].cwd = Some(path.to_owned());
        }
    }
}

pub fn discover() -> Result<Vec<Process>> {
    let processes = candidates(&snapshot()?);
    #[cfg(unix)]
    let mut processes = processes;
    #[cfg(target_os = "macos")]
    if !processes.is_empty() {
        let pids = processes
            .iter()
            .map(|p| p.pid.to_string())
            .collect::<Vec<_>>()
            .join(",");
        if let Ok(out) = Command::new("/usr/sbin/lsof")
            .args(["-nP", "-a", "-p", &pids, "-d", "cwd", "-F0pn"])
            .output()
        {
            read_lsof(&mut processes, &out.stdout);
        }
    }
    #[cfg(target_os = "linux")]
    for p in &mut processes {
        p.cwd = std::fs::read_link(format!("/proc/{}/cwd", p.pid))
            .ok()
            .and_then(|path| path.into_os_string().into_string().ok());
    }
    Ok(processes)
}

pub fn unmatched(processes: Vec<Process>, active: &Value, request: &Value) -> Result<Value> {
    let registered = active.as_array().context("expected active Mesh hosts")?;
    let provider = request["provider"].as_str();
    let selector = request["repo"].as_str().map(Path::new);
    let mut rows = Vec::new();
    for process in processes {
        if provider.is_some_and(|name| name != process.provider)
            || registered.iter().any(|entry| {
                entry["provider"] == process.provider && entry["host_pid"] == process.pid
            })
        {
            continue;
        }
        let repo = process
            .cwd
            .as_deref()
            .and_then(|cwd| crate::repo::root(Path::new(cwd)));
        if let Some(path) = selector
            && repo.as_ref().is_none_or(|root| {
                if path.is_absolute() {
                    root != path
                } else {
                    root.file_name() != Some(path.as_os_str())
                }
            })
        {
            continue;
        }
        let mut row = json!(process);
        row["repo"] = json!(repo);
        row["status"] = json!("unmatched");
        rows.push(row);
    }
    Ok(Value::Array(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_windows_images_without_command_lines() {
        for name in ["claude", "codex", "agy", "copilot", "opencode", "gemini"] {
            assert_eq!(
                windows_provider(&format!(r"C:\Program Files\{name}.EXE")),
                Some(name)
            );
        }
        assert_eq!(windows_provider("ClAuDe.Exe"), Some("claude"));
        for name in [
            r"C:\APP-SERVER-DAEMON\bin\codex.exe",
            "copilot-runtime.exe",
            "node.exe",
            "codex.cmd",
            "codex.exe --help",
        ] {
            assert_eq!(windows_provider(name), None);
        }
    }

    #[test]
    fn inaccessible_windows_ancestry_does_not_bind_a_hook() {
        let local = |pid: u32, _: &Entry| matches!(pid, 10..=13);
        let mut table = parse("502", ROWS);
        retain_local(&mut table, 13, local);
        assert_eq!(ancestor(&table, 13, "claude"), Some(10));
        let rows = unmatched(candidates(&table), &json!([]), &json!({})).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert!(rows[0]["cwd"].is_null() && rows[0]["repo"].is_null());
        retain_local(&mut table, 13, |pid, _| pid != 12);
        assert_eq!(ancestor(&table, 13, "claude"), None);
    }

    const ROWS: &str = " 502 10 1 ttys001 /folder with spaces/claude
502 11 10 ttys001 claude
502 12 11 ttys001 sh
502 13 12 ttys001 agent-mesh
501 14 1 ttys002 agy
502 15 1 ?? /path/app-server-daemon/bin/codex
502 16 1 ? copilot
502 17 1 pts/1 codex-code-mode-host
502 18 1 pts/1 copilot-runtime
502 19 1 pts/1 /bin/codex
502 20 1 pts/2 agy
502 21 1 pts/3 copilot
502 22 10 pts/4 /a/claude/versions/2.1.353
502 23 1 pts/5 not-claude
502 24 1 pts/5 /path/app-server-daemon/bin/codex";

    #[test]
    fn lists_only_own_agent_terminals_without_duplicate_launchers() {
        let agents = candidates(&parse("502", ROWS));
        let found: Vec<_> = agents
            .iter()
            .map(|p| (p.pid, p.provider.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (10, "claude"),
                (19, "codex"),
                (20, "agy"),
                (21, "copilot"),
                (22, "claude")
            ]
        );
    }

    #[test]
    fn hooks_resolve_their_own_provider_across_shells() {
        let table = parse("502", ROWS);
        assert_eq!(ancestor(&table, 13, "claude"), Some(10));
        assert_eq!(ancestor(&table, 13, "agy"), None);
        assert_eq!(ancestor(&table, 22, "claude"), Some(22));
        assert_eq!(ancestor(&table, 14, "agy"), None);
        assert_eq!(
            ancestor(&parse("502", "502 4 4 pts/9 claude"), 4, "claude"),
            None
        );
    }

    #[test]
    fn only_matching_provider_and_pid_exclude_a_candidate() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("api/.git")).unwrap();
        let active =
            json!([{"provider":"claude","host_pid":10},{"provider":"codex","host_pid":22}]);
        let mut agents = candidates(&parse("502", ROWS));
        for agent in &mut agents {
            agent.cwd = Some(home.path().join("api").to_str().unwrap().to_owned());
        }
        let rows = unmatched(agents, &active, &json!({"repo":"api","provider":"claude"})).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert_eq!(rows[0]["pid"], 22);
        assert_eq!(rows[0]["status"], "unmatched");
        assert!(rows[0].get("id").is_none());
        let other = unmatched(
            candidates(&parse("502", ROWS)),
            &active,
            &json!({"repo":"elsewhere"}),
        )
        .unwrap();
        assert_eq!(other, json!([]));
    }

    #[test]
    fn cwd_lookup_handles_partial_output_and_unusual_names() {
        let mut agents = candidates(&parse("502", ROWS));
        read_lsof(&mut agents,b"p19\0\nfcwd\0n/my project\nname\0\np10\0\nfcwd\0n/work\0\np20\0\nfcwd\0npermission denied\0");
        assert_eq!(agents[0].cwd.as_deref(), Some("/work"));
        assert_eq!(agents[1].cwd.as_deref(), Some("/my project\nname"));
        assert_eq!(agents[2].cwd, None);
    }
}
