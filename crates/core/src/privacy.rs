//! What cannot appear in a text the person is going to copy and send.
//!
//! A compiler log or an error message is what people paste to ask for help, and it takes
//! along the name of the person (in the folder) and, at times, a key. The idea: a single
//! function, applied where the text appears and not where it is born, so that a new error
//! comes out clean already. The original text stays intact for who needs it, as the
//! reader of the log.
//!
//! In: any text. Out: the same, with `~` in the place of the folder and `[REDACTED]` in
//! the place of keys, passwords, invites and network addresses.
//!
//! The screen has a switch, `hide_user`: `shown` is for a path and `message` for an error.
use regex::Regex;
use std::{path::Path, sync::LazyLock};

const HIDDEN: &str = "[REDACTED]";

pub fn redact(text: &str) -> String {
    without_secrets(&without_own_home(text))
}

/// Whether the screen shows the name of who uses the computer. Renewed on each frame.
#[cfg(not(any(test, feature = "testing")))]
mod published {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static HIDES: AtomicBool = AtomicBool::new(true);
    pub fn set(hides: bool) {
        HIDES.store(hides, Relaxed);
    }
    pub fn get() -> bool {
        HIDES.load(Relaxed)
    }
}

/// The tests run together in the same process: each thread has its copy.
#[cfg(any(test, feature = "testing"))]
mod published {
    use std::cell::Cell;
    thread_local!(static HIDES: Cell<bool> = const { Cell::new(true) });
    pub fn set(hides: bool) {
        HIDES.set(hides);
    }
    pub fn get() -> bool {
        HIDES.get()
    }
}
pub use published::{get as hides_user, set as publish};

/// A path as the screen shows it.
pub fn shown(path: impl AsRef<Path>) -> String {
    let path = path.as_ref().display().to_string();
    match hides_user() {
        // The long form of Windows, `\\?\C:\Users\ana`.
        true => without_own_home(&path).replace(r"\\?\~", "~"),
        false => path,
    }
}

/// An error or a warning as the screen shows it, translated. A key never appears.
pub fn message(english: &str) -> String {
    let text = crate::i18n::tr_message(english);
    match hides_user() {
        true => redact(&text),
        false => without_secrets(&text),
    }
}

fn without_own_home(text: &str) -> String {
    let home = std::env::home_dir().unwrap_or_default();
    without_home(text, &home.to_string_lossy())
}

fn without_home(text: &str, home: &str) -> String {
    // Also its other forms: the short names of Windows, and the bars written twice.
    static FOLDER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:\b[a-z]:)?[\\/]+(?:users|home)[\\/]+[^\\/\s"'()]+"#).unwrap()
    });
    let mut text = text.to_owned();
    if home.len() > 3 {
        for form in [home.to_owned(), home.replace('\\', "/")] {
            text = text.replace(&form, "~");
        }
    }
    FOLDER.replace_all(&text, "~").into_owned()
}

fn without_secrets(text: &str) -> String {
    // Each rule keeps in group 1, and in `end`, what may stay.
    static RULES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        [
            r"(?i)()\bauthorization\b[^\r\n]*",
            r"(?i)(\bbearer\s+)\S+",
            // The user and password of an address: https://ana:password@server
            r"(\b[a-z][a-z0-9+.-]*://)[^\s/@]+(?<end>@)",
            // The invite of a session: server:port/project#secret
            r"(\S+:\d+/[^\s#]*#)\S+",
            // The keys of who writes them with a beginning of their own.
            r"()\b(?:sk|pk|rk|gsk|xai|ghp|gho|ghu|ghs|ghr|github_pat|glpat|hf)[-_][A-Za-z0-9_-]{12,}",
            r"()\bAIza[A-Za-z0-9_-]{20,}",
            r#"(?i)(\b(?:api[_-]?key|token|password|passwd|senha|secret)["']?\s*[=:]\s*["']?)[^\s"'&,;]+"#,
        ]
        .iter()
        .map(|rule| Regex::new(rule).unwrap())
        .collect()
    });
    // A network address, recognized by the port or by the `//` before it: without this
    // the version 1.2.3.4 of a package would be one too.
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(//)?(\b(?:\d{1,3}\.){3}\d{1,3}\b|\[[0-9a-f:]{3,}\])(:\d+)?").unwrap()
    });
    let mut text = text.to_owned();
    for rule in RULES.iter() {
        if rule.is_match(&text) {
            text = rule
                .replace_all(&text, format!("${{1}}{HIDDEN}${{end}}"))
                .into_owned();
        }
    }
    let address = |found: &regex::Captures<'_>| {
        let is_address = found.get(1).is_some() || found.get(3).is_some();
        let is_here = found[2].starts_with("127.") || matches!(&found[2], "0.0.0.0" | "[::1]");
        match is_address && !is_here {
            true => format!("{}{HIDDEN}", found.get(1).map_or("", |m| m.as_str())),
            false => found[0].to_owned(),
        }
    };
    ADDRESS.replace_all(&text, address).into_owned()
}

#[test]
fn the_folder_of_the_user_becomes_a_tilde() {
    let log = "(C:/Users/José Ção/tese/main.tex \"C:\\Users\\José Ção\\a b.tex\" C:\\Users\\JOSÇÃ~1\\x /home/ana/y.tex C:\\\\Users\\\\ana\\\\z)";
    assert_eq!(
        without_home(log, "C:\\Users\\José Ção"),
        "(~/tese/main.tex \"~\\a b.tex\" ~\\x ~/y.tex ~\\\\z)"
    );
}

#[test]
fn secrets_go_and_the_rest_of_the_line_stays() {
    for (text, clean) in [
        ("ação 🌊 v1.2.3.4 (l.12) #1", "ação 🌊 v1.2.3.4 (l.12) #1"),
        ("Authorization: Basic abc\nfim", "[REDACTED]\nfim"),
        ("enviou Bearer abc.def", "enviou Bearer [REDACTED]"),
        (
            "fatal: https://ana:ghp_x@github.com/a/b.git",
            "fatal: https://[REDACTED]@github.com/a/b.git",
        ),
        (
            "ws://100.64.0.2:8420/tese#q1w2",
            "ws://[REDACTED]/tese#[REDACTED]",
        ),
        (
            "api_key = \"abc123\", senha: x",
            "api_key = \"[REDACTED]\", senha: [REDACTED]",
        ),
        ("a chave sk-proj-abcdefghijkl", "a chave [REDACTED]"),
        (
            "em 127.0.0.1:8420 e [::1]:80",
            "em 127.0.0.1:8420 e [::1]:80",
        ),
        ("de 192.168.0.7:52100", "de [REDACTED]"),
    ] {
        assert_eq!(without_secrets(text), clean);
    }
}

#[test]
fn the_screen_shows_the_name_of_the_person_only_when_asked() {
    let home = std::env::home_dir().unwrap();
    let path = home.join("tese ção 🌊").join("main.tex");
    let long = format!(r"\\?\{}", path.display());
    let error = format!("Could not open {}: token=abc", path.display());
    let hidden = Path::new("~").join("tese ção 🌊").join("main.tex");
    assert_eq!(shown(&path), hidden.display().to_string());
    assert_eq!(shown(long), hidden.display().to_string());
    assert!(!message(&error).contains(&*home.to_string_lossy()));
    publish(false);
    assert_eq!(shown(&path), path.display().to_string());
    // A key does not appear either way.
    assert!(message(&error).contains(&*home.to_string_lossy()));
    assert!(message(&error).ends_with("token=[REDACTED]"));
}
