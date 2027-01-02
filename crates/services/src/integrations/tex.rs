//! Installs the TeX distributions that do not come with texterm.
//!
//! The idea: texterm only starts what the authors already made. TeX Live has a window of
//! its own, and its installer is checked against the sum published beside it before it
//! runs; MiKTeX goes through winget, which checks the sum and shows the license. Only on
//! Windows: in the other systems this is the work of the package manager.
//!
//! In: the name of the distribution. Out: its installer at work, or the reason why not.
//! Nothing here touches retex: if this fails, documents keep compiling as before.
use crate::integrations::{background, dictionaries::Download};
use sha2::{Digest, Sha512};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::{LazyLock, Mutex},
    time::Duration,
};

pub const TEX_LIVE: &str = "TeX Live";
pub const MIKTEX: &str = "MiKTeX";
/// Whether this system has installers that texterm can start.
pub const IS_AVAILABLE: bool = cfg!(windows);

const SOURCE: &str = "https://tug.ctan.org/systems/texlive/tlnet/install-tl-windows.exe";
/// The installer has 20 MB.
const LIMIT: u64 = 100 << 20;

static STATE: LazyLock<Mutex<HashMap<&'static str, Download>>> = LazyLock::new(Mutex::default);

pub fn state(name: &str) -> Option<Download> {
    STATE.lock().unwrap().get(name).cloned()
}

pub fn start(ctx: &egui::Context, name: &'static str) {
    if STATE.lock().unwrap().insert(name, Download::Running) == Some(Download::Running) {
        return;
    }
    let _ = background(ctx, move || {
        let end = match install(name) {
            Ok(()) => Download::Done,
            Err(reason) => Download::Failed(reason),
        };
        STATE.lock().unwrap().insert(name, end);
    });
}

/// Waits for MiKTeX; TeX Live takes hours, and goes on alone in its window.
pub fn install(name: &str) -> Result<(), String> {
    crate::network::allow(SOURCE)?;
    if !IS_AVAILABLE {
        return Err("Install it with the package manager of the system.".into());
    }
    if name == TEX_LIVE {
        let file = fetch(SOURCE, &std::env::temp_dir())?;
        return match Command::new(file).spawn() {
            Ok(_) => Ok(()),
            Err(error) => Err(error.to_string()),
        };
    }
    let local = std::env::var_os("LOCALAPPDATA").unwrap_or_default();
    let mut winget = Command::new(Path::new(&local).join("Microsoft/WindowsApps/winget.exe"));
    winget.args(["install", "--exact", "--id", "MiKTeX.MiKTeX"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NEW_CONSOLE: the license and the progress are shown there.
        winget.creation_flags(0x10);
    }
    match winget.status() {
        Ok(status) if status.success() => Ok(()),
        _ => Err("winget did not install it. The official page has the installer.".into()),
    }
}

/// Downloads a file that has its SHA-512 beside it.
fn fetch(source: &str, folder: &Path) -> Result<PathBuf, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(600))
        .build();
    let get = |address: &str| {
        let response = agent.get(address).call();
        let response = response.map_err(|_| "Could not download it. Check the connection.")?;
        let mut data = Vec::new();
        let mut reader = response.into_reader().take(LIMIT);
        reader.read_to_end(&mut data).map_err(|e| e.to_string())?;
        Ok::<_, String>(data)
    };
    let sum = get(&format!("{source}.sha512"))?;
    let data = get(source)?;
    let own: String = Sha512::digest(&data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if String::from_utf8_lossy(&sum).split_whitespace().next() != Some(&own) {
        return Err("The downloaded file is damaged. Try again.".into());
    }
    let path = folder.join(source.rsplit('/').next().unwrap_or_default());
    std::fs::write(&path, data).map_err(|e| e.to_string())?;
    Ok(path)
}

#[test]
fn an_installer_is_only_kept_with_the_right_sum() {
    use std::io::Write;
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let source = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in server.incoming().take(4) {
            let mut stream = stream.unwrap();
            let mut request = [0; 1024];
            let length = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..length]).into_owned();
            let body = match request.contains(".sha512") {
                true => format!("{:x}  good.exe\n", Sha512::digest("ação")),
                false if request.contains("good") => "ação".into(),
                false => "other".into(),
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let folder = tempfile::tempdir().unwrap();
    let path = fetch(&format!("{source}/good.exe"), folder.path()).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), "ação");
    assert!(fetch(&format!("{source}/bad.exe"), folder.path()).is_err());
    assert!(!folder.path().join("bad.exe").exists());
}
