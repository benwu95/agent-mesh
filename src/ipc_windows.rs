pub use crate::windows_identity::{create_home, is_private};
use crate::windows_identity::{current_sid, user_sid, with_private_acl};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::Path,
    process::Command,
    time::Duration,
};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_BROKEN_PIPE, ERROR_NO_DATA, ERROR_PIPE_BUSY, HANDLE_FLAG_INHERIT,
        SetHandleInformation,
    },
    Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType},
    System::{
        Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW},
        Threading::{CREATE_NO_WINDOW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

pub type Client = NamedPipeClient;
pub type Server = NamedPipeServer;

fn name(home: &Path) -> io::Result<String> {
    let mut hash = DefaultHasher::new();
    home.canonicalize()?.hash(&mut hash);
    Ok(format!(
        r"\\.\pipe\agent-mesh-{}-{:016x}",
        current_sid()?,
        hash.finish()
    ))
}

pub fn running(home: &Path) -> bool {
    let Ok(path) = name(home) else { return false };
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    unsafe { WaitNamedPipeW(wide.as_ptr(), 1) != 0 }
}

pub fn background(cmd: &mut Command) -> io::Result<()> {
    // Stdio::null replaces the child's standard streams but CreateProcess can still
    // inherit the original pipe handles, keeping the caller's capture open.
    for handle in [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ] {
        if unsafe { GetFileType(handle) } == FILE_TYPE_PIPE
            && unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) } == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Some(root) = std::env::var_os("SystemRoot") {
        cmd.current_dir(root);
    }
    Ok(())
}

fn verify_server(client: &Client) -> io::Result<()> {
    let mut pid = 0;
    if unsafe { GetNamedPipeServerProcessId(client.as_raw_handle(), &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let _handle = unsafe { OwnedHandle::from_raw_handle(process) };
    if user_sid(process)? != current_sid()? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unexpected pipe server owner",
        ));
    }
    Ok(())
}

pub async fn connect(home: &Path) -> io::Result<Client> {
    let path = name(home)?;
    for _ in 0..100 {
        match ClientOptions::new().open(&path) {
            Ok(client) => {
                verify_server(&client)?;
                return Ok(client);
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "agent-mesh pipe is busy",
    ))
}

pub struct Listener {
    path: String,
    next: Server,
}

fn create(path: &str, first: bool) -> io::Result<Server> {
    with_private_acl(false, |attrs| unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(path, std::ptr::from_mut(attrs).cast())
    })
}

impl Listener {
    pub fn bind(home: &Path) -> io::Result<Self> {
        let path = name(home)?;
        Ok(Self {
            next: create(&path, true)?,
            path,
        })
    }

    pub async fn accept(&mut self) -> io::Result<Server> {
        loop {
            let connected = self.next.connect().await;
            let current = std::mem::replace(&mut self.next, create(&self.path, false)?);
            match connected {
                Ok(()) => return Ok(current),
                Err(e)
                    if matches!(
                        e.raw_os_error().map(|v| v as u32),
                        Some(ERROR_NO_DATA | ERROR_BROKEN_PIPE)
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

pub async fn terminate() -> io::Result<()> {
    tokio::signal::windows::ctrl_break()?.recv().await;
    Ok(())
}
