use crate::marketplace::{canonical, root};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

fn config_dir(key: &str, default: &str) -> Result<PathBuf> {
    let path = env::var_os(key)
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|h| h.join(default)))
        .context("missing home directory")?;
    ensure!(path.is_absolute(), "{key} must be absolute");
    Ok(path)
}

pub fn codex_home() -> Result<PathBuf> {
    config_dir("CODEX_HOME", ".codex")
}

fn configs(provider: &str) -> Result<Vec<PathBuf>> {
    if provider == "codex" {
        return Ok(vec![codex_home()?.join("config.toml")]);
    }
    let claude = config_dir("CLAUDE_CONFIG_DIR", ".claude")?;
    Ok(vec![
        claude.join("settings.json"),
        claude.join("plugins/known_marketplaces.json"),
    ])
}

fn same(path: &str, expected: &Path) -> bool {
    Path::new(path) == expected
        || matches!((canonical(Path::new(path)),canonical(expected)),(Ok(left),Ok(right)) if left==right)
}

fn rewrite(file: &Path, original: &str, old: &Path, new: &Path) -> Result<String> {
    let dest = new.to_str().context("non-UTF-8 marketplace path")?;
    if file.ends_with("config.toml") {
        let mut doc = original.parse::<toml_edit::DocumentMut>()?;
        let entry = doc
            .get_mut("marketplaces")
            .and_then(|v| v.get_mut("agent-mesh"))
            .context("missing Codex user marketplace")?;
        ensure!(
            entry.get("source_type").and_then(|v| v.as_str()) == Some("local"),
            "expected local Codex marketplace"
        );
        let src = entry
            .get_mut("source")
            .and_then(|s| s.as_value_mut())
            .context("missing Codex source")?;
        ensure!(
            src.as_str().is_some_and(|s| same(s, old)),
            "Codex marketplace changed"
        );
        let decor = src.decor().clone();
        *src = toml_edit::Value::from(dest);
        *src.decor_mut() = decor;
        return Ok(doc.to_string());
    }
    let mut json: Value = serde_json::from_str(original)?;
    let settings = file.ends_with("settings.json");
    let entry = if settings {
        let Some(e) = json.pointer_mut("/extraKnownMarketplaces/agent-mesh") else {
            return Ok(original.into());
        };
        e
    } else {
        json.get_mut("agent-mesh")
            .context("missing Claude user marketplace")?
    };
    ensure!(
        entry["source"]["source"] == "directory",
        "expected Claude directory marketplace"
    );
    let mut updated = original.to_owned();
    let mut fields = vec!["/source/path"];
    if !settings {
        fields.push("/installLocation");
    }
    for key in fields {
        let field = entry
            .pointer_mut(key)
            .context("missing Claude marketplace path")?;
        ensure!(
            field.as_str().is_some_and(|s| same(s, old)),
            "Claude marketplace changed"
        );
        updated = updated.replace(
            &serde_json::to_string(field)?,
            &serde_json::to_string(dest)?,
        );
        *field = Value::String(dest.into());
    }
    // Keep the original formatting and reject any replacement outside the selected fields.
    ensure!(
        serde_json::from_str::<Value>(&updated)? == json,
        "ambiguous Claude marketplace path"
    );
    Ok(updated)
}

fn save(file: &Path, before: &str, after: &str) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(file.parent().context("missing config parent")?)?;
    tmp.write_all(after.as_bytes())?;
    tmp.as_file()
        .set_permissions(file.metadata()?.permissions())?;
    tmp.as_file().sync_all()?;
    ensure!(
        !file.is_symlink() && fs::read_to_string(file)? == before,
        "{} changed during upgrade",
        file.display()
    );
    tmp.persist(file)?;
    Ok(())
}

pub struct Edit {
    file: PathBuf,
    before: String,
    after: String,
    old: PathBuf,
    new: PathBuf,
    applied: bool,
}

impl Edit {
    pub fn plan(provider: &str, old: &Path, new: &Path) -> Result<Vec<Self>> {
        let mut edits = Vec::new();
        for file in configs(provider)? {
            ensure!(
                !file.is_symlink(),
                "refusing linked config {}",
                file.display()
            );
            if file.ends_with("settings.json") && !file.try_exists()? {
                continue;
            }
            let before = fs::read_to_string(&file)
                .with_context(|| format!("cannot read {}", file.display()))?;
            let after = rewrite(&file, &before, old, new)?;
            if before != after {
                edits.push(Self {
                    file,
                    before,
                    after,
                    old: old.to_owned(),
                    new: new.to_owned(),
                    applied: false,
                });
            }
        }
        Ok(edits)
    }
    pub fn apply(&mut self) -> Result<()> {
        save(&self.file, &self.before, &self.after)?;
        self.applied = true;
        Ok(())
    }
    pub fn commit(mut self) {
        self.applied = false;
    }
    fn restore(&self) -> Result<()> {
        let now = fs::read_to_string(&self.file)?;
        if now == self.before {
            return Ok(());
        }
        if now == self.after {
            return save(&self.file, &now, &self.before);
        }
        let restored = rewrite(&self.file, &now, &self.new, &self.old)?;
        save(&self.file, &now, &restored)
    }
}

impl Drop for Edit {
    fn drop(&mut self) {
        if self.applied
            && let Err(e) = self.restore()
        {
            eprintln!("Could not restore {} ({e})", self.file.display());
        }
    }
}

