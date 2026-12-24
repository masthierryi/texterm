//! Acha os programas que a pessoa instala: Pandoc, Typst e motores de PDF.
//!
//! Um programa aberto antes de o instalador terminar tem o PATH antigo, e no Mac um
//! aplicativo nunca recebe o do terminal; por isso as pastas de costume também contam.
use std::{
    env,
    path::{Path, PathBuf},
};

/// `chosen` é o que as configurações dizem: um programa, a pasta dele ou nada.
pub fn find(name: &str, chosen: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    let chosen = chosen.trim();
    if !chosen.is_empty() {
        let chosen = Path::new(chosen);
        return [chosen.to_owned(), chosen.join(&file)]
            .into_iter()
            .find(|path| runs(path));
    }
    let on_path = env::var_os("PATH").unwrap_or_default();
    let on_path: Vec<_> = env::split_paths(&on_path).collect();
    let find = |folders: Vec<PathBuf>| {
        folders
            .into_iter()
            .filter(|folder| folder.is_absolute())
            .map(|folder| folder.join(&file))
            .find(|path| runs(path))
    };
    find(on_path)
        .or_else(|| find(usual_folders(name)))
        .or_else(|| find(new_path()))
}

fn runs(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    path.is_file()
}

fn usual_folders(name: &str) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let mut add = |variable: &str, inside: &[&str]| {
        if let Some(base) = env::var_os(variable).filter(|base| !base.is_empty()) {
            folders.extend(inside.iter().map(|folder| Path::new(&base).join(folder)));
        }
    };
    if cfg!(windows) {
        // O Pandoc se instala para um ou para todos; os outros são gerenciadores de
        // pacotes.
        add("LOCALAPPDATA", &["Pandoc", "Microsoft\\WinGet\\Links"]);
        add("LOCALAPPDATA", &["Programs", "Programs\\Typst"]);
        for variable in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            add(variable, &["Pandoc", "Typst", "wkhtmltopdf\\bin", name]);
        }
        add("ProgramData", &["chocolatey\\bin", "scoop\\shims"]);
        add("USERPROFILE", &["scoop\\shims", ".cargo\\bin"]);
    } else {
        add("HOME", &[".local/bin", ".cargo/bin", "bin"]);
        for folder in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/Library/TeX/texbin",
            "/snap/bin",
            "/usr/bin",
        ] {
            folders.push(folder.into());
        }
    }
    folders
}

/// O PATH que o Windows dá aos programas abertos daqui em diante.
#[cfg(windows)]
fn new_path() -> Vec<PathBuf> {
    use std::os::windows::process::CommandExt;
    let machine = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
    let mut folders = Vec::new();
    for key in [r"HKCU\Environment", machine] {
        let output = std::process::Command::new("reg")
            .args(["query", key, "/v", "Path"])
            .creation_flags(0x0800_0000)
            .output();
        if let Ok(output) = output {
            let text = String::from_utf8_lossy(&output.stdout);
            folders.extend(registry_folders(&text, |name| env::var(name).ok()));
        }
    }
    folders
}
#[cfg(not(windows))]
fn new_path() -> Vec<PathBuf> {
    Vec::new()
}

/// Lê `    Path    REG_EXPAND_SZ    %USERPROFILE%\bin;C:\b`.
#[cfg(any(windows, test))]
fn registry_folders(text: &str, variable: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let value = text.lines().find_map(|line| {
        let at = line.find("REG_")?;
        line[at..].split_once(char::is_whitespace)
    });
    let value = value.map_or("", |(_, value)| value.trim());
    let folders = value.split(';').filter(|folder| !folder.trim().is_empty());
    folders
        .map(|folder| {
            let mut full = String::new();
            for (i, piece) in folder.split('%').enumerate() {
                match variable(piece).filter(|_| i % 2 == 1) {
                    Some(known) => full.push_str(&known),
                    None => full.push_str(piece),
                }
            }
            full.trim().into()
        })
        .collect()
}

#[test]
fn a_new_windows_path_is_read_from_the_registry() {
    let text = "\r\nHKEY_CURRENT_USER\\Environment\r\n    Path    REG_EXPAND_SZ    %USERPROFILE%\\bin;C:\\Pandoc ç\\;;\r\n\r\n";
    let folders = registry_folders(text, |name| {
        (name == "USERPROFILE").then(|| "C:\\Users\\Zé 🙂".to_owned())
    });
    let expected = ["C:\\Users\\Zé 🙂\\bin", "C:\\Pandoc ç\\"].map(PathBuf::from);
    assert_eq!(folders, expected);
}

#[test]
#[cfg(unix)]
fn a_chosen_program_comes_first() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("ação 🙂");
    std::fs::write(&program, "").unwrap();
    assert_eq!(find("ação 🙂", &program.to_string_lossy()), None);
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    for chosen in [&program, &folder.path().to_owned()] {
        assert_eq!(
            find("ação 🙂", &chosen.to_string_lossy()).as_ref(),
            Some(&program)
        );
    }
    assert!(find("texterm-missing-program", "").is_none());
    assert!(find("sh", "").is_some());
}
