use anyhow::{Context, Result, ensure};
use std::{env, fs, path::PathBuf};

pub fn package(cli_only: bool, all: bool, providers: &[String]) -> Result<()> {
    let exe = env::current_exe()?;
    #[cfg(unix)]
    let dir = PathBuf::from(env::var_os("HOME").context("HOME is unset")?).join(".local/bin");
    #[cfg(windows)]
    let dir = crate::marketplace::root()?;
    ensure!(
        dir.is_absolute(),
        "expected an absolute installation directory"
    );
    fs::create_dir_all(&dir)?;
    let dest = dir.join(format!("agent-mesh{}", env::consts::EXE_SUFFIX));
    ensure!(!dest.is_symlink(), "refusing to replace {}", dest.display());
    if dest.try_exists()? {
        // Older packages did not include an ownership record. Never run an unknown file to identify it.
        let bytes = fs::read(&dest)?;
        let marker = b"name: agent-communication";
        ensure!(
            bytes.windows(marker.len()).any(|s| s == marker)
                && bytes.starts_with(&fs::read(&exe)?[..4]),
            "Existing {} differs. Refusing to replace an unrecognized binary.",
            dest.display()
        );
    }
    let stage = tempfile::TempDir::new_in(&dir)?;
    let staged = stage.path().join("agent-mesh");
    fs::copy(&exe, &staged)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o700))?;
    }
    if !cli_only {
        crate::integrations::bundle(all, providers, &exe.with_file_name("plugin"))?;
    }
    fs::rename(staged, &dest).with_context(|| {
        format!(
            "cannot replace {}. Close the running daemon and retry",
            dest.display()
        )
    })?;
    eprintln!(
        "Installed agent-mesh {} at {}",
        env!("CARGO_PKG_VERSION"),
        dest.display()
    );
    Ok(())
}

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
        let plugins = crate::marketplace::root()?.join("marketplace");
        Ok(Self {
            staged,
            binary,
            plugins,
        })
    }

    pub fn apply(&self, plugins: &[String]) -> Result<()> {
        ensure!(
            !self.binary.is_symlink() && (!self.binary.exists() || self.binary.is_file()),
            "refusing to replace {}",
            self.binary.display()
        );
        if !plugins.is_empty() {
            crate::integrations::bundle(false, plugins, &self.staged.with_file_name("plugin"))?;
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
                "  If plugins changed, restart {} and review plugin permissions.",
                plugins.join(", ")
            );
            if plugins.iter().any(|p| p == "codex") {
                eprintln!("  Review new or changed Codex plugin contents in /hooks.");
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
