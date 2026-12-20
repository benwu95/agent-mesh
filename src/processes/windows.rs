use super::{Entry, Table, retain_local, windows_provider};
use crate::windows_identity::user_sid;
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process,
};
use windows_sys::Win32::{
    Foundation::{ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            GetCurrentProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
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
        let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if raw.is_null() {
            return false;
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        session(pid).ok() == Some(login)
            && user_sid(handle.as_raw_handle()).is_ok_and(|owner| owner == sid)
            && (entry.provider.is_none()
                || image_provider(handle.as_raw_handle()) == entry.provider)
    });
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_includes_the_calling_test_process() {
        let table = snapshot().unwrap();
        assert!(table.contains_key(&process::id()));
    }
}
