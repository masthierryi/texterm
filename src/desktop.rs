//! Hands files over to the operating system.
use std::{io, path::Path, process::Command};

/// Opens a file in its default application.
pub fn open(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            UI::Shell::ShellExecuteW, UI::WindowsAndMessaging::SW_SHOWNORMAL,
        };
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // The filename buffer is null-terminated and lives through the shell call.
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

/// Shows a file in the system file manager.
pub fn reveal(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()?;
    #[cfg(target_os = "macos")]
    Command::new("open").arg("-R").arg(path).spawn()?;
    // Linux has no common way to select a file, so open its folder.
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
