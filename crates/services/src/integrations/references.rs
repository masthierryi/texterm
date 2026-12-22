//! Finds references online or in Zotero and turns them into BibTeX.
use crate::{
    bibtex::{self, Entry, suggest_key},
    config::Config,
};
use regex::Regex;
use serde_json::Value;
use std::{sync::LazyLock, time::Duration};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Library {
    /// The `.bib` files of the project.
    Project,
    Crossref,
    Arxiv,
    /// The Zotero running on this computer, or zotero.org with a key.
    Zotero,
}

const RESULTS: usize = 20;
pub const ZOTERO_HERE: &str = "http://127.0.0.1:23119/api/users/0";

pub fn search(library: Library, query: &str, config: &Config) -> Result<Vec<Entry>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if library != Library::Zotero {
        if let Some(doi) = find_doi(query) {
            let url = format!("https://api.crossref.org/works/{}", encode(doi));
            return Ok(crossref(&get(&url, &[], None)?));
        }
        if let Some(id) = find_arxiv(query) {
            let url = format!("https://export.arxiv.org/api/query?id_list={id}");
            return Ok(arxiv(&get(&url, &[], None)?));
        }
    }
    let count = RESULTS.to_string();
    match library {
        Library::Project => Ok(Vec::new()),
        Library::Crossref => {
            let fields = "DOI,title,author,issued,container-title,type,publisher,volume,issue,page";
            let query = [
                ("query.bibliographic", query),
                ("rows", &count),
                ("select", fields),
            ];
            Ok(crossref(&get(
                "https://api.crossref.org/works",
                &query,
                None,
            )?))
        }
        Library::Arxiv => {
            let words: Vec<_> = query
                .split_whitespace()
                .map(|w| format!("all:{w}"))
                .collect();
            let words = words.join(" AND ");
            let query = [("search_query", words.as_str()), ("max_results", &count)];
            Ok(arxiv(&get(
                "https://export.arxiv.org/api/query",
                &query,
                None,
            )?))
        }
        Library::Zotero => {
            let online = !config.zotero_key.trim().is_empty();
            let base = if online {
                format!(
                    "https://api.zotero.org/users/{}",
                    encode(config.zotero_user.trim())
                )
            } else {
                ZOTERO_HERE.to_owned()
            };
            let key = online.then_some(config.zotero_key.trim());
            zotero(&base, query, key)
        }
    }
}

/// Zotero exports BibTeX itself, so its own citation keys are kept.
fn zotero(base: &str, query: &str, key: Option<&str>) -> Result<Vec<Entry>, String> {
    let count = RESULTS.to_string();
    let query = [
        ("q", query),
        ("format", "bibtex"),
        ("limit", &count),
        ("itemType", "-attachment"),
    ];
    get(&format!("{base}/items"), &query, key).map(|text| bibtex::parse(&text))
}

fn get(url: &str, query: &[(&str, &str)], zotero_key: Option<&str>) -> Result<String, String> {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(20))
            .user_agent(concat!(
                "texterm/",
                env!("CARGO_PKG_VERSION"),
                " (LaTeX editor)"
            ))
            .build()
    });
    let mut request = AGENT.get(url).query_pairs(query.iter().copied());
    if let Some(key) = zotero_key {
        request = request.set("Zotero-API-Key", key);
    }
    match request.call() {
        Ok(response) => response.into_string().map_err(|e| e.to_string()),
        Err(ureq::Error::Status(404, _)) => Ok(String::new()),
        Err(ureq::Error::Status(403, _)) if url.starts_with(ZOTERO_HERE) => Err(
            "Allow other applications to communicate with Zotero in its Advanced settings.".into(),
        ),
        Err(ureq::Error::Status(code, _)) => {
            Err(format!("The library answered with error {code}."))
        }
        Err(_) if url.starts_with(ZOTERO_HERE) => {
            Err("Zotero is not running on this computer.".into())
        }
        Err(_) => Err("Could not reach the library. Check the connection.".into()),
    }
}

