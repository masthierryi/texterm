//! The Credential Manager of Windows, which encrypts with the login of the person.
//! The entries appear in Control Panel > Credential Manager as `texterm/…`.
//! In: a name and a secret. Out: the same secret on the next opening.
use windows_sys::Win32::{
    Foundation::{ERROR_NOT_FOUND, GetLastError},
    Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    },
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn target(name: &str) -> Vec<u16> {
    wide(&format!("texterm/{name}"))
}

/// `Ok(false)` when there is no such credential.
fn outcome(worked: i32) -> Result<bool, String> {
    if worked != 0 {
        return Ok(true);
    }
    match unsafe { GetLastError() } {
        ERROR_NOT_FOUND => Ok(false),
        code => Err(format!("Credential Manager: error {code}")),
    }
}

pub fn read(name: &str) -> Result<Option<String>, String> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    if !outcome(unsafe { CredReadW(target(name).as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) })? {
        return Ok(None);
    }
    // Windows gives a pointer to its own memory, valid until `CredFree`.
    let Some(credential) = (unsafe { found.as_ref() }) else {
        return Err("Credential Manager: missing credential pointer".into());
    };
    let bytes = unsafe {
        let size = credential.CredentialBlobSize as usize;
        let bytes = match size {
            0 => Vec::new(),
            _ if credential.CredentialBlob.is_null() || size > isize::MAX as usize => {
                CredFree(found.cast());
                return Err("Credential Manager: invalid credential blob".into());
            }
            _ => std::slice::from_raw_parts(credential.CredentialBlob, size).to_vec(),
        };
        CredFree(found.cast());
        bytes
    };
    Ok(String::from_utf8(bytes).ok())
}

pub fn write(name: &str, value: &str) -> Result<(), String> {
    let (mut target, mut user) = (target(name), wide("texterm"));
    let mut value = value.as_bytes().to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlobSize: value.len() as u32,
        CredentialBlob: value.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..unsafe { std::mem::zeroed() }
    };
    outcome(unsafe { CredWriteW(&credential, 0) }).map(|_| ())
}

pub fn remove(name: &str) -> Result<(), String> {
    outcome(unsafe { CredDeleteW(target(name).as_ptr(), CRED_TYPE_GENERIC, 0) }).map(|_| ())
}
