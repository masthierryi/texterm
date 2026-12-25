//! Downloads the spelling dictionaries.
//!
//! They do not come with the program: each has its own license, which is written beside
//! it. The idea: three files for each language, and the word list last, because it is
//! what says that the dictionary exists; a request cut in the middle does not leave half
//! a dictionary. In: the language. Out: the files in the folder of the spell checker and,
//! on the screen, the state of the request.
use crate::{integrations::background, spelling::folder};
use std::{
    collections::HashMap,
    io::Read,
    sync::{LazyLock, Mutex},
    time::Duration,
};

const SOURCE: &str = "https://raw.githubusercontent.com/wooorm/dictionaries/main/dictionaries";
/// Larger than any of them.
const LIMIT: u64 = 32 << 20;

#[derive(Clone, PartialEq, Debug)]
pub enum Download {
    Running,
    Done,
    Failed(String),
}

static STATE: LazyLock<Mutex<HashMap<String, Download>>> = LazyLock::new(Mutex::default);

pub fn state(language: &str) -> Option<Download> {
    STATE.lock().unwrap().get(language).cloned()
}

pub fn download(ctx: &egui::Context, language: &str) {
    let language = language.to_owned();
    let start = STATE
        .lock()
        .unwrap()
        .insert(language.clone(), Download::Running);
    if start == Some(Download::Running) {
        return;
    }
    let _ = background(ctx, move || {
        let end = match install(&language) {
            Ok(()) => Download::Done,
            Err(reason) => Download::Failed(reason),
        };
        STATE.lock().unwrap().insert(language, end);
    });
}

/// Downloads and waits; the window does this on another thread.
pub fn install(language: &str) -> Result<(), String> {
    fetch(SOURCE, language)
}

fn fetch(source: &str, language: &str) -> Result<(), String> {
    crate::network::allow(source)?;
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();
    std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    // The word list goes last: it is what makes the dictionary count as installed.
    for (remote, local) in [
        ("license", "license"),
        ("index.aff", "aff"),
        ("index.dic", "dic"),
    ] {
        let response = match agent.get(&format!("{source}/{language}/{remote}")).call() {
            Ok(response) => response,
            Err(_) if remote == "license" => continue,
            Err(_) => return Err("Could not download the dictionary. Check the connection.".into()),
        };
        let mut data = Vec::new();
        let reader = response.into_reader().take(LIMIT);
        let mut reader = reader;
        reader.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let path = folder().join(format!("{language}.{local}"));
        crate::files::write_data_file(&path, |file| std::io::Write::write_all(file, &data))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[test]
fn a_downloaded_dictionary_is_installed_with_its_license() {
    use std::io::Write;
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let source = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in server.incoming().take(3) {
            let mut stream = stream.unwrap();
            let mut request = [0; 1024];
            let length = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..length]).into_owned();
            let body = if request.contains(".dic") {
                "1\nação"
            } else {
                "SET UTF-8"
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    fetch(&source, "xx-teste").unwrap();
    assert!(folder().join("xx-teste.license").is_file());
    let path = crate::spelling::installed("xx-teste").unwrap();
    assert!(std::fs::read_to_string(path).unwrap().contains("ação"));
    assert!(fetch("http://127.0.0.1:1", "yy").is_err());
}
