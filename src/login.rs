use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::{OpenOptionsExt, symlink},
    path::{Path, PathBuf},
};

const LABEL: &str = "io.github.benwu95.agent-mesh";

fn render(mac: bool, exe: &Path, home: &Path) -> Result<String> {
    let path = |p: &Path| -> Result<String> {
        let s = p.to_str().context("login paths must be UTF-8")?;
        ensure!(
            p.is_absolute() && !s.contains(char::is_control),
            "invalid login path"
        );
        Ok(if mac {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        } else {
            s.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('%', "%%")
        })
    };
    let (exe, home) = (path(exe)?, path(home)?);
    Ok(if mac {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>{LABEL}</string>
<key>ProgramArguments</key><array>
<string>{exe}</string><string>--home</string><string>{home}</string><string>daemon</string>
</array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
        )
    } else {
        // The ':' prefix disables systemd's environment expansion for literal paths.
        format!(
            r#"[Unit]
Description=Agent Mesh daemon

[Service]
ExecStart=:"{exe}" --home "{home}" daemon

[Install]
WantedBy=default.target
"#
        )
    })
}

pub fn configure(enable: bool, home: &Path) -> Result<()> {
    let root = PathBuf::from(env::var_os("HOME").context("HOME is unset")?);
    let mac = cfg!(target_os = "macos");
    ensure!(
        mac || cfg!(target_os = "linux"),
        "unsupported login platform"
    );
    let dir = if mac {
        root.join("Library/LaunchAgents")
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| root.join(".config"))
            .join("systemd/user")
    };
    ensure!(dir.is_absolute(), "invalid login directory");
    manage(
        enable,
        mac,
        &dir,
        &env::current_exe()?,
        &home.canonicalize()?,
    )
}

fn manage(enable: bool, mac: bool, dir: &Path, exe: &Path, home: &Path) -> Result<()> {
    let unit = if mac {
        dir.join(format!("{LABEL}.plist"))
    } else {
        dir.join("agent-mesh.service")
    };
    let wants = dir.join("default.target.wants");
    let link = wants.join("agent-mesh.service");
    let body = render(mac, exe, home)?;
    let existing = unit.symlink_metadata().ok();
    let owned = existing.is_some_and(|m| {
        m.is_file() && fs::read(&unit).is_ok_and(|bytes| bytes == body.as_bytes())
    });
    let linked = !mac && fs::read_link(&link).is_ok_and(|target| target == unit);
    if !enable {
        if owned {
            if linked {
                fs::remove_file(link)?;
            }
            fs::remove_file(unit)?;
        }
        return Ok(());
    }
    if !mac {
        ensure!(
            linked || link.symlink_metadata().is_err(),
            "unmanaged login link {}",
            link.display()
        );
        fs::create_dir_all(&wants)?;
    }
    if !owned {
        fs::create_dir_all(dir)?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&unit)
            .with_context(|| {
                format!(
                    "cannot create {} without replacing an existing entry",
                    unit.display()
                )
            })?
            .write_all(body.as_bytes())?;
    }
    if !mac && !linked {
        symlink(&unit, link)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_literal_login_paths() {
        let exe = Path::new("/A & B/bin/agent-mesh");
        let home = Path::new("/a <b> \"%h\" $HOME");
        assert!(render(true,exe,home).unwrap().contains("<string>/A &amp; B/bin/agent-mesh</string><string>--home</string><string>/a &lt;b&gt; \"%h\" $HOME</string>"));
        assert!(render(false, exe, home).unwrap().contains(
            r#"ExecStart=:"/A & B/bin/agent-mesh" --home "/a <b> \"%%h\" $HOME" daemon"#
        ));
        assert!(render(false, exe, Path::new("/a\n")).is_err());
    }

    #[test]
    fn manages_only_matching_units() {
        for mac in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let exe = root.join("agent-mesh");
            let other = root.join("other");
            let run = |enable, home: &Path| manage(enable, mac, root, &exe, home);
            let unit = if mac {
                root.join(format!("{LABEL}.plist"))
            } else {
                root.join("agent-mesh.service")
            };
            let link = root.join("default.target.wants/agent-mesh.service");
            run(true, root).unwrap();
            run(true, root).unwrap();
            assert_eq!(link.exists(), !mac);
            assert!(run(true, &other).is_err());
            run(false, &other).unwrap();
            assert!(unit.exists());
            run(false, root).unwrap();
            run(false, root).unwrap();
            assert!(!unit.exists() && !link.is_symlink());
            fs::write(&unit, "unmanaged").unwrap();
            assert!(run(true, root).is_err());
            run(false, root).unwrap();
            assert_eq!(fs::read_to_string(unit).unwrap(), "unmanaged");
        }
    }
}