pub fn legacy(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .and_then(|n| n.strip_prefix("plugin-"))
        .is_some_and(|v| {
            semver::Version::parse(v).is_ok_and(|v| v.pre.is_empty() && v.build.is_empty())
        })
}

fn collect(base: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
    let mut entries = fs::read_dir(dir)?.peekable();
    ensure!(entries.peek().is_some(), "empty directory");
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect(base, &path, files)?;
        } else {
            ensure!(
                kind.is_file() && entry.metadata()?.len() < 2_000_000 && files.len() < 64,
                "unexpected entry"
            );
            let name = path
                .strip_prefix(base)?
                .to_str()
                .context("invalid file name")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            files.insert(name, Sha256::digest(fs::read(path)?).to_vec());
        }
    }
    Ok(())
}

fn fingerprint(path: &Path) -> Result<String> {
    let mut files = BTreeMap::new();
    collect(path, path, &mut files)?;
    let mut hash = Sha256::new();
    for (name, digest) in files {
        hash.update(name);
        hash.update([0]);
        hash.update(digest);
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub fn same_package(existing: &Path, incoming: &Path) -> bool {
    !existing.is_symlink()
        && fingerprint(existing).is_ok_and(|old| fingerprint(incoming).is_ok_and(|new| old == new))
}

// SHA-256 of sorted package paths, NUL separators and binary file digests from scripts/package.sh.
const RELEASES: &[&str] = &[
    "295cd39171073086df357d2f7b5ba7ea2a25d2ee8592a5f507c13a9b19187930", // f7030e0
    "131f10b748f2897e8b58dc867db5a17521e2d6ee90071b15463560435220ec6a", // 1bb1300
    "433f017006687d3afb7360519fff6bcf987574175c21e8e8f24c0dfffe1bc6e1", // 6bc4c85
    "67e4c4920041d59c4e653375c6865bbe5bbc3ee773f0391a1a1b231987c730a1", // 05ff17b
    "f614392ddcd4c5e26f4deeb9f060cf00b1e2e5e92d663c5d182c1f0551dda853", // 9871b3a
    "7cf2ef72e430b11485d5658fc14ac0e2733a6212a12735967161b035c618c100", // 5f90eb9
    "bfe5a3bb0fc4e25377c8844f774f6d58b719a62e00132a787eac675cc286a03d", // ff606ee
];

pub fn cleanup(stable: &Path) -> Result<()> {
    let base = root()?;
    let candidates = fs::read_dir(&base)?.collect::<std::io::Result<Vec<_>>>()?;
    if !candidates.iter().any(|e| legacy(&e.path())) {
        return Ok(());
    }

    let mut paths = BTreeSet::from_iter(configs("claude")?);
    paths.extend(configs("codex")?);
    if let Some(home) = env::home_dir() {
        paths.extend(
            [
                ".claude/settings.json",
                ".claude/plugins/known_marketplaces.json",
                ".codex/config.toml",
            ]
            .map(|f| home.join(f)),
        );
    }
    let mut settings = String::new();
    for file in paths {
        if file.try_exists()? {
            settings.push_str(&fs::read_to_string(file)?);
        }
    }
    let current = fingerprint(stable)?;
    for entry in candidates {
        let path = entry.path();
        if !legacy(&path) || !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name();
        if settings.contains(name.to_str().context("invalid directory name")?) {
            continue;
        }
        if fingerprint(&path).is_ok_and(|d| d == current || RELEASES.contains(&d.as_str())) {
            fs::remove_dir_all(&path)?;
            eprintln!("Removed obsolete marketplace {}", path.display());
        } else {
            eprintln!("Kept unverified marketplace {}", path.display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_migration_preserves_comments_and_other_sources() {
        let old = Path::new("/tmp/plugin-0.4.0");
        let new = Path::new("/tmp/marketplace");
        let config = "[marketplaces.agent-mesh]\nsource_type='local'\nsource = \"/tmp/plugin-0.4.0\" # user\n[other]\nsource = '/tmp/plugin-0.4.0'\n";
        let result = rewrite(Path::new("config.toml"), config, old, new).unwrap();
        assert_eq!(result, config.replacen("plugin-0.4.0", "marketplace", 1));
        assert!(
            rewrite(
                Path::new("config.toml"),
                &config.replace("local", "git"),
                old,
                new
            )
            .is_err()
        );
    }

    #[test]
    fn only_matching_claude_directory_fields_can_change() {
        let old = Path::new("/tmp/plugin-0.4.0");
        let new = Path::new("/tmp/marketplace");
        let settings = Path::new("settings.json");
        let config = r#"{"extraKnownMarketplaces":{"agent-mesh":{"source":{"source":"directory","path":"/tmp/plugin-0.4.0"}}},"enabled":false}"#;
        assert_eq!(
            rewrite(settings, config, old, new).unwrap(),
            config.replace("plugin-0.4.0", "marketplace")
        );
        assert!(
            rewrite(
                settings,
                &config.replace("false", r#""/tmp/plugin-0.4.0""#),
                old,
                new
            )
            .is_err()
        );
        assert!(rewrite(settings, &config.replace("directory", "github"), old, new).is_err());
    }

    #[test]
    fn concurrent_changes_are_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        fs::write(&file, "newer").unwrap();
        assert!(save(&file, "before", "after").is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), "newer");
    }
}
