//! A biblioteca do Zotero: procurar nela e espelhá-la no projeto.
//!
//! Ideia central: a sincronização tem um só sentido e um arquivo só seu, o
//! `zotero.bib`. Quem edita é o Zotero; aqui o arquivo é refeito inteiro, e por
//! isso não há conflito a resolver nem dado da pessoa a perder. A primeira
//! linha guarda a versão da biblioteca: sem mudança, o servidor responde 304 e
//! nada mais é pedido.
//!
//! Entra: o Zotero aberto neste computador ou, com chave, o zotero.org.
//! Sai: entradas de BibTeX. Só há pedido quando a pessoa pede.
use super::references::{Asked, ask, encode};
use crate::{
    bibtex::{self, Entry},
    config::Config,
    vault::{self, Secret},
};
use std::{collections::HashSet, io::Write, path::Path};

const HERE: &str = "http://127.0.0.1:23119/api/users/0";
/// O arquivo da sincronização. O que se cita em outro lugar vai para outro.
pub const MIRROR: &str = "zotero.bib";
const HEAD: &str = "% zotero version ";
/// O máximo que o zotero.org entrega por pedido.
const PAGE: usize = 100;

struct Library {
    address: String,
    key: Option<Secret>,
}

impl Library {
    /// The one of zotero.org when there is a user number and a key.
    fn of(config: &Config) -> Self {
        let user = config.zotero_user.trim();
        let key = match user.is_empty() {
            true => None,
            false => vault::read(vault::ZOTERO),
        };
        let address = match key {
            Some(_) => format!("https://api.zotero.org/users/{}", encode(user)),
            None => HERE.into(),
        };
        Self { address, key }
    }

    /// O próprio Zotero escreve o BibTeX: as chaves de citação são as dele.
    fn items(&self, query: &[(&str, &str)], known: Option<u64>) -> Result<Asked, String> {
        let known = known.map(|version| version.to_string());
        let mut headers = vec![
            ("Zotero-API-Key", self.key.as_ref().map(Secret::expose)),
            ("Zotero-API-Version", Some("3")),
        ];
        headers.push(("If-Modified-Since-Version", known.as_deref()));
        let mut query = query.to_vec();
        query.extend([("format", "bibtex"), ("itemType", "-attachment")]);
        let address = format!("{}/items", self.address);
        ask(&address, &query, &headers).map_err(|error| {
            let is_here = self.key.is_none();
            match error.status {
                Some(403) if is_here => {
                    "Allow other applications to communicate with Zotero in its Advanced settings."
                        .into()
                }
                Some(403) => "Zotero refused the user number or the key.".into(),
                None if is_here && !crate::network::is_offline() => {
                    "Zotero is not running on this computer.".into()
                }
                _ => error.text,
            }
        })
    }

    /// Refaz o espelho. `None`: nada mudou desde a última vez.
    fn sync(&self, folder: &Path) -> Result<Option<usize>, String> {
        let path = folder.join(MIRROR);
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let known = old
            .strip_prefix(HEAD)
            .and_then(|rest| rest.lines().next()?.trim().parse().ok());
        // Se a biblioteca mudar entre duas páginas, a soma delas não existiu.
        for _ in 0..3 {
            let first = self.page(0, known)?;
            if first.status == 304 {
                return Ok(None);
            }
            let (version, total) = (
                first.number("last-modified-version"),
                first.number("total-results"),
            );
            let mut entries = bibtex::parse(&first.text);
            let mut start = PAGE;
            let mut is_whole = true;
            while is_whole && start < total.unwrap_or(0) as usize {
                let page = self.page(start, None)?;
                is_whole = page.number("last-modified-version") == version;
                entries.extend(bibtex::parse(&page.text));
                start += PAGE;
            }
            if is_whole {
                let text = written(version.unwrap_or(0), &mut entries);
                crate::files::write_file(&path, |file| file.write_all(text.as_bytes()))
                    .map_err(|error| error.to_string())?;
                return Ok(Some(entries.len()));
            }
        }
        Err("The library keeps changing. Try again when Zotero finishes its own sync.".into())
    }

    /// Na ordem em que os itens entraram: um novo vai para o fim e não troca a
    /// chave de quem já foi citado.
    fn page(&self, start: usize, known: Option<u64>) -> Result<Asked, String> {
        let (start, limit) = (start.to_string(), PAGE.to_string());
        let query = [
            ("sort", "dateAdded"),
            ("direction", "asc"),
            ("start", &start),
            ("limit", &limit),
        ];
        self.items(&query, known)
    }
}

