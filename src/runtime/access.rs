use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    process::{Child, Command},
    time::timeout,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    ReadOnly,
    WorkspaceWrite,
}

#[derive(Debug, PartialEq)]
struct Binding {
    program: PathBuf,
    #[cfg(unix)]
    identities: [(u64, u64); 3],
}

fn outside(workspace: &Path, path: &Path) -> Result<()> {
    let path = std::path::absolute(path)?;
    ensure!(
        !path.starts_with(workspace),
        "{} must be outside the workspace",
        path.display()
    );
    for parent in path.ancestors() {
        match fs::symlink_metadata(parent) {
            Ok(_) => {
                ensure!(
                    !parent.canonicalize()?.starts_with(workspace),
                    "{} resolves inside the workspace",
                    path.display()
                );
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("cannot resolve {}", path.display())
}

impl Binding {
    fn new(workspace: &Path, program: &Path, home: &Path) -> Result<Self> {
        let marker = workspace.join(".git");
        ensure!(
            crate::repo::root(workspace).as_deref() == Some(workspace)
                && !marker.symlink_metadata()?.is_symlink(),
            "workspace-write requires the Git worktree root with a regular .git marker"
        );
        outside(workspace, home)?;
        outside(workspace, program)?;
        let program = program.canonicalize()?;
        #[cfg(unix)]
        let identities = {
            use std::os::unix::fs::MetadataExt;
            [
                workspace.metadata()?,
                marker.metadata()?,
                program.metadata()?,
            ]
            .map(|m| (m.dev(), m.ino()))
        };
        Ok(Self {
            program,
            #[cfg(unix)]
            identities,
        })
    }
}

pub(super) struct Writer<'a> {
    provider: &'a str,
    home: &'a Path,
    workspace: &'a Path,
    id: &'a str,
    binding: Binding,
}

impl<'a> Writer<'a> {
    pub(super) fn bind(
        provider: &'a str,
        home: &'a Path,
        workspace: &'a Path,
        id: &'a str,
    ) -> Result<Self> {
        ensure!(
            matches!(provider, "claude" | "codex"),
            "workspace-write requires managed Claude or Codex"
        );
        ensure!(
            cfg!(any(target_os = "linux", target_os = "macos")),
            "workspace-write is unsupported on this platform"
        );
        let program = crate::integrations::executable(provider)
            .with_context(|| format!("{provider} not found on PATH"))?;
        let binding = Binding::new(workspace, &program, home)?;
        Ok(Self {
            provider,
            home,
            workspace,
            id,
            binding,
        })
    }

    fn command(&self) -> Result<Command> {
        self.launch(&self.binding.program)
    }

    fn launch(&self, program: &Path) -> Result<Command> {
        ensure!(
            self.binding == Binding::new(self.workspace, &self.binding.program, self.home)?,
            "workspace-write launch binding changed"
        );
        let (config, default) = if self.provider == "claude" {
            ("CLAUDE_CONFIG_DIR", ".claude")
        } else {
            ("CODEX_HOME", ".codex")
        };
        let home = env::home_dir().context("workspace-write requires a home directory")?;
        outside(self.workspace, &home)?;
        let config = env::var_os(config)
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(default));
        outside(self.workspace, &config)?;
        if let Some(dir) = env::var_os("XDG_CONFIG_HOME") {
            outside(self.workspace, Path::new(&dir))?;
        }
        let mut cmd = if self.provider == "claude" {
            confined(program, self.workspace)?
        } else {
            Command::new(program)
        };
        super::prepare(&mut cmd, self.home, self.workspace, self.id);
        Ok(cmd)
    }
}

fn minimum(provider: &str) -> semver::Version {
    if provider == "claude" {
        semver::Version::new(2, 1, 353)
    } else {
        semver::Version::new(0, 179, 0)
    }
}

fn compatible(provider: &str, version: &str) -> bool {
    let number = if provider == "claude" {
        version.strip_suffix(" (Claude Code)")
    } else {
        version.strip_prefix("codex-cli ")
    };
    number
        .and_then(|v| semver::Version::parse(v).ok())
        .is_some_and(|v| v >= minimum(provider))
}

// kill_on_drop reaches only the direct child, not commands started by a sandbox.
struct Group(Child);

// A group that still exists after this many signals, one per millisecond, is left alone.
#[cfg(unix)]
const STOP_ROUNDS: u32 = 1000;

// macOS can miss a process that is being forked when its group is signaled, so one signal is
// not enough. Once the child is reaped, the group exists only while a process is left in it.
#[cfg(unix)]
impl Drop for Group {
    fn drop(&mut self) {
        let Some(id) = self.0.id() else { return };
        for _ in 0..STOP_ROUNDS {
            let stopped = unsafe { libc::kill(-(id as libc::pid_t), libc::SIGKILL) } == -1
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
            if stopped {
                return;
            }
            let _ = self.0.try_wait();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

async fn probe(cmd: &mut Command) -> Result<String> {
    #[cfg(unix)]
    cmd.process_group(0);
    timeout(Duration::from_secs(10), async {
        let mut child = Group(
            cmd.stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?,
        );
        let mut output = String::new();
        let size = child
            .0
            .stdout
            .take()
            .context("missing probe output")?
            .take(4097)
            .read_to_string(&mut output)
            .await?;
        ensure!(size <= 4096, "provider or sandbox probe output too large");
        let status = child.0.wait().await?;
        ensure!(status.success(), "provider or sandbox probe failed");
        Ok(output)
    })
    .await
    .context("workspace-write probe timed out")?
}

fn codex_policy(cmd: &mut Command) {
    for setting in [
        r#"approval_policy="never""#,
        r#"approvals_reviewer="user""#,
        "sandbox_workspace_write.exclude_slash_tmp=true",
        "sandbox_workspace_write.exclude_tmpdir_env_var=true",
        "sandbox_workspace_write.network_access=false",
        "sandbox_workspace_write.writable_roots=[]",
    ] {
        cmd.args(["-c", setting]);
    }
}

struct ProbeFiles(Vec<PathBuf>);

impl Drop for ProbeFiles {
    fn drop(&mut self) {
        for file in &self.0 {
            let _ = fs::remove_file(file);
        }
    }
}

impl Writer<'_> {
    pub(super) async fn preflight(&self) -> Result<()> {
        let unsupported = || {
            format!(
                "unsupported {} version for workspace-write (requires {} or newer)",
                self.provider,
                minimum(self.provider)
            )
        };
        let version = probe(self.command()?.arg("--version"))
            .await
            .with_context(unsupported)?;
        ensure!(compatible(self.provider, version.trim()), unsupported());
        self.boundary().await
    }

    async fn boundary(&self) -> Result<()> {
        let home = env::home_dir().context("workspace-write requires a home directory")?;
        let parent = self.workspace.parent().context("workspace has no parent")?;
        let mut denied = Vec::new();
        for dir in [parent, &home, Path::new("/tmp"), &env::temp_dir()] {
            if let Ok(dir) = dir.canonicalize()
                && !dir.starts_with(self.workspace)
                && !denied.contains(&dir)
            {
                denied.push(dir);
            }
        }
        let name = format!(".agent-mesh-probe-{}", crate::store::uuid());
        let inside = self.workspace.join(&name);
        let mut files: Vec<_> = denied.iter().map(|dir| dir.join(&name)).collect();
        files.push(inside.clone());
        let files = ProbeFiles(files);

        let shell = Path::new("/bin/sh");
        let mut cmd = if self.provider == "claude" {
            self.launch(shell)?
        } else {
            let mut cmd = self.command()?;
            cmd.args(["sandbox", "-c", r#"sandbox_mode="workspace-write""#]);
            codex_policy(&mut cmd);
            cmd.arg("--").arg(shell);
            cmd
        };
        // The worktree comes last, so its file shows that every other write was tried.
        cmd.args(["-c", r#"set -C; for file do true > "$file"; done"#, "sh"])
            .args(&files.0);
        let result = probe(&mut cmd).await;
        for (dir, file) in denied.iter().zip(&files.0) {
            ensure!(
                !file.exists(),
                "{} sandbox allowed a write outside the workspace in {}",
                self.provider,
                dir.display()
            );
        }
        result
            .and_then(|_| {
                ensure!(inside.exists(), "the sandbox check did not write its file");
                Ok(())
            })
            .with_context(|| {
                format!(
                    "{} sandbox unavailable or not writable in {}",
                    self.provider,
                    self.workspace.display()
                )
            })
    }
}

#[cfg(target_os = "macos")]
fn confined(program: &Path, workspace: &Path) -> Result<Command> {
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    cmd.arg("-D")
        .arg(format!("ROOT={}", workspace.display()))
        .args([
            "-p",
            r#"(version 1)
        (allow default)
        (deny file-write*)
        (allow file-write* (subpath (param "ROOT")) (literal "/dev/null"))"#,
        ])
        .arg(program);
    Ok(cmd)
}

#[cfg(target_os = "linux")]
fn confined(program: &Path, workspace: &Path) -> Result<Command> {
    use std::{
        io,
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
    };

    // Landlock ABI 3 first covers truncate. Handle WRITE_FILE and REMOVE_DIR
    // through TRUNCATE, including cross-directory links and renames.
    const WRITE: u64 = (1 << 1) | (((1 << 15) - 1) & !15);
    #[repr(C, packed)]
    struct PathBeneath {
        allowed_access: u64,
        parent_fd: i32,
    }

    let mut cmd = Command::new(program);
    let root = fs::File::open(workspace)?;
    // The ABI accepts a single u64 ruleset field. The kernel copies each
    // attribute before return and the child inherits the ruleset FD until exec.
    unsafe {
        let abi = libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<u64>(),
            0,
            1,
        );
        ensure!(
            abi >= 3,
            "Claude workspace-write requires Linux Landlock ABI 3 or newer"
        );
        let fd = libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &WRITE,
            size_of::<u64>(),
            0,
        );
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        let rules = OwnedFd::from_raw_fd(fd as i32);
        let path = PathBeneath {
            allowed_access: WRITE,
            parent_fd: root.as_raw_fd(),
        };
        if libc::syscall(libc::SYS_landlock_add_rule, rules.as_raw_fd(), 1, &path, 0) < 0 {
            return Err(io::Error::last_os_error().into());
        }
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) < 0
                || libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0) < 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(cmd)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn confined(_: &Path, _: &Path) -> Result<Command> {
    anyhow::bail!("workspace-write is unsupported on this platform")
}

pub(super) fn configure_write(cmd: &mut Command, provider: &str) {
    if provider == "claude" {
        cmd.args([
            "-p",
            "--output-format",
            "json",
            "--restricted",
            "--strict-mcp-config",
            "--permission-mode",
            "acceptEdits",
            "--permission-prompts",
            "none",
            "--tools",
            "Read,Glob,Grep,Edit,Write,WebSearch",
            "--allowedTools",
            "WebSearch",
            "--settings",
            r#"{"permissions":{"blockWritesOutsideWorkingDirectories":true}}"#,
            "--no-session-persistence",
        ]);
    } else {
        cmd.args([
            "-a",
            "never",
            "exec",
            "--sandbox",
            "workspace-write",
            "--ignore-user-config",
            "--ignore-rules",
            "--disable",
            "hooks",
            "--disable",
            "plugins",
            "--ephemeral",
            "--json",
        ]);
        codex_policy(cmd);
    }
}

impl Writer<'_> {
    pub(super) fn agent(&self) -> Result<super::Adapter> {
        let native = super::native::Native::one_shot(self.provider, self.command()?);
        Ok(super::Adapter::Native(Box::new(native)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // macOS can miss a process that is being forked when a signal goes to its group.
    #[cfg(unix)]
    #[test]
    fn stopping_a_group_reaches_a_command_that_is_forking() {
        const TRIALS: u64 = 200;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _context = runtime.enter();
        let dir = tempfile::tempdir().unwrap();
        let escaped: Vec<_> = (0..TRIALS)
            .map(|trial| {
                let started = dir.path().join(format!("started-{trial}"));
                let escaped = dir.path().join(format!("escaped-{trial}"));
                let script = format!(
                    ": > '{}'\n(sleep 1 && : > '{}') &\nwait\n",
                    started.display(),
                    escaped.display()
                );
                let child = Command::new("/bin/sh")
                    .args(["-c", &script])
                    .process_group(0)
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
                let group = Group(child);
                while !started.exists() {
                    std::hint::spin_loop();
                }
                let fork = std::time::Instant::now() + Duration::from_micros(trial % 8 * 40);
                while std::time::Instant::now() < fork {
                    std::hint::spin_loop();
                }
                drop(group);
                escaped
            })
            .collect();
        std::thread::sleep(Duration::from_millis(1500));
        let escaped = escaped.iter().filter(|file| file.exists()).count();
        assert_eq!(escaped, 0, "of {TRIALS} stopped commands");
    }

    #[test]
    fn reject_unknown_or_ambiguous_versions() {
        for v in ["2.1.353", "2.2.0", "3.0.0"] {
            assert!(compatible("claude", &format!("{v} (Claude Code)")), "{v}");
        }
        for v in ["0.179.0", "0.180.0-alpha.1", "0.180.0", "1.0.0"] {
            assert!(compatible("codex", &format!("codex-cli {v}")), "{v}");
        }
        for v in [
            "0.179.0",
            "codex-cli 0.178.0",
            "codex-cli 0.179.0-dev",
            "codex-cli 0.179.0\nextra",
            "2.1.352 (Claude Code)",
            "2.1.353-beta (Claude Code)",
        ] {
            assert!(!compatible("codex", v));
            assert!(!compatible("claude", v));
        }
    }

    #[cfg(unix)]
    #[test]
    fn reject_nested_roots_symlink_markers_and_changed_bindings() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        let work = dir.join("work");
        let git = work.join(".git");
        let exe = dir.join("program");
        fs::create_dir_all(work.join("nested")).unwrap();
        fs::write(&exe, "").unwrap();
        assert!(Binding::new(&work, &exe, &dir).is_err());
        std::os::unix::fs::symlink(&dir, &git).unwrap();
        assert!(Binding::new(&work, &exe, &dir).is_err());
        fs::remove_file(&git).unwrap();
        fs::create_dir(&git).unwrap();
        assert!(Binding::new(&work.join("nested"), &exe, &dir).is_err());
        assert!(Binding::new(&work, &exe, &work.join("state")).is_err());
        let original = Binding::new(&work, &exe, &dir).unwrap();
        fs::rename(&exe, work.join("local")).unwrap();
        assert!(Binding::new(&work, &work.join("local"), &dir).is_err());
        fs::write(&exe, "").unwrap();
        assert_ne!(original, Binding::new(&work, &exe, &dir).unwrap());
    }

    #[test]
    fn write_commands_are_ephemeral_and_have_no_extra_roots() {
        for provider in ["claude", "codex"] {
            let mut cmd = Command::new(provider);
            configure_write(&mut cmd, provider);
            let args: Vec<_> = cmd
                .as_std()
                .get_args()
                .map(|s| s.to_str().unwrap())
                .collect();
            if provider == "claude" {
                assert_eq!(
                    args,
                    [
                        "-p",
                        "--output-format",
                        "json",
                        "--restricted",
                        "--strict-mcp-config",
                        "--permission-mode",
                        "acceptEdits",
                        "--permission-prompts",
                        "none",
                        "--tools",
                        "Read,Glob,Grep,Edit,Write,WebSearch",
                        "--allowedTools",
                        "WebSearch",
                        "--settings",
                        r#"{"permissions":{"blockWritesOutsideWorkingDirectories":true}}"#,
                        "--no-session-persistence",
                    ]
                );
            } else {
                assert_eq!(
                    args,
                    [
                        "-a",
                        "never",
                        "exec",
                        "--sandbox",
                        "workspace-write",
                        "--ignore-user-config",
                        "--ignore-rules",
                        "--disable",
                        "hooks",
                        "--disable",
                        "plugins",
                        "--ephemeral",
                        "--json",
                        "-c",
                        r#"approval_policy="never""#,
                        "-c",
                        r#"approvals_reviewer="user""#,
                        "-c",
                        "sandbox_workspace_write.exclude_slash_tmp=true",
                        "-c",
                        "sandbox_workspace_write.exclude_tmpdir_env_var=true",
                        "-c",
                        "sandbox_workspace_write.network_access=false",
                        "-c",
                        "sandbox_workspace_write.writable_roots=[]",
                    ]
                );
            }
        }
    }
}
