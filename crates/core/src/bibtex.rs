//! Lê, arruma e compara entradas de BibTeX.
//!
//! Ideia central: uma `Entry` é o tipo, a chave e os campos na ordem em que vieram,
//! com o texto de cada campo intacto; o LaTeX dentro dele não é interpretado, só
//! tirado na hora de comparar títulos. Duas entradas são a mesma obra pelo DOI ou,
//! sem ele, pelo título sem acento nem pontuação.
//!
//! Entra: o texto de um `.bib`. Sai: entradas, ou o mesmo arquivo alinhado.
use crate::symbols::fold;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: String,
    pub key: String,
    /// O nome em minúsculas e o valor sem as chaves ou aspas de fora.
    pub fields: Vec<(String, String)>,
    /// Os bytes da entrada inteira no texto de onde foi lida.
    pub span: Range<usize>,
    /// Valores emendados, como `jan # "~1"`, precisam voltar como eram.
    raw: Vec<String>,
}

impl Entry {
    pub fn new(kind: &str, key: String, fields: Vec<(&str, String)>) -> Self {
        let fields: Vec<_> = fields
            .into_iter()
            .filter(|(_, value)| !value.trim().is_empty())
            .map(|(name, value)| (name.to_owned(), value))
            .collect();
        Self {
            kind: kind.into(),
            key,
            raw: fields.iter().map(|(_, v)| format!("{{{v}}}")).collect(),
            fields,
            span: 0..0,
        }
    }

    pub fn field(&self, name: &str) -> &str {
        let found = self.fields.iter().find(|(n, _)| n == name);
        found.map_or("", |(_, value)| value)
    }

    /// `Souza, Costa (2024). Marés`: uma linha para reconhecer a entrada.
    pub fn summary(&self) -> String {
        let people = [self.field("author"), self.field("editor")];
        let people = people.into_iter().find(|p| !p.is_empty()).unwrap_or("");
        let names: Vec<_> = people.split(" and ").map(last_name).collect();
        let names = match &names[..] {
            [first, _, _, ..] => format!("{first} et al."),
            some => some.join(", "),
        };
        let year = self.year();
        let title = plain(self.field("title"));
        [names, format!("({year})"), title]
            .into_iter()
            .filter(|part| !part.is_empty() && part != "()")
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn year(&self) -> &str {
        match self.field("year") {
            "" => self.field("date").get(..4).unwrap_or_default(),
            year => year,
        }
    }

    /// Os campos na ordem de costume, um por linha, alinhados.
    pub fn format(&self) -> String {
        const ORDER: &[&str] = &[
            "author",
            "editor",
            "title",
            "booktitle",
            "journal",
            "journaltitle",
            "series",
            "volume",
            "number",
            "pages",
            "publisher",
            "address",
            "location",
            "edition",
            "year",
            "date",
            "month",
            "doi",
            "eprint",
            "archiveprefix",
            "primaryclass",
            "isbn",
            "issn",
            "url",
            "urldate",
        ];
        let mut fields: Vec<_> = self.fields.iter().zip(&self.raw).collect();
        let place = |name: &str| ORDER.iter().position(|o| *o == name).unwrap_or(ORDER.len());
        fields.sort_by_key(|((name, _), _)| place(name));
        let width = fields
            .iter()
            .map(|((n, _), _)| n.chars().count())
            .max()
            .unwrap_or(0);
        let mut text = format!("@{}{{{},\n", self.kind.to_lowercase(), self.key);
        for ((name, _), raw) in fields {
            text += &format!("  {name:width$} = {raw},\n");
        }
        text + "}"
    }

    /// What the usual styles print and this entry does not have.
    pub fn lacks(&self) -> Vec<&'static str> {
        let kind = self.kind.to_ascii_lowercase();
        const PEOPLE: &str = "author|editor|organization|institution|key";
        let wanted: &[&str] = match kind.as_str() {
            "article" => &[PEOPLE, "title", "journal|journaltitle", "year|date"],
            "inproceedings" | "conference" | "incollection" => {
                &[PEOPLE, "title", "booktitle", "year|date"]
            }
            "phdthesis" | "mastersthesis" | "thesis" => {
                &[PEOPLE, "title", "school|institution", "year|date"]
            }
            "book" | "techreport" | "report" => &[PEOPLE, "title", "year|date"],
            _ => return vec![],
        };
        if !self.field("crossref").is_empty() {
            return vec![];
        }
        let is_empty = |names: &&&str| names.split('|').all(|name| self.field(name).is_empty());
        let first = |names: &&'static str| names.split('|').next().unwrap_or_default();
        wanted.iter().filter(is_empty).map(first).collect()
    }

    /// A mesma obra, ainda que as chaves sejam outras.
    pub fn is_same_work(&self, other: &Self) -> bool {
        let doi = |e: &Self| {
            fold(e.field("doi"))
                .trim_start_matches("https://doi.org/")
                .to_owned()
        };
        let title = |e: &Self| -> String {
            fold(&plain(e.field("title")))
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect()
        };
        !doi(self).is_empty() && doi(self) == doi(other)
            || !title(self).is_empty() && title(self) == title(other) && self.year() == other.year()
    }
}