fn encode(text: &str) -> String {
    let is_plain = |b: &u8| b.is_ascii_alphanumeric() || b"-._~/".contains(b);
    text.bytes()
        .map(|b| {
            if is_plain(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn find_doi(text: &str) -> Option<&str> {
    static DOI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"10\.\d{4,9}/[^\s"<>{}]+"#).unwrap());
    DOI.find(text)
        .map(|m| m.as_str().trim_end_matches(['.', ',', ';', ')']))
}

fn find_arxiv(text: &str) -> Option<&str> {
    static ID: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:https?://arxiv\.org/(?:abs|pdf)/|arxiv:\s*)?(\d{4}\.\d{4,5}|[a-z-]+(?:\.[a-z]{2})?/\d{7})(?:v\d+)?(?:\.pdf)?$").unwrap()
    });
    Some(ID.captures(text)?.get(1)?.as_str())
}

fn crossref(text: &str) -> Vec<Entry> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let message = &json["message"];
    let items = message["items"].as_array().cloned();
    items
        .unwrap_or_else(|| vec![message.clone()])
        .iter()
        .filter_map(crossref_entry)
        .collect()
}

fn crossref_entry(work: &Value) -> Option<Entry> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let title = escape(&text(&work["title"][0]));
    if title.is_empty() {
        return None;
    }
    let people = |role: &str| -> String {
        let people = work[role].as_array().map_or(&[][..], Vec::as_slice);
        let name = |person: &Value| {
            let (family, given) = (text(&person["family"]), text(&person["given"]));
            match (family.is_empty(), given.is_empty()) {
                // An institution; braces keep it whole.
                (true, _) => format!("{{{}}}", text(&person["name"])),
                (false, true) => family,
                (false, false) => format!("{family}, {given}"),
            }
        };
        people.iter().map(name).collect::<Vec<_>>().join(" and ")
    };
    let kind = match work["type"].as_str().unwrap_or_default() {
        "journal-article" => "article",
        "book" | "monograph" | "edited-book" | "reference-book" => "book",
        "book-chapter" | "book-section" | "book-part" => "incollection",
        "proceedings-article" => "inproceedings",
        "dissertation" => "phdthesis",
        "report" => "techreport",
        _ => "misc",
    };
    let container = match kind {
        "article" => "journal",
        "incollection" | "inproceedings" => "booktitle",
        _ => "series",
    };
    let author = people("author");
    let year = work["issued"]["date-parts"][0][0]
        .as_u64()
        .map_or(String::new(), |y| y.to_string());
    let publisher = if kind == "phdthesis" {
        "school"
    } else {
        "publisher"
    };
    Some(Entry::new(
        kind,
        suggest_key(&author, &year, &title),
        vec![
            ("author", author),
            ("editor", people("editor")),
            ("title", title),
            (container, escape(&text(&work["container-title"][0]))),
            ("volume", text(&work["volume"])),
            ("number", text(&work["issue"])),
            ("pages", text(&work["page"]).replace('-', "--")),
            (
                publisher,
                if kind == "article" {
                    String::new()
                } else {
                    escape(&text(&work["publisher"]))
                },
            ),
            ("year", year),
            ("doi", text(&work["DOI"])),
        ],
    ))
}

/// Characters with a meaning in LaTeX, as they come in titles.
fn escape(text: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?[A-Za-z:]+[^>]*>").unwrap());
    let text = TAG
        .replace_all(text, "")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut result = String::new();
    for c in text.chars() {
        if matches!(c, '&' | '%' | '#' | '_') {
            result.push('\\');
        }
        result.push(c);
    }
    result
}

