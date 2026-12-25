//! Looks for references on the internet and turns them into BibTeX.
//!
//! The idea: each library answers in its own format, and one function for each library
//! reads it into the same `Entry`. A pasted DOI or arXiv number is recognized and asked
//! for directly. In: what the person typed. Out: entries ready to write in the `.bib` of
//! the project. Zotero and Mendeley have files of their own.
use crate::{
    bibtex::{self, Entry, suggest_key},
    config::Config,
};
use regex::Regex;
use serde_json::Value;
use std::{collections::HashSet, sync::LazyLock, time::Duration};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Library {
    /// The `.bib` files of the project.
    Project,
    Crossref,
    Arxiv,
    /// The Zotero of this computer, or zotero.org with a key.
    Zotero,
    Mendeley,
}

const RESULTS: usize = 20;

pub fn search(library: Library, query: &str, config: &Config) -> Result<Vec<Entry>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if !matches!(library, Library::Zotero | Library::Mendeley) {
        if let Some(doi) = find_doi(query) {
            let url = format!("https://api.crossref.org/works/{}", encode(doi));
            return Ok(crossref(&get(&url, &[])?));
        }
        if let Some(id) = find_arxiv(query) {
            let url = format!("https://export.arxiv.org/api/query?id_list={id}");
            return Ok(arxiv(&get(&url, &[])?));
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
            Ok(crossref(&get("https://api.crossref.org/works", &query)?))
        }
        Library::Arxiv => {
            let words: Vec<_> = query
                .split_whitespace()
                .map(|w| format!("all:{w}"))
                .collect();
            let words = words.join(" AND ");
            let query = [("search_query", words.as_str()), ("max_results", &count)];
            Ok(arxiv(&get("https://export.arxiv.org/api/query", &query)?))
        }
        Library::Zotero => super::zotero::search(query, &count, config),
        Library::Mendeley => super::mendeley::search(query, RESULTS, &config.mendeley_app),
    }
}

/// An answer: the text and the headers.
pub struct Asked {
    pub status: u16,
    pub text: String,
    headers: Vec<(String, String)>,
}

impl Asked {
    pub fn texts(&self, header: &str) -> impl Iterator<Item = &str> {
        let is_it = move |(name, _): &&(String, String)| name.eq_ignore_ascii_case(header);
        self.headers
            .iter()
            .filter(is_it)
            .map(|(_, value)| value.as_str())
    }

    pub fn number(&self, header: &str) -> Option<u64> {
        self.texts(header).next()?.parse().ok()
    }
}

pub struct Failure {
    /// What the server answered; `None` if it did not answer.
    pub status: Option<u16>,
    pub text: String,
}

/// The only request of this module: every header without a value stays out.
pub fn ask(
    url: &str,
    query: &[(&str, &str)],
    headers: &[(&str, Option<&str>)],
) -> Result<Asked, Failure> {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("texterm/", env!("CARGO_PKG_VERSION")))
            .build()
    });
    let failure = |status, text: String| Failure { status, text };
    crate::network::allow(url).map_err(|text| failure(None, text))?;
    let mut request = AGENT.get(url).query_pairs(query.iter().copied());
    for (name, value) in headers {
        if let Some(value) = value {
            request = request.set(name, value);
        }
    }
    let response = match request.call() {
        Ok(response) => response,
        // Nothing with this name: an empty answer, and not an error.
        Err(ureq::Error::Status(404, response)) => response,
        Err(ureq::Error::Status(code, _)) => {
            let text = format!("The library answered with error {code}.");
            return Err(failure(Some(code), text));
        }
        Err(_) => {
            let text = "Could not reach the library. Check the connection.";
            return Err(failure(None, text.into()));
        }
    };
    let value = |name: String| Some((name.clone(), response.header(&name)?.to_owned()));
    let headers = response.headers_names().into_iter().filter_map(value);
    let headers = headers.collect();
    let status = response.status();
    let text = match status {
        404 => String::new(),
        _ => response
            .into_string()
            .map_err(|e| failure(None, e.to_string()))?,
    };
    Ok(Asked {
        status,
        text,
        headers,
    })
}

fn get(url: &str, query: &[(&str, &str)]) -> Result<String, String> {
    match ask(url, query, &[]) {
        Ok(asked) => Ok(asked.text),
        Err(failure) => Err(failure.text),
    }
}

pub fn encode(text: &str) -> String {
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

pub fn decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let hex = tail.get(..2).filter(|_| byte == b'%');
        let hex = hex.and_then(|hex| std::str::from_utf8(hex).ok());
        let coded = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(coded.unwrap_or(byte));
        rest = &tail[if coded.is_some() { 2 } else { 0 }..];
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The text of a `.bib` that copies a library. A library only avoids equal keys inside
/// each page it gives, so the repeated one of a later page gains a letter.
pub fn mirror(head: &str, service: &str, entries: &mut [Entry]) -> String {
    let mut text = format!(
        "{head}\n% Generated by texterm from the {service} library. Edit the items in {service}.\n"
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
                // An institution; the braces keep it whole.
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

/// Characters with a meaning in LaTeX, as they come in the titles.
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

/// Adds an entry to the text of a `.bib`. Gives back the text, unless the work is already
/// there, and the key to cite.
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
}
