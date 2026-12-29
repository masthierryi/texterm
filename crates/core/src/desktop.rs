//! What is asked of the system: to open a file, show it in its folder, choose another.
//!
//! The idea: a single place for each difference between the systems, and no path goes
//! through a command interpreter. In: a path or an address. Out: the program of the
//! system open, or the file window with the right owner.
use std::{io, path::Path, process::Command};

/// Opens a file in its default program.
pub fn open(path: &Path) -> io::Result<()> {
    if cfg!(any(test, feature = "testing")) {
        return Ok(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            UI::Shell::ShellExecuteW, UI::WindowsAndMessaging::SW_SHOWNORMAL,
        };
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // The name ends in zero and lives until the end of the call.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
    }
    #[cfg(target_os = "macos")]
    Command::new("open").arg(path).spawn()?;
    #[cfg(not(any(windows, target_os = "macos")))]
    Command::new("xdg-open").arg(path).spawn()?;
    Ok(())
}

/// Shows a file in the file manager of the system.
pub fn reveal(path: &Path) -> io::Result<()> {
    if cfg!(any(test, feature = "testing")) {
        return Ok(());
    }
    #[cfg(windows)]
    Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()?;
    #[cfg(target_os = "macos")]
    Command::new("open").arg("-R").arg(path).spawn()?;
    // Linux has no common way to select a file; the folder opens.
    #[cfg(not(any(windows, target_os = "macos")))]
    Command::new("xdg-open")
        .arg(if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        })
        .spawn()?;
    Ok(())
}

/// The file picker of the system, always over the main window. In the tests there is no
/// window: to ask for a file is to cancel.
pub fn file_dialog() -> Option<rfd::FileDialog> {
    if cfg!(any(test, feature = "testing")) {
        return None;
    }
    let dialog = rfd::FileDialog::new();
    #[cfg(windows)]
    if let Some(owner) = DIALOG_OWNER.get() {
        return Some(dialog.set_parent(&owner));
    }
    Some(dialog)
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct DialogOwner(raw_window_handle::Win32WindowHandle);
#[cfg(windows)]
impl raw_window_handle::HasDisplayHandle for DialogOwner {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}
#[cfg(windows)]
impl raw_window_handle::HasWindowHandle for DialogOwner {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        // Only on the thread of the window, between the installation of the subclass and
        // WM_NCDESTROY.
        Ok(unsafe {
            raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Win32(
                self.0,
            ))
        })
    }
}

#[cfg(windows)]
thread_local! {
    static DIALOG_OWNER: std::cell::Cell<Option<DialogOwner>> = const { std::cell::Cell::new(None) };
}

#[cfg(windows)]
pub fn set_dialog_owner(window: Option<raw_window_handle::Win32WindowHandle>) {
    DIALOG_OWNER.set(window.map(DialogOwner));
}
