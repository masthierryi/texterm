//! Finds the programs the person installs: Pandoc, Typst, PDF engines and editors of TikZ.
//!
//! A program opened before the installer finished has the old PATH, and on a Mac an
//! application never gets the one of the terminal; that is why the usual folders count
//! too.
use std::{
    env,
    path::{Path, PathBuf},
};

/// The editors of TikZ, in the order they are looked for.
const DRAWING: [&str; 4] = ["tikzit", "qtikz", "ktikz", "TikzEdt"];

/// `chosen` is what the settings say: a program, its folder or nothing.
pub fn find(name: &str, chosen: &str) -> Option<PathBuf> {
    first(&[name], chosen)
}

/// A program that comes with texterm, in the same folder.
pub fn beside(name: &str) -> Option<PathBuf> {
    // On Linux the program of ~/.local/bin is a link to the real folder.
    let own = env::current_exe().ok()?;
    let own = own.canonicalize().unwrap_or(own);
    let file = own.with_file_name(format!("{name}{}", env::consts::EXE_SUFFIX));
    runs(&file).then_some(file)
}

/// The program that opens a drawing. A name alone, such as `inkscape`, is looked for too.
pub fn drawing(chosen: &str) -> Option<PathBuf> {
    let name = unquoted(chosen);
    let name = name.strip_suffix(env::consts::EXE_SUFFIX).unwrap_or(name);
    let is_name = !name.is_empty() && !name.contains(['/', '\\']);
    first(&DRAWING, chosen).or_else(|| is_name.then(|| first(&[name], ""))?)
}

/// "Copy as path" of Windows puts quotes around it.
fn unquoted(path: &str) -> &str {
    path.trim().trim_matches('"').trim()
}

fn first(names: &[&str], chosen: &str) -> Option<PathBuf> {
    let file = |name: &str| format!("{name}{}", env::consts::EXE_SUFFIX);
    let chosen = unquoted(chosen);
    if !chosen.is_empty() {
        let chosen = Path::new(chosen);
        let inside = names.iter().map(|name| chosen.join(file(name)));
        return std::iter::once(chosen.to_owned())
            .chain(inside)
            .find(|path| runs(path));
    }
    let find = |folders: &[PathBuf], name: &str| {
        let folders = folders.iter().filter(|folder| folder.is_absolute());
        folders
            .map(|folder| folder.join(file(name)))
            .find(|path| runs(path))
    };
    let on_path = env::var_os("PATH").unwrap_or_default();
    let on_path: Vec<_> = env::split_paths(&on_path).collect();
    names
        .iter()
        .find_map(|name| find(&on_path, name).or_else(|| find(&usual_folders(name), name)))
        .or_else(|| {
            let new_path = new_path();
            names.iter().find_map(|name| find(&new_path, name))
        })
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
        // Pandoc installs itself for one or for all; the others are package managers.
        add("LOCALAPPDATA", &["Pandoc", "Microsoft\\WinGet\\Links"]);
        add("LOCALAPPDATA", &["Programs", "Programs\\Typst"]);
        for variable in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            add(variable, &["Pandoc", "Typst", "wkhtmltopdf\\bin", name]);
        }
        add("ProgramData", &["chocolatey\\bin", "scoop\\shims"]);
        add("USERPROFILE", &["scoop\\shims", ".cargo\\bin"]);
        // TikZiT comes in a ZIP, and its page suggests this folder.
        folders.extend([
            format!("C:\\{name}").into(),
            format!("C:\\{name}\\bin").into(),
        ]);
    } else {
        add("HOME", &[".local/bin", ".cargo/bin", "bin"]);
        folders.push(format!("/Applications/{name}.app/Contents/MacOS").into());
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

/// The PATH that Windows gives to the programs opened from now on.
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

/// Reads `    Path    REG_EXPAND_SZ    %USERPROFILE%\bin;C:\b`.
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

/// A drawing opens in a pasted path, in a folder or by the name of the program.
#[test]
fn a_drawing_program_is_a_path_a_folder_or_a_name() {
    let folder = tempfile::tempdir().unwrap();
    let program = folder
        .path()
        .join(format!("tikzit{}", env::consts::EXE_SUFFIX));
    std::fs::write(&program, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    for chosen in [
        format!("\"{}\" ", program.display()),
        folder.path().display().to_string(),
    ] {
        assert_eq!(drawing(&chosen).as_ref(), Some(&program), "{chosen}");
    }
    assert!(drawing(if cfg!(windows) { "cmd.exe" } else { "sh" }).is_some());
    for missing in ["texterm-missing", "/no/such/ação 🙂"] {
        assert_eq!(drawing(missing), None, "{missing}");
    }
}