fn last_name(person: &str) -> String {
    let person = plain(person);
    match person.split_once(',') {
        Some((last, _)) => last.trim().to_owned(),
        None => person
            .split_whitespace()
            .last()
            .unwrap_or_default()
            .to_owned(),
    }
}

/// `souza2024mares`: autor, ano e a primeira palavra longa do título.
pub fn suggest_key(authors: &str, year: &str, title: &str) -> String {
    let word = |text: &str| -> String {
        fold(text)
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect()
    };
    let first = last_name(authors.split(" and ").next().unwrap_or_default());
    let title = plain(title);
    let subject = title
        .split_whitespace()
        .map(word)
        .find(|w| w.len() > 3)
        .unwrap_or_default();
    let key = format!("{}{}{subject}", word(&first), word(year));
    if key.is_empty() {
        "reference".into()
    } else {
        key
    }
}

/// O texto sem chaves e com os acentos decodificados.
pub fn plain(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut text = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some((letter, length)) = crate::latex::accent(chars[i..].iter().copied()) {
            text.push(letter);
            i += length;
            continue;
        }
        if !matches!(chars[i], '{' | '}' | '\r' | '\n' | '\t') {
            text.push(chars[i]);
        } else if chars[i].is_whitespace() {
            text.push(' ');
        }
        i += 1;
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// O fim do valor que começa em `at`, logo antes da `,` ou da chave que fecha.
fn value_end(bytes: &[u8], mut at: usize) -> Option<usize> {
    let (mut depth, mut quoted) = (0usize, false);
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'"' if depth == 0 => quoted = !quoted,
            b'{' => depth += 1,
            b'}' if depth > 0 => depth -= 1,
            b'}' | b',' if depth == 0 && !quoted => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}

/// Toda entrada completa. `@comment`, `@string` e `@preamble` ficam de fora.
pub fn parse(text: &str) -> Vec<Entry> {
    let bytes = text.as_bytes();
    let mut entries = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find('@').map(|at| from + at) {
        from = at + 1;
        let Some(open) = text[at..].find('{').map(|o| at + o) else {
            break;
        };
        let kind = text[at + 1..open].trim();
        if kind.is_empty() || !kind.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        if ["comment", "string", "preamble"]
            .iter()
            .any(|k| kind.eq_ignore_ascii_case(k))
        {
            if let Some(end) = value_end(bytes, open + 1) {
                from = end;
            }
            continue;
        }
        let Some(mut position) = value_end(bytes, open + 1) else {
            continue;
        };
        let key = text[open + 1..position].trim().to_owned();
        let mut entry = Entry {
            kind: kind.into(),
            key,
            fields: Vec::new(),
            raw: Vec::new(),
            span: at..at,
        };
        while bytes.get(position) == Some(&b',') {
            let Some(end) = value_end(bytes, position + 1) else {
                break;
            };
            if let Some((name, value)) = text[position + 1..end].split_once('=') {
                let raw = value.trim();
                let inner = raw
                    .strip_prefix('{')
                    .and_then(|v| v.strip_suffix('}'))
                    .or_else(|| raw.strip_prefix('"').and_then(|v| v.strip_suffix('"')))
                    .unwrap_or(raw);
                entry
                    .fields
                    .push((name.trim().to_lowercase(), inner.trim().to_owned()));
                entry.raw.push(raw.to_owned());
            }
            position = end;
        }
        if bytes.get(position) == Some(&b'}') {
            entry.span.end = position + 1;
            from = entry.span.end;
            entries.push(entry);
        }
    }
    entries
}

/// Arruma as entradas e não toca no que há entre elas.
pub fn format(text: &str) -> String {
    let mut result = String::new();
    let mut last = 0;
    for entry in parse(text) {
        result += &text[last..entry.span.start];
        result += &entry.format();
        last = entry.span.end;
    }
    result + &text[last..]
}

#[test]
fn entries_survive_formatting() {
    let text = "% notas 😀\n@String{ieee = \"IEEE, Inc.\"}\n@Article{souza,title=\"Marés, {DNA} e a\\c{c}\\~ao\",\n author={Souza, Ana and Costa, José and Lima, Bia}, month=jan # \"~1\", year=2024, doi={10.1/X}}\nfim @ solto";
    let entries = parse(text);
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].summary(),
        "Souza et al. (2024) Marés, DNA e ação"
    );
    let tidy = format(text);
    assert!(tidy.starts_with("% notas 😀\n@String{ieee"));
    assert!(tidy.contains("  month  = jan # \"~1\",\n"), "{tidy}");
    assert!(tidy.ends_with("}\nfim @ solto"));
    assert_eq!(format(&tidy), tidy);
    let other = Entry::new(
        "misc",
        "x".into(),
        vec![("doi", "https://doi.org/10.1/x".into())],
    );
    assert!(entries[0].is_same_work(&other));
    assert_eq!(
        suggest_key("Souza, Ana", "2024", "As marés do norte"),
        "souza2024mares"
    );
}
