use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

pub const SPLITS: [&str; 2] = ["dev", "held_out"];

pub fn root(split: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/synctex_v2")
        .join(split)
}

pub fn fixtures(split: &str) -> Vec<Fixture> {
    let files: Vec<Fixture> =
        serde_json::from_str(&fs::read_to_string(root(split).join("gold.json")).unwrap()).unwrap();
    for fixture in &files {
        for name in fixture.inputs() {
            assert!(
                name.ends_with(".tex")
                    && std::path::Path::new(name)
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_))),
                "invalid fixture path {name}"
            );
        }
    }
    files
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub main: String,
    #[serde(default)]
    pub errors: bool,
    pub probes: Vec<Probe>,
}

impl Fixture {
    pub fn inputs(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.main).chain(self.probes.iter().filter_map(|p| p.file.as_ref()))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    pub id: String,
    pub category: String,
    pub source: String,
    pub file: Option<String>,
    pub click: Option<String>,
    pub nth: Option<usize>,
    #[serde(default)]
    pub continuous: bool,
    #[serde(default)]
    pub insert: usize,
    #[serde(default)]
    pub remove: usize,
}

impl Probe {
    // Edit only the in-memory buffer, after the original PDF and map are built.
    pub fn edited(&self, raw: &str) -> String {
        if self.insert == 0 && self.remove == 0 {
            return raw.to_owned();
        }
        let mut lines = raw.split_inclusive('\n');
        let mut text = String::new();
        for line in lines.by_ref() {
            text.push_str(line);
            if line.trim() == r"\begin{document}" {
                break;
            }
        }
        for _ in 0..self.remove {
            lines.next().expect("deletion beyond EOF");
        }
        text.push_str(&"% unsaved change\n".repeat(self.insert));
        text.extend(lines);
        text
    }
}

// The integration test and the private viewer test run in separate processes.
#[derive(Serialize, Deserialize, Debug)]
pub enum Run {
    Skipped(String),
    Failed(String),
    Resolved { ms: f64, hit: Option<Hit> },
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Hit {
    pub file: PathBuf,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub word: bool,
    pub stale: bool,
    pub errors: bool,
}
