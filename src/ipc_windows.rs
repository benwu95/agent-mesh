pub use crate::windows_identity::{create_home, is_private};
use crate::windows_identity::{current_sid, user_sid, with_private_acl};
use std::{
    env,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::null,
    time::Duration,
};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows_sys::Win32::{
    Foundation::{ERROR_BROKEN_PIPE, ERROR_NO_DATA, ERROR_PIPE_BUSY, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW},
        Threading::{
            CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, OpenProcess,
            PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
            WaitForSingleObject,
        },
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

fn daemon_environment(home: &Path) -> Vec<u16> {
    let mut vars: Vec<_> = env::vars_os()
        .filter(|(key, _)| {
            !key.eq_ignore_ascii_case("AGENT_ID") && !key.eq_ignore_ascii_case("AGENT_HOME")
        })
        .collect();
    vars.push(("AGENT_HOME".into(), home.as_os_str().into()));
    vars.sort_by_cached_key(|(key, _)| key.to_ascii_uppercase());
    let mut block = Vec::new();
    for (key, value) in vars {
        block.extend(key.encode_wide());
        block.push(b'=' as u16);
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

pub fn spawn_daemon(home: &Path) -> io::Result<impl FnMut() -> io::Result<bool>> {
    // A shell can pass additional duplicates of its output pipe. Replacing only
    // the three standard streams leaves the shell waiting for EOF until shutdown.
    let exe = env::current_exe()?;
    let root = env::var_os("SystemRoot").ok_or_else(|| io::Error::other("SystemRoot is unset"))?;
    let mut command: Vec<_> = "agent-mesh daemon --on-demand"
        .encode_utf16()
        .chain([0])
        .collect();
    let environment = daemon_environment(home);
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    // Use the absolute image path and a fixed command line. The selected home
    // travels in the double-NUL-terminated environment, never through a shell.
    let created = unsafe {
        CreateProcessW(
            crate::windows_identity::wide(&exe).as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            environment.as_ptr().cast(),
            crate::windows_identity::wide(Path::new(&root)).as_ptr(),
            &startup,
            &mut info,
        )
    };
    if created == 0 {
        return Err(io::Error::last_os_error());
    }
    let _thread = unsafe { OwnedHandle::from_raw_handle(info.hThread) };
    let process = unsafe { OwnedHandle::from_raw_handle(info.hProcess) };
    Ok(
        move || match unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        },
    )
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
