use std::{
    ffi::c_void,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{addr_of, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HANDLE, LocalFree},
    Security::{
        ACCESS_ALLOWED_ACE, ACL,
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
        },
        DACL_SECURITY_INFORMATION, GetAce, GetTokenInformation, OWNER_SECURITY_INFORMATION,
        SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    Storage::FileSystem::{CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT},
    System::{
        SystemServices::ACCESS_ALLOWED_ACE_TYPE,
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}

fn sid_string(sid: *mut c_void) -> io::Result<String> {
    let mut encoded = null_mut();
    if unsafe { ConvertSidToStringSidW(sid, &mut encoded) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _allocation = Local(encoded.cast());
    // ConvertSidToStringSidW returns a NUL-terminated string allocated by LocalAlloc.
    let mut len = 0;
    unsafe {
        while *encoded.add(len) != 0 {
            len += 1;
        }
        Ok(String::from_utf16_lossy(std::slice::from_raw_parts(
            encoded, len,
        )))
    }
}

pub fn user_sid(process: HANDLE) -> io::Result<String> {
    let mut token = null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _token = unsafe { OwnedHandle::from_raw_handle(token) };
    // TokenUser contains an aligned header and a variable length SID (at most 68 bytes).
    let mut buf = [0usize; 32];
    let mut size = 0;
    if unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as u32,
            &mut size,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    sid_string(unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid })
}

pub fn current_sid() -> io::Result<String> {
    user_sid(unsafe { GetCurrentProcess() })
}

pub fn with_private_acl<T>(
    directory: bool,
    create: impl FnOnce(&mut SECURITY_ATTRIBUTES) -> io::Result<T>,
) -> io::Result<T> {
    let sid = current_sid()?;
    let inherit = if directory { "OICI" } else { "" };
    let sddl: Vec<u16> = format!("O:{sid}D:P(A;{inherit};GA;;;{sid})\0")
        .encode_utf16()
        .collect();
    let mut descriptor = null_mut();
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let _allocation = Local(descriptor);
    create(&mut SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    })
}

pub(crate) fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

pub fn create_home(path: &Path) -> io::Result<()> {
    let path = std::path::absolute(path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    with_private_acl(true, |attrs| {
        if unsafe { CreateDirectoryW(wide(&path).as_ptr(), attrs) } == 0 {
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::AlreadyExists {
                return Err(err);
            }
        }
        Ok(())
    })
}

pub fn is_private(path: &Path) -> io::Result<bool> {
    use std::os::windows::fs::MetadataExt;
    let meta = path.symlink_metadata()?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Ok(false);
    }
    let mut owner = null_mut();
    let mut acl: *mut ACL = null_mut();
    let mut descriptor = null_mut();
    let result = unsafe {
        GetNamedSecurityInfoW(
            wide(path).as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        )
    };
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    let _allocation = Local(descriptor);
    let sid = current_sid()?;
    if acl.is_null() || owner.is_null() || sid_string(owner)? != sid {
        return Ok(false);
    }
    // A pre-existing directory must not grant unrelated accounts access to Mesh state.
    for index in 0..unsafe { (*acl).AceCount } {
        let mut ptr = null_mut();
        if unsafe { GetAce(acl, index.into(), &mut ptr) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let ace = ptr.cast::<ACCESS_ALLOWED_ACE>();
        if unsafe { (*ace).Header.AceType as u32 } != ACCESS_ALLOWED_ACE_TYPE {
            return Ok(false);
        }
        let trustee = sid_string(unsafe { addr_of!((*ace).SidStart).cast_mut().cast() })?;
        if trustee != sid && !matches!(trustee.as_str(), "S-1-5-18" | "S-1-5-32-544") {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_private_and_creation_is_idempotent() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("私有 state");
        for _ in 0..2 {
            create_home(&home).unwrap();
            assert!(is_private(&home).unwrap());
        }
        let state = home.join("state");
        std::fs::write(&state, b"private").unwrap();
        assert!(!is_private(&state).unwrap());
    }
}