fn arxiv(xml: &str) -> Vec<Entry> {
    let all = |text: &str, tag: &str| -> Vec<String> {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        let parts = text.split(open.as_str()).skip(1);
        parts
            .filter_map(|p| Some(p.split_once(&close)?.0.to_owned()))
            .collect()
    };
    let one = |text: &str, tag: &str| all(text, tag).into_iter().next().unwrap_or_default();
    let mut entries = Vec::new();
    for entry in all(xml, "entry") {
        let title = escape(&one(&entry, "title"));
        let address = one(&entry, "id");
        let Some((_, id)) = address.split_once("/abs/") else {
            continue;
        };
        let id = match id.rsplit_once('v') {
            Some((id, version)) if version.chars().all(|c| c.is_ascii_digit()) => id,
            _ => id,
        };
        let author = all(&entry, "name")
            .iter()
            .map(|n| escape(n))
            .collect::<Vec<_>>()
            .join(" and ");
        let year = one(&entry, "published")
            .get(..4)
            .unwrap_or_default()
            .to_owned();
        let class = entry
            .split_once("primary_category term=\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .map_or(String::new(), |(class, _)| class.to_owned());
        entries.push(Entry::new(
            "misc",
            suggest_key(&author, &year, &title),
            vec![
                ("author", author),
                ("title", title),
                ("year", year),
                ("eprint", id.to_owned()),
                ("archiveprefix", "arXiv".into()),
                ("primaryclass", class),
                ("doi", one(&entry, "arxiv:doi")),
                ("url", format!("https://arxiv.org/abs/{id}")),
            ],
        ));
    }
    entries
}

/// Adds an entry to the text of a `.bib` file. Returns the text, unless the
/// work is already there, and the key to cite.
pub fn add_to(text: &str, mut entry: Entry) -> (Option<String>, String) {
    let known = bibtex::parse(text);
    if let Some(same) = known.iter().find(|e| e.is_same_work(&entry)) {
        return (None, same.key.clone());
    }
    let base = entry.key.clone();
    let mut letters = 'b'..='z';
    while known.iter().any(|e| e.key == entry.key) {
        let Some(letter) = letters.next() else { break };
        entry.key = format!("{base}{letter}");
    }
    let gap = if text.trim().is_empty() { "" } else { "\n\n" };
    let text = format!("{}{gap}{}\n", text.trim_end(), entry.format());
    (Some(text), entry.key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_answers_become_bibtex() {
        let found = crossref(include_str!("../../tests/references/crossref_work.json"));
        let entry = &found[0];
        assert_eq!(
            (entry.kind.as_str(), entry.key.as_str()),
            ("article", "lecun2015deep")
        );
        assert_eq!(
            entry.field("author"),
            "LeCun, Yann and Bengio, Yoshua and Hinton, Geoffrey"
        );
        assert_eq!(
            (entry.field("journal"), entry.field("pages")),
            ("Nature", "436--444")
        );
        assert_eq!(
            crossref(include_str!("../../tests/references/crossref_search.json")).len(),
            2
        );
        let found = arxiv(include_str!("../../tests/references/arxiv.xml"));
        let attention = found
            .iter()
            .find(|e| e.field("eprint") == "1706.03762")
            .unwrap();
        assert_eq!(attention.key, "vaswani2017attention");
        assert_eq!(attention.field("primaryclass"), "cs.CL");
        assert!(
            found
                .iter()
                .any(|e| e.field("eprint") == "cond-mat/0011267")
        );
        assert!(crossref("").is_empty() && arxiv("<html>").is_empty());
    }

    #[test]
    fn pasted_addresses_are_recognized() {
        assert_eq!(
            find_doi("https://doi.org/10.1038/nature14539."),
            Some("10.1038/nature14539")
        );
        for text in [
            "1706.03762",
            "arXiv:1706.03762v2",
            "https://arxiv.org/pdf/1706.03762v7.pdf",
        ] {
            assert_eq!(find_arxiv(text), Some("1706.03762"));
        }
        assert_eq!(find_arxiv("deep learning 2015"), None);
        assert_eq!(encode("10.1/ação x"), "10.1/a%C3%A7%C3%A3o%20x");
    }

    #[test]
    fn works_are_added_once_and_keys_stay_unique() {
        let entry = |doi: &str| {
            Entry::new(
                "misc",
                "souza2024mares".into(),
                vec![("title", format!("Marés {doi}")), ("doi", doi.into())],
            )
        };
        let (text, key) = add_to("% início\n", entry("10.1/a"));
        assert_eq!(key, "souza2024mares");
        let text = text.unwrap();
        assert_eq!(add_to(&text, entry("10.1/A")), (None, key));
        let (text, key) = add_to(&text, entry("10.1/b"));
        assert_eq!(key, "souza2024maresb");
        assert_eq!(bibtex::parse(&text.unwrap()).len(), 2);
    }

    #[test]
    fn zotero_answers_in_bibtex() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/api/users/0", server.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 2048];
            let length = stream.read(&mut request).unwrap();
            let body =
                "@book{knuth_texbook_1984,\n title = {The TeXbook},\n author = {Knuth, Donald}\n}";
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            String::from_utf8_lossy(&request[..length]).into_owned()
        });
        let found = zotero(&base, "tex é", Some("secret")).unwrap();
        assert_eq!(found[0].key, "knuth_texbook_1984");
        let asked = asked.join().unwrap();
        assert!(
            asked.starts_with("GET /api/users/0/items?q=tex%20%C3%A9&format=bibtex")
                || asked.contains("q=tex+%C3%A9"),
            "{asked}"
        );
        assert!(asked.contains("Zotero-API-Key: secret"));
    }
}