pub fn search(query: &str, count: &str, config: &Config) -> Result<Vec<Entry>, String> {
    let found = Library::of(config).items(&[("q", query), ("limit", count)], None)?;
    Ok(bibtex::parse(&found.text))
}

/// Traz a biblioteca inteira para `zotero.bib`, na pasta do projeto.
pub fn sync(folder: &Path, config: &Config) -> Result<Option<usize>, String> {
    Library::of(config).sync(folder)
}

/// O texto do espelho. O Zotero só evita chaves iguais dentro de cada página,
/// então a repetida de uma página adiante ganha uma letra.
fn written(version: u64, entries: &mut [Entry]) -> String {
    let mut text = format!(
        "{HEAD}{version}\n% Generated by texterm from the Zotero library. Edit the items in Zotero.\n"
    );
    let mut used = HashSet::new();
    for entry in entries {
        let base = entry.key.clone();
        let mut letters = 'b'..='z';
        while !used.insert(entry.key.clone()) {
            let Some(letter) = letters.next() else { break };
            entry.key = format!("{base}{letter}");
        }
        text.push('\n');
        text.push_str(&entry.format());
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Um zotero.org de mentira com `total` itens. Devolve o endereço e o que
    /// foi pedido, na ordem.
    fn server(total: usize, version: u64) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/users/7", listener.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 4096];
                let length = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..length]).to_string();
                let number = |name: &str| -> Option<usize> {
                    let rest = request.split(name).nth(1)?;
                    let end = rest.find(|c: char| !c.is_ascii_digit())?;
                    rest[..end].parse().ok()
                };
                let start = number("start=").unwrap_or(0);
                let limit = number("limit=").unwrap_or(PAGE);
                let is_known = number("If-Modified-Since-Version: ") == Some(version as usize);
                let status = if is_known {
                    "304 Not Modified"
                } else {
                    "200 OK"
                };
                let body: String = (start..total.min(start + limit))
                    .filter(|_| !is_known)
                    .map(|i| {
                        format!(
                            "@book{{souza_mares_{},\n title = {{Marés {i}}}\n}}\n",
                            i % 200
                        )
                    })
                    .collect();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nTotal-Results: {total}\r\n\
                     Last-Modified-Version: {version}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tx.send(request);
            }
        });
        (address, rx)
    }

    #[test]
    fn the_whole_library_becomes_one_file_and_is_asked_again_only_when_it_changes() {
        let folder = tempfile::tempdir().unwrap();
        let (address, asked) = server(250, 41);
        let library = Library {
            address,
            key: Some(Secret::new("secret")),
        };
        assert_eq!(library.sync(folder.path()), Ok(Some(250)));
        assert_eq!(asked.try_iter().count(), 3);
        let text = std::fs::read_to_string(folder.path().join(MIRROR)).unwrap();
        let entries = bibtex::parse(&text);
        assert!(text.starts_with("% zotero version 41\n") && !text.contains("secret"));
        assert_eq!(entries.len(), 250);
        assert_eq!(entries[249].field("title"), "Marés 249");
        // As páginas repetem chaves; o arquivo não.
        assert_eq!(entries[249].key, "souza_mares_49b");
        let keys: HashSet<_> = entries.iter().map(|e| &e.key).collect();
        assert_eq!(keys.len(), 250);
        assert_eq!(library.sync(folder.path()), Ok(None));
        assert_eq!(asked.try_iter().count(), 1);
    }

    #[test]
    fn a_search_carries_the_key_in_a_header() {
        let (address, asked) = server(1, 1);
        let library = Library {
            address,
            key: Some(Secret::new("secret")),
        };
        let found = library
            .items(&[("q", "tex é"), ("limit", "20")], None)
            .unwrap();
        assert_eq!(bibtex::parse(&found.text)[0].key, "souza_mares_0");
        let asked = asked.recv().unwrap();
        let (line, headers) = asked.split_once("\r\n").unwrap();
        assert!(
            line.contains("tex%20%C3%A9") || line.contains("tex+%C3%A9"),
            "{line}"
        );
        assert!(!line.contains("secret") && headers.contains("Zotero-API-Key: secret"));
    }
}
