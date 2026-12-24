//! Baixa os dicionários de ortografia.
//!
//! Eles não vêm com o programa: cada um tem a sua licença, que fica gravada ao
//! lado. Ideia central: três arquivos por idioma, e a lista de palavras por
//! último, porque é ela que diz que o dicionário existe; um pedido cortado no
//! meio não deixa um dicionário pela metade. Entra: o idioma. Sai: os arquivos
//! na pasta do corretor e, na tela, o estado do pedido.
use crate::{integrations::background, spelling::folder};
use std::{
    collections::HashMap,
    io::Read,
    sync::{LazyLock, Mutex},
    time::Duration,
};

const SOURCE: &str = "https://raw.githubusercontent.com/wooorm/dictionaries/main/dictionaries";
/// Maior que qualquer um deles.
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

/// Baixa e espera; a janela faz isto em outra linha de execução.
pub fn install(language: &str) -> Result<(), String> {
    fetch(SOURCE, language)
}

fn fetch(source: &str, language: &str) -> Result<(), String> {
    crate::network::allow(source)?;
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();
    std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    // A lista de palavras vai por último: é ela que faz o dicionário contar como
    // instalado.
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
