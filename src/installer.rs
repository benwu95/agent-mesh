use anyhow::{Context, Result, ensure};
use std::{env, fs, path::PathBuf, process::Command};

pub struct Installer {
    staged: PathBuf,
    pub binary: PathBuf,
    pub plugins: PathBuf,
}

impl Installer {
    pub fn new() -> Result<Self> {
        let root = PathBuf::from(env::var_os("HOME").context("HOME is unset")?).join(".local");
        let binary = root.join("bin/agent-mesh");
        let staged = env::current_exe()?.canonicalize()?;
        let dir = staged.parent().context("missing staging directory")?;
        ensure!(
            cfg!(unix)
                && root.is_absolute()
                && dir.parent() == Some(root.join("bin").canonicalize()?.as_path())
                && dir
                    .file_name()
                    .is_some_and(|s| s.to_string_lossy().starts_with(".agent-mesh."))
                && dir.join("plugin/.claude-plugin/plugin.json").is_file(),
            "run setup through install.sh"
        );
        let plugins = root.join(format!(
            "share/agent-mesh/plugin-{}",
            env!("CARGO_PKG_VERSION")
        ));
        Ok(Self {
            staged,
            binary,
            plugins,
        })
    }

    pub fn apply(&self, install_plugins: bool) -> Result<()> {
        ensure!(
            !self.binary.is_symlink() && (!self.binary.exists() || self.binary.is_file()),
            "refusing to replace {}",
            self.binary.display()
        );
        if install_plugins {
            let source = self.staged.with_file_name("plugin");
            fs::create_dir_all(self.plugins.parent().unwrap())?;
            if self.plugins.try_exists()? || self.plugins.is_symlink() {
                ensure!(
                    !self.plugins.is_symlink()
                        && Command::new("diff")
                            .arg("-qr")
                            .arg(&source)
                            .arg(&self.plugins)
                            .status()?
                            .success(),
                    "existing plugin source differs at {}. Back it up and move it before retrying",
                    self.plugins.display()
                );
            } else {
                fs::rename(source, &self.plugins)?;
            }
        }
        fs::rename(&self.staged, &self.binary)?;
        eprintln!(
            "\nInstalled agent-mesh {} at {}",
            env!("CARGO_PKG_VERSION"),
            self.binary.display()
        );
        Ok(())
    }

    pub fn finish(&self, plugins: &[String]) {
        if !plugins.is_empty() {
            eprintln!("\nNext steps");
            eprintln!(
                "  Restart {} and review plugin permissions.",
                plugins.join(", ")
            );
            if plugins.iter().any(|p| p == "codex") {
                eprintln!("  In Codex, check /hooks.");
            }
            eprintln!("  Check registered sessions with");
            eprintln!("    ~/.local/bin/agent-mesh list --all --skill agent-communication");
        }
        if !env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .any(|p| p.join("agent-mesh") == self.binary)
        {
            eprintln!(
                r#"
To use agent-mesh by name, add this to your shell profile
  export PATH="$HOME/.local/bin:$PATH""#
            );
        }
    }
}
