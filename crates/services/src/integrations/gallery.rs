//! Templates of a gallery on the internet, copied to the templates folder.
//!
//! Idea: a gallery is an `index.toml` with the name and the files of each template, and the
//! files beside it. Nothing of it is trusted: the names are of the kinds a session may
//! share, the sizes are limited, and each file has to have the SHA-256 the index says. The
//! template is written apart and enters the folder whole, or does not enter. From then on it
//! belongs to the person, like the others, and is compiled with the same limits.
//!
//! The gallery of texterm is `gallery/` in its repository, written by `tools/gallery.py`;
//! `template_index` in the settings names another. In: that address. Out: `Offer`s, and a
//! folder. It is asked only when someone opens the list.
use crate::{collab::boundary, files::sha256_hex};
use serde::Deserialize;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    time::Duration,
};

/// The version of the format that this program reads.
const VERSION: u32 = 1;
const INDEX_LIMIT: u64 = 256 * 1024;
const FILE_LIMIT: u64 = 2 * 1024 * 1024;
const FILES: usize = 40;
const OFFERS: usize = 300;

#[derive(Deserialize)]
struct Index {
    version: u32,
    #[serde(default)]
    template: Vec<Offer>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Offer {
    /// The name of its folder.
    id: String,
    pub name: String,
    #[serde(default)]
    pub about: String,
    files: Vec<File>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
struct File {
    path: String,
    sha256: String,
}

fn get(address: &str, limit: u64) -> Result<Vec<u8>, String> {
    crate::network::allow(address)?;
    if !address.starts_with("https://") && !crate::network::is_this_computer(address) {
        return Err("The address of a gallery starts with https://.".into());
    }
    let answer = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .redirects(0)
        .build()
        .get(address)
        .call();
    let answer = match answer {
        Ok(answer) if answer.status() == 200 => answer,
        Ok(answer) | Err(ureq::Error::Status(_, answer)) => {
            return Err(format!(
                "The gallery answered with error {}.",
                answer.status()
            ));
        }
        Err(_) => return Err("Could not reach the gallery. Check the connection.".into()),
    };
    let mut bytes = Vec::new();
    let read = answer.into_reader().take(limit + 1).read_to_end(&mut bytes);
    read.map_err(|_| "Could not reach the gallery. Check the connection.")?;
    match bytes.len() as u64 > limit {
        true => Err("The gallery has a file larger than allowed.".into()),
        false => Ok(bytes),
    }
}

/// The templates of a gallery. The ones that break a rule are left out.
pub fn offers(address: &str) -> Result<Vec<Offer>, String> {
    let bytes = get(address, INDEX_LIMIT)?;
    let index = std::str::from_utf8(&bytes).ok();
    let index = index.and_then(|text| toml::from_str::<Index>(text).ok());
    let index = index.ok_or("The gallery has no index that texterm can read.")?;
    if index.version != VERSION {
        return Err("The gallery is of another version of texterm.".into());
    }
    let offers = index.template.into_iter().filter(is_acceptable);
    Ok(offers.take(OFFERS).collect())
}

fn is_acceptable(offer: &Offer) -> bool {
    let is_plain = |text: &str, most: usize| {
        text.chars().count() <= most && !text.chars().any(char::is_control)
    };
    let is_id = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let mut names: Vec<_> = offer
        .files
        .iter()
        .map(|file| file.path.to_lowercase())
        .collect();
    names.sort();
    names.dedup();
    !offer.id.is_empty()
        && is_plain(&offer.id, 40)
        && offer.id.chars().all(is_id)
        && !offer.name.trim().is_empty()
        && is_plain(&offer.name, 80)
        && is_plain(&offer.about, 200)
        // Two names that differ only in the case are one file on Windows.
        && names.len() == offer.files.len()
        && names.len() <= FILES
        && names.iter().any(|name| name.starts_with("main.") && name != "main.pdf")
        && offer.files.iter().all(|file| boundary::allowed(&file.path, false))
}

/// Brings one to the templates folder. It never replaces: the name gains a number.
pub fn import(address: &str, offer: &Offer, templates: &Path) -> Result<PathBuf, String> {
    let (base, _) = address
        .rsplit_once('/')
        .ok_or("The address of a gallery starts with https://.")?;
    let say = |error: io::Error| error.to_string();
    std::fs::create_dir_all(templates).map_err(say)?;
    let apart = tempfile::Builder::new()
        .prefix(".importing-")
        .tempdir_in(templates)
        .map_err(say)?;
    for file in &offer.files {
        let path = super::references::encode(&file.path);
        let bytes = get(&format!("{base}/{}/{path}", offer.id), FILE_LIMIT)?;
        if !sha256_hex(&bytes).eq_ignore_ascii_case(&file.sha256) {
            return Err(format!(
                "{} is not the file the gallery describes.",
                file.path
            ));
        }
        let target = apart.path().join(&file.path);
        std::fs::create_dir_all(target.parent().unwrap()).map_err(say)?;
        std::fs::write(target, bytes).map_err(say)?;
    }
    let names = std::iter::once(offer.id.clone()).chain((2..).map(|n| format!("{}-{n}", offer.id)));
    let place = names
        .map(|name| templates.join(name))
        .find(|place| !place.exists());
    let place = place.unwrap();
    std::fs::rename(apart.path(), &place).map_err(say)?;
    Ok(place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, io::Write, net::TcpListener};

    fn server(files: BTreeMap<String, Vec<u8>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/g/index.toml", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 2048];
                let length = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..length]).to_string();
                let path = request
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .trim_start_matches("/g/");
                let found = files.get(&super::super::references::decode(path));
                let status = if found.is_some() {
                    "200 OK"
                } else {
                    "404 Not Found"
                };
                let body = found.cloned().unwrap_or_default();
                let length = body.len();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(&body);
            }
        });
        address
    }

    fn entry(id: &str, path: &str, text: &str) -> String {
        let digest = sha256_hex(text.as_bytes());
        format!(
            "[[template]]\nid = '{id}'\nname = 'Ação'\nfiles = [{{ path = '{path}', sha256 = '{digest}' }}, {{ path = 'main.tex', sha256 = '{}' }}]\n",
            sha256_hex(b"\\documentclass{a}")
        )
    }

    #[test]
    fn a_template_enters_whole_or_does_not_enter() {
        let index = String::from("version = 1\n")
            + &entry("good", "figuras/maré 1.png", "png")
            + &entry("changed", "figuras/maré 1.png", "other")
            + &entry("missing", "nada.bib", "")
            + &entry("escape", "../../x.tex", "")
            + &entry("runs", ".latexmkrc", "")
            + &entry("runs2", "latexmkrc", "")
            + &entry("cnf", "texmf.cnf", "")
            + &entry("program", "a.exe", "")
            + &entry("absolute", "/etc/x.tex", "")
            + &entry("twice", "MAIN.tex", "")
            + &entry("../up", "a.tex", "");
        let mut files = BTreeMap::from([("index.toml".to_owned(), index.into_bytes())]);
        for id in ["good", "changed", "missing"] {
            files.insert(format!("{id}/main.tex"), b"\\documentclass{a}".to_vec());
            files.insert(format!("{id}/figuras/maré 1.png"), b"png".to_vec());
        }
        let address = server(files);
        let offers = offers(&address).unwrap();
        let ids: Vec<_> = offers.iter().map(|offer| offer.id.as_str()).collect();
        assert_eq!(
            ids,
            ["good", "changed", "missing"],
            "the unsafe ones are not offered"
        );

        let folder = tempfile::tempdir().unwrap();
        let templates = folder.path().join("templates");
        let place = import(&address, &offers[0], &templates).unwrap();
        assert_eq!(
            std::fs::read(place.join("figuras/maré 1.png")).unwrap(),
            b"png"
        );
        let again = import(&address, &offers[0], &templates).unwrap();
        assert!(again.ends_with("good-2"));
        assert!(
            import(&address, &offers[1], &templates)
                .unwrap_err()
                .contains("is not the file")
        );
        assert!(
            import(&address, &offers[2], &templates)
                .unwrap_err()
                .contains("error 404")
        );
        assert_eq!(
            std::fs::read_dir(&templates).unwrap().count(),
            2,
            "nothing left behind"
        );
    }

    #[test]
    fn a_gallery_that_is_not_one_says_so() {
        let with = |text: &str| server(BTreeMap::from([("index.toml".to_owned(), text.into())]));
        assert!(offers(&with("<html>")).unwrap_err().contains("no index"));
        assert!(
            offers(&with("version = 2"))
                .unwrap_err()
                .contains("another version")
        );
        let large = format!("version = 1\n#{}", "x".repeat(INDEX_LIMIT as usize));
        assert!(offers(&with(&large)).unwrap_err().contains("larger"));
        assert!(
            offers("http://example.org/index.toml")
                .unwrap_err()
                .contains("https")
        );
        assert_eq!(offers(&with("version = 1")), Ok(vec![]));
    }

    /// The gallery of this repository, as it would be served.
    #[test]
    fn the_gallery_of_texterm_is_accepted_whole() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gallery");
        let mut files = BTreeMap::new();
        let index = std::fs::read(root.join("index.toml")).unwrap();
        for folder in std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .filter(|f| f.path().is_dir())
        {
            for file in std::fs::read_dir(folder.path()).unwrap().flatten() {
                let name = format!(
                    "{}/{}",
                    folder.file_name().display(),
                    file.file_name().display()
                );
                files.insert(name, std::fs::read(file.path()).unwrap());
            }
        }
        let folders = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .filter(|f| f.path().is_dir());
        let count = folders.count();
        files.insert("index.toml".into(), index);
        let address = server(files);
        let offers = offers(&address).unwrap();
        assert_eq!(offers.len(), count);
        let folder = tempfile::tempdir().unwrap();
        for offer in &offers {
            import(&address, offer, folder.path()).unwrap();
        }
    }
}
