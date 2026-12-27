//! O que se pede ao sistema: abrir um arquivo, mostrá-lo na pasta, escolher outro.
//!
//! Ideia central: um lugar só para cada diferença entre os sistemas, e nenhum
//! caminho passa por um interpretador de comandos. Entra: um caminho ou endereço.
//! Sai: o programa do sistema aberto, ou a janela de arquivos com o dono certo.
use std::{io, path::Path, process::Command};

/// Abre um arquivo no programa padrão dele.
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
        // O nome termina em zero e vive até o fim da chamada.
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

/// Mostra um arquivo no gerenciador do sistema.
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
    // O Linux não tem um jeito comum de selecionar um arquivo; abre-se a pasta.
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

/// Em testes sem janela, pedir um arquivo equivale a cancelar o seletor.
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
        // Só na linha da janela, entre a instalação da subclasse e o WM_NCDESTROY.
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
