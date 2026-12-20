use super::{Entry, Lifetime, Table, retain_local, windows_provider};
use crate::windows_identity::user_sid;
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process,
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, FILETIME, HANDLE, INVALID_HANDLE_VALUE,
        STILL_ACTIVE,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, OpenProcess,
            PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
    },
};

fn session(pid: u32) -> io::Result<u32> {
    let mut value = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut value) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(value)
}

fn open(pid: u32) -> io::Result<OwnedHandle> {
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

pub(super) fn gone(pid: u32) -> bool {
    open(pid).is_err_and(|e| e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32))
}

fn lifetime(handle: HANDLE) -> Option<Lifetime> {
    let [mut creation, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    if unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let mut status = 0;
    if unsafe { GetExitCodeProcess(handle, &mut status) } == 0 {
        return None;
    }
    if status != STILL_ACTIVE as u32 {
        return Some(Lifetime::Exited);
    }
    let ticks = (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime);
    Some(Lifetime::Started(ticks.to_string()))
}

fn image_provider(handle: HANDLE) -> Option<&'static str> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut len)
    } == 0
    {
        return None;
    }
    windows_provider(&String::from_utf16_lossy(&path[..len as usize]))
}

pub(super) fn snapshot() -> anyhow::Result<Table> {
    let me = process::id();
    let sid = user_sid(unsafe { GetCurrentProcess() })?;
    let login = session(me)?;
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error().into());
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut item = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut table = Table::new();
    let mut ok = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut item) };
    while ok != 0 {
        let name = item.szExeFile.split(|c| *c == 0).next().unwrap_or_default();
        table.insert(
            item.th32ProcessID,
            Entry {
                lifetime: None,
                parent: item.th32ParentProcessID,
                tty: String::new(),
                provider: windows_provider(&String::from_utf16_lossy(name)),
            },
        );
        ok = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut item) };
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
        return Err(error.into());
    }
    retain_local(&mut table, me, |pid, entry| {
        let Ok(handle) = open(pid) else { return false };
        let raw = handle.as_raw_handle();
        if session(pid).ok() != Some(login)
            || user_sid(raw).ok().as_ref() != Some(&sid)
            || (entry.provider.is_some() && image_provider(raw) != entry.provider)
        {
            return false;
        }
        entry.lifetime = lifetime(raw);
        true
    });
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_includes_the_calling_test_process() {
        let table = snapshot().unwrap();
        assert!(matches!(
            table[&process::id()].lifetime,
            Some(Lifetime::Started(_))
        ));
    }
}
