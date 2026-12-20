use crate::store::field;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn root(workspace: &Path) -> Option<PathBuf> {
    let path = workspace.canonicalize().ok()?;
    if !path.is_dir() {
        return None;
    }
    path.ancestors()
        .find(|dir| {
            let git = dir.join(".git");
            git.is_dir() || git.is_file()
        })
        .map(Path::to_owned)
}

pub fn selector(raw: &str) -> Result<String> {
    ensure!(!raw.trim().is_empty(), "empty repository selector");
    if raw.contains(std::path::is_separator) || matches!(raw, "." | "..") {
        return root(Path::new(raw))
            .and_then(|dir| dir.to_str().map(String::from))
            .with_context(|| format!("not inside a Git worktree: {raw}"));
    }
    Ok(raw.to_owned())
}

pub fn candidates(req: &Value, mut agents: Vec<Value>) -> Result<Vec<Value>> {
    let repo = field(req, "repo")?;
    let selector = Path::new(repo);
    let by_path = selector.is_absolute();
    ensure!(
        by_path || !repo.contains(std::path::is_separator),
        "repository paths must be absolute"
    );
    agents.retain_mut(|a| {
        if a["provider"] == "remote" {
            return false;
        }
        let path = if req["op"] == "repo-sessions"
            && matches!(a["status"].as_str(), Some("offline" | "unknown"))
        {
            a["repo"].as_str().map(PathBuf::from)
        } else {
            a["workspace"].as_str().and_then(|w| root(Path::new(w)))
        };
        let Some(root) = path else {
            return false;
        };
        if (by_path && root != selector)
            || (!by_path && root.file_name() != Some(selector.as_os_str()))
        {
            return false;
        }
        let Some(name) = root.to_str() else {
            return false;
        };
        // Profiles created before repository routing only contain the launch directory.
        if a.get("repo").is_some() && a["repo"] != name {
            return false;
        }
        a["repo"] = Value::String(name.into());
        true
    });
    let listing = req["op"] == "repo-list" || req["op"] == "repo-sessions";
    if !listing
        && !by_path
        && let Some(first) = agents.first()
    {
        ensure!(
            agents.iter().all(|a| a["repo"] == first["repo"]),
            "multiple checkouts named {repo}. Use list --repo and specify a full path"
        );
    }
    if let Some(provider) = req["provider"].as_str() {
        agents.retain(|a| a["provider"] == provider);
    }
    Ok(agents)
}

pub fn recipient<'a>(req: &Value, agents: &'a [Value]) -> Result<&'a Value> {
    let target = req["to"].as_str().or_else(|| req["id"].as_str());
    let mut matching = agents.iter().filter(|a| match target {
        Some(id) => a["id"] == id,
        None => a["id"] != req["agent"],
    });
    let dst = matching.next().context(
        "no matching local agent in this repository. Check list --repo or specify a managed session ID from list --all --repo"
    )?;
    ensure!(
        matching.next().is_none(),
        "multiple agents match. Use list --repo and specify --provider or the session ID"
    );
    Ok(dst)
}
