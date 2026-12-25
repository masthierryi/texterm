//! The Keychain of macOS, by the C functions it has had since the beginning: they are
//! marked as old by Apple and still there, and need no Core Foundation dictionaries.
//! The entries appear in Keychain Access under the service `texterm`.
use std::{ffi::c_void, ptr::null_mut};

const SERVICE: &str = "texterm";
const NOT_FOUND: i32 = -25300;
type Item = *mut c_void;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecKeychainFindGenericPassword(
        keychain: *mut c_void,
        service_size: u32,
        service: *const u8,
        account_size: u32,
        account: *const u8,
        size: *mut u32,
        data: *mut *mut u8,
        item: *mut Item,
    ) -> i32;
    fn SecKeychainAddGenericPassword(
        keychain: *mut c_void,
        service_size: u32,
        service: *const u8,
        account_size: u32,
        account: *const u8,
        size: u32,
        data: *const u8,
        item: *mut Item,
    ) -> i32;
    fn SecKeychainItemFreeContent(attributes: *mut c_void, data: *mut u8) -> i32;
    fn SecKeychainItemDelete(item: Item) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(item: Item);
}

/// `Ok(false)` when there is no such item.
fn outcome(status: i32) -> Result<bool, String> {
    match status {
        0 => Ok(true),
        NOT_FOUND => Ok(false),
        code => Err(format!("Keychain: error {code}")),
    }
}

fn find(name: &str) -> Result<Option<(Vec<u8>, Item)>, String> {
    let (mut size, mut data, mut item) = (0, null_mut(), null_mut());
    let status = unsafe {
        SecKeychainFindGenericPassword(
            null_mut(),
            SERVICE.len() as u32,
            SERVICE.as_ptr(),
            name.len() as u32,
            name.as_ptr(),
            &mut size,
            &mut data,
            &mut item,
        )
    };
    if !outcome(status)? {
        return Ok(None);
    }
    let bytes = unsafe {
        let bytes = match data.is_null() {
            true => Vec::new(),
            false => std::slice::from_raw_parts(data, size as usize).to_vec(),
        };
        SecKeychainItemFreeContent(null_mut(), data);
        bytes
    };
    Ok(Some((bytes, item)))
}

pub fn read(name: &str) -> Result<Option<String>, String> {
    Ok(find(name)?.and_then(|(bytes, item)| {
        unsafe { CFRelease(item) };
        String::from_utf8(bytes).ok()
    }))
}

pub fn write(name: &str, value: &str) -> Result<(), String> {
    remove(name)?;
    let status = unsafe {
        SecKeychainAddGenericPassword(
            null_mut(),
            SERVICE.len() as u32,
            SERVICE.as_ptr(),
            name.len() as u32,
            name.as_ptr(),
            value.len() as u32,
            value.as_ptr(),
            null_mut(),
        )
    };
    outcome(status).map(|_| ())
}

pub fn remove(name: &str) -> Result<(), String> {
    let Some((_, item)) = find(name)? else {
        return Ok(());
    };
    let status = unsafe {
        let status = SecKeychainItemDelete(item);
        CFRelease(item);
        status
    };
    outcome(status).map(|_| ())
}
