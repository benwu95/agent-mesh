use anyhow::{Context, Result, ensure};
use semver::Version;
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

pub fn root() -> Result<PathBuf> {
    #[cfg(unix)]
    let (key, subdir) = ("HOME", ".local/share/agent-mesh");
    #[cfg(windows)]
    let (key, subdir) = ("LOCALAPPDATA", "Programs/agent-mesh");
    let base = PathBuf::from(env::var_os(key).with_context(|| format!("{key} is unset"))?);
    ensure!(base.is_absolute(), "{key} must be absolute");
    Ok(base.join(subdir))
}

pub fn lock() -> Result<fs::File> {
    let base = root()?;
    fs::create_dir_all(&base)?;
    let file = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(base.join("upgrade.lock"))?;
    file.try_lock()
        .context("another plugin upgrade is running")?;
    Ok(file)
}

pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    #[cfg(windows)]
    return dunce::canonicalize(path);
    #[cfg(unix)]
    path.canonicalize()
}

fn version(path: &Path) -> Result<Version> {
    let manifest: Value =
        serde_json::from_slice(&fs::read(path.join(".claude-plugin/plugin.json"))?)?;
    ensure!(manifest["name"] == "agent-mesh", "not an Agent Mesh plugin");
    Ok(Version::parse(
        manifest["version"]
            .as_str()
            .context("missing plugin version")?,
    )?)
}

fn check_existing(path: &Path, incoming: &Path) -> Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let next = incoming.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() && next.is_dir() {
            check_existing(&entry.path(), &next)?;
        } else {
            ensure!(
                kind.is_file() && next.is_file(),
                "refusing to replace unexpected file {}",
                entry.path().display()
            );
        }
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let dest = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &dest)?;
        } else {
            ensure!(
                kind.is_file(),
                "unexpected plugin entry {}",
                entry.path().display()
            );
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

pub struct Publication {
    target: PathBuf,
    stage: TempDir,
    published: bool,
}

impl Publication {
    pub fn prepare(source: &Path, target: &Path) -> Result<Self> {
        let base = root()?;
        let name = target
            .file_name()
            .and_then(|n| n.to_str())
            .context("missing marketplace directory")?;
        let legacy = name
            .strip_prefix("plugin-")
            .and_then(|v| Version::parse(v).ok());
        ensure!(
            (name == "marketplace" || legacy.is_some())
                && !target.is_symlink()
                && canonical(target.parent().context("missing marketplace parent")?)?
                    == canonical(&base)?,
            "refusing to change unrelated marketplace {}",
            target.display()
        );
        let incoming = version(source)?;
        ensure!(
            incoming.to_string() == env!("CARGO_PKG_VERSION"),
            "plugin and CLI version mismatch"
        );
        if target.try_exists()? {
            check_existing(target, source)?;
            ensure!(
                version(target)? <= incoming,
                "refusing to downgrade {}",
                target.display()
            );
        }
        let stage = TempDir::new_in(base)?;
        copy_tree(source, &stage.path().join("new"))?;
        Ok(Self {
            target: target.to_owned(),
            stage,
            published: false,
        })
    }

    pub fn publish(&mut self) -> Result<()> {
        let old = self.stage.path().join("old");
        if self.target.try_exists()? {
            fs::rename(&self.target, &old)?;
        }
        self.published = true;
        fs::rename(self.stage.path().join("new"), &self.target)?;
        Ok(())
    }

    pub fn commit(mut self) {
        self.published = false;
    }
}

impl Drop for Publication {
    fn drop(&mut self) {
        if !self.published {
            return;
        }
        let old = self.stage.path().join("old");
        let restore = || -> std::io::Result<()> {
            if self.target.try_exists()? {
                fs::rename(&self.target, self.stage.path().join("failed"))?;
            }
            if old.try_exists()? {
                fs::rename(old, &self.target)?;
            }
            Ok(())
        };
        if let Err(err) = restore() {
            self.stage.disable_cleanup(true);
            eprintln!(
                "Could not restore marketplace ({err}). Recovery files at {}",
                self.stage.path().display()
            );
        }
    }
}
