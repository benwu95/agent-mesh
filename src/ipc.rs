use std::{
    fs, io,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, PermissionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tokio::net::{UnixListener, UnixStream};

pub type Client = UnixStream;
pub type Server = UnixStream;

pub fn create_home(home: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(home)
}

pub fn is_private(home: &Path) -> io::Result<bool> {
    let meta = home.symlink_metadata()?;
    Ok(meta.is_dir() && meta.permissions().mode() & 0o077 == 0)
}

pub fn running(home: &Path) -> bool {
    home.join("agent.sock").exists()
}

pub fn spawn_daemon(home: &Path) -> io::Result<impl FnMut() -> io::Result<bool>> {
    let mut child = Command::new(std::env::current_exe()?)
        .current_dir("/")
        .process_group(0)
        .arg("--home")
        .arg(home)
        .args(["daemon", "--on-demand"])
        .env_remove("AGENT_ID")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(move || Ok(child.try_wait()?.is_some()))
}

pub async fn connect(home: &Path) -> io::Result<Client> {
    UnixStream::connect(home.join("agent.sock")).await
}

pub struct Listener(UnixListener, PathBuf);
impl Listener {
    pub fn bind(home: &Path) -> io::Result<Self> {
        let path = home.join("agent.sock");
        if let Ok(m) = path.symlink_metadata() {
            if !m.file_type().is_socket() {
                return Err(io::Error::other("unexpected file at socket path"));
            }
            fs::remove_file(&path)?;
        }
        Ok(Self(UnixListener::bind(&path)?, path))
    }

    pub async fn accept(&mut self) -> io::Result<Server> {
        self.0.accept().await.map(|(stream, _)| stream)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.1);
    }
}

pub async fn terminate() -> io::Result<()> {
    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?
        .recv()
        .await;
    Ok(())
}
