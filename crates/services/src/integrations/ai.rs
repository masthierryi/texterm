//! Talks to a language model, on this computer or of a service.
//!
//! The idea: almost all of them speak the same protocol, the one of OpenAI; an address
//! and a key are enough. The answer is shown while it arrives. What goes along is what
//! the person attached and, if allowed, the text around the cursor, with a limit that is
//! seen before sending. In: the messages. Out: the text and how much it cost.
use crate::{
    config::Config,
    i18n::{Strings, message},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    path::{Component, Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

pub const PROVIDERS: [(&str, &str, &str); 4] = [
    (
        "https://api.openai.com/v1",
        "gpt-4.1-mini",
        "OPENAI_API_KEY",
    ),
    (
        "https://generativelanguage.googleapis.com/v1beta/openai",
        "gemini-2.5-flash",
        "GEMINI_API_KEY",
    ),
    (
        "https://openrouter.ai/api/v1",
        "openai/gpt-4.1-mini",
        "OPENROUTER_API_KEY",
    ),
    ("http://localhost:11434/v1", "llama3.2", ""),
];
pub const MAX_HISTORY_TURNS: usize = 6;
const FILE_LIMIT: usize = 4000;

#[derive(Serialize, Deserialize, Clone)]
pub struct Message {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub truncated: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    // The history is only for the screen. payload() sends only the role and the content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<Excerpt>,
}

/// The lines a question is about, which the answer may bring back corrected.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Excerpt {
    pub path: PathBuf,
    /// Of the first line, from 1.
    pub line: usize,
    pub text: String,
}
impl Excerpt {
    /// An error is often noticed after where it is: more lines before than after.
    pub fn around(path: PathBuf, rope: &ropey::Rope, line: usize) -> Self {
        let first = line.saturating_sub(1 + 20).min(rope.len_lines() - 1);
        let end = (line + 10).clamp(first + 1, rope.len_lines());
        let lines = rope.line_to_char(first)..rope.line_to_char(end);
        Self {
            path,
            line: first + 1,
            text: rope.slice(lines).to_string(),
        }
    }

    pub fn last_line(&self) -> usize {
        self.line + self.text.lines().count().max(1) - 1
    }

    /// What goes after the question: how to answer, and the lines.
    fn request(&self, format: crate::format::Format) -> String {
        let (first, last) = (self.line, self.last_line());
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        format!(
            "\n\nThe problem was reported by the compiler or the editor in {name}, a {} file. \
             Explain the cause in at most three sentences. {} Then write lines {first} to {last} \
             corrected, all of them, in a single code block, changing only what the problem \
             requires. If the correction is outside these lines, say where and write no code \
             block.\n\nLines {first} to {last}:\n```\n{}\n```",
            format.name(),
            crate::i18n::tr("Answer in English."),
            self.text
                .trim_end_matches(['\r', '\n'])
                .replace("\r\n", "\n"),
        )
    }

    /// Where the lines are now: they may have moved, and may be repeated.
    pub fn find(&self, rope: &ropey::Rope) -> Option<std::ops::Range<usize>> {
        let text = rope.to_string();
        let size = self.text.chars().count();
        let was = rope.line_to_char((self.line - 1).min(rope.len_lines() - 1));
        let places = text.match_indices(&self.text);
        let places = places.map(|(at, _)| rope.byte_to_char(at));
        let start = places.min_by_key(|at| at.abs_diff(was))?;
        Some(start..start + size)
    }

    /// The lines of the answer with the end of line of these.
    pub fn corrected(&self, answer: &str) -> String {
        let kept = self.text.trim_end_matches(['\r', '\n']);
        let end = &self.text[kept.len()..];
        let eol = if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let lines: Vec<&str> = answer.trim_end().lines().collect();
        lines.join(eol) + end
    }
}

impl Message {
    pub fn new(role: &str, content: String) -> Self {
        Self {
            role: role.into(),
            content,
            truncated: vec![],
            files: vec![],
            context: None,
            metadata: None,
            excerpt: None,
        }
    }
}

use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub requests: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub rate_limit_remaining: Option<u64>,
    pub rate_limit_limit: Option<u64>,
    pub is_free: bool,
}
type Ledger = BTreeMap<String, BTreeMap<String, Usage>>;
fn usage_path() -> Option<std::path::PathBuf> {
    if cfg!(any(test, feature = "testing")) {
        return None;
    }
    Some(crate::files::folders::local_dir().join("ai_usage.json"))
}
static STATS: LazyLock<Mutex<Ledger>> = LazyLock::new(|| {
    Mutex::new(
        usage_path()
            .and_then(|path| saved(&path))
            .unwrap_or_default(),
    )
});
fn saved(path: &Path) -> Option<Ledger> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
static PRICES: Mutex<BTreeMap<(String, String), bool>> = Mutex::new(BTreeMap::new());

pub fn usage(model: &str) -> Usage {
    STATS
        .lock()
        .unwrap()
        .get(&crate::calendar::today())
        .and_then(|day| day.get(model))
        .cloned()
        .unwrap_or_default()
}

fn parse_models(data: &Value) -> Option<BTreeMap<String, bool>> {
    let mut models = BTreeMap::new();
    for item in data["data"].as_array()? {
        let Some(id) = item["id"].as_str() else {
            continue;
        };
        let id = id.trim().trim_start_matches("models/");
        let lower = id.to_lowercase();
        if id.is_empty()
            || [
                "embedding",
                "whisper",
                "tts",
                "dall-e",
                "imagen",
                "veo",
                "moderation",
                "aqa",
                "babbage",
                "davinci",
            ]
            .iter()
            .any(|word| lower.contains(word))
        {
            continue;
        }
        let price = &item["pricing"];
        models.insert(
            id.to_owned(),
            price["prompt"] == "0" && price["completion"] == "0",
        );
    }
    Some(models)
}

/// The name of the key of this provider in the vault.
pub fn key_name(base_url: &str) -> String {
    crate::vault::name_for("ai", base_url)
}

/// The header with the key of the address: from the vault, or from the environment.
fn authorization(url: &str) -> Option<String> {
    let from_environment = || {
        let provider = PROVIDERS.iter().find(|p| p.0 == url && !p.2.is_empty())?;
        std::env::var(provider.2).ok().filter(|key| !key.is_empty())
    };
    let key = crate::vault::read(&key_name(url));
    let key = key.map(|key| key.expose().to_owned());
    Some(format!("Bearer {}", key.or_else(from_environment)?))
}

pub fn fetch_available_models(base_url: &str) -> Option<BTreeMap<String, bool>> {
    let url = base_url.trim().trim_end_matches('/');
    crate::network::allow(url).ok()?;
    let mut request = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(15))
        .build()
        .get(&format!("{url}/models"));
    if let Some(key) = authorization(url) {
        request = request.set("Authorization", &key);
    }
    let models = parse_models(&request.call().ok()?.into_json().ok()?)?;
    let mut prices = PRICES.lock().unwrap();
    for (id, free) in &models {
        prices.insert((url.to_owned(), id.clone()), *free);
    }
    Some(models)
}

const CHAT: &str = "/chat/completions";

pub struct Client {
    url: String,
    model: String,
}
impl Client {
    pub fn new(c: &Config, model: &str) -> Self {
        let url = c.ai_base_url.trim().trim_end_matches('/');
        Self {
            url: url.into(),
            model: model.trim().into(),
        }
    }

    pub fn complete(
        &self,
        s: &Strings,
        messages: &[Message],
        inline: bool,
    ) -> Result<String, String> {
        self.request(s, CHAT, self.payload(messages, inline), None)
    }

    /// Fills the gap between two texts, with a model made for it. `None` when it is not
    /// one of them.
    pub fn fill(&self, s: &Strings, before: &str, after: &str) -> Option<Result<String, String>> {
        const MODELS: [&str; 8] = [
            "coder",
            "codestral",
            "codellama",
            "codegemma",
            "starcoder",
            "stable-code",
            "granite-code",
            "-fim",
        ];
        let model = self.model.to_lowercase();
        if !MODELS.iter().any(|name| model.contains(name)) {
            return None;
        }
        // Ollama, DeepSeek and others follow OpenAI; Mistral has its own path.
        let path = if self.url.contains("mistral.ai") {
            "/fim/completions"
        } else {
            "/completions"
        };
        let payload = json!({"model": self.model, "prompt": before, "suffix": after,
            "max_tokens": 200, "temperature": 0.2});
        Some(self.request(s, path, payload, None))
    }

    pub fn stream(
        &self,
        s: &Strings,
        messages: &[Message],
        mut emit: impl FnMut(&str) -> bool,
    ) -> Result<String, String> {
        self.request(s, CHAT, self.payload(messages, false), Some(&mut emit))
    }

    fn request(
        &self,
        s: &Strings,
        path: &str,
        mut payload: Value,
        emit: Option<&mut StreamHandler<'_>>,
    ) -> Result<String, String> {
        static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
            ureq::AgentBuilder::new()
                .redirects(0)
                // Limits the silence, not the size: a slow answer may arrive for minutes.
                .timeout_connect(Duration::from_secs(15))
                .timeout_read(Duration::from_secs(90))
                .build()
        });
        if emit.is_some() {
            payload["stream"] = json!(true);
        }
        crate::network::allow(&self.url).map_err(|text| crate::i18n::tr(&text).to_owned())?;
        let mut req = AGENT.post(&format!("{}{path}", self.url));
        if let Some(key) = authorization(&self.url) {
            req = req.set("Authorization", &key);
        } else if PROVIDERS[..3].iter().any(|p| p.0 == self.url) {
            return Err(s.ai_no_key.clone());
        }
        let response = match req.send_json(&payload) {
            Ok(r) | Err(ureq::Error::Status(_, r)) => r,
            Err(_) => return Err(s.ai_connection_error.clone()),
        };
        let status = response.status();
        let header = |key| response.header(key).and_then(|v| v.parse::<u64>().ok());
        let remaining = header("x-ratelimit-remaining-requests");
        let limit = header("x-ratelimit-limit-requests");
        // Some local servers in the format of OpenAI give back a single JSON object, even
        // when the answer is asked for in pieces.
        let data: Value = if status < 300
            && response.content_type() == "text/event-stream"
            && let Some(emit) = emit
        {
            read_stream(BufReader::new(response.into_reader()), s, emit)?
        } else {
            response.into_json().unwrap_or_default()
        };
        let answer = &data["choices"][0];
        let content = answer["message"]["content"].as_str();
        let content = content.or(answer["text"].as_str()).unwrap_or_default();
        let count = |value: &Value| value.as_str().map_or(0, |text| text.chars().count());
        let messages = payload["messages"].as_array().into_iter().flatten();
        let input = messages.map(|m| count(&m["content"])).sum::<usize>()
            + count(&payload["prompt"])
            + count(&payload["suffix"]);
        let estimate = |n: usize| {
            if status < 300 {
                n.div_ceil(4) as u64
            } else {
                0
            }
        };
        let counts = &data["usage"];
        self.record(Usage {
            requests: 1,
            prompt_tokens: counts["prompt_tokens"]
                .as_u64()
                .unwrap_or_else(|| estimate(input)),
            completion_tokens: counts["completion_tokens"]
                .as_u64()
                .unwrap_or_else(|| estimate(content.chars().count())),
            rate_limit_remaining: remaining,
            rate_limit_limit: limit,
            ..Default::default()
        });
        if status >= 300 {
            let said = reason(&data).map(|said| format!(": {said}"));
            let status_text = format!("{status}{}", said.unwrap_or_default());
            let mut error = message(&s.ai_status_error, "status", &status_text);
            if status == 429 {
                error.push_str(" Rate limit reached. Try again later.");
            }
            return Err(error);
        }
        match content.trim() {
            "" => Err(s.ai_response_error.clone()),
            _ => Ok(content.to_owned()),
        }
    }

    fn record(&self, delta: Usage) {
        self.record_in(&mut STATS.lock().unwrap(), usage_path().as_deref(), delta);
    }

    fn record_in(&self, stats: &mut Ledger, path: Option<&Path>, delta: Usage) {
        // Another window may have added its own since the last time.
        if let Some(saved) = path.and_then(saved) {
            *stats = saved;
        }
        let item = stats
            .entry(crate::calendar::today())
            .or_default()
            .entry(self.model.clone())
            .or_default();
        item.requests += delta.requests;
        item.prompt_tokens += delta.prompt_tokens;
        item.completion_tokens += delta.completion_tokens;
        item.rate_limit_remaining = delta.rate_limit_remaining.or(item.rate_limit_remaining);
        item.rate_limit_limit = delta.rate_limit_limit.or(item.rate_limit_limit);
        if let Some(free) = PRICES
            .lock()
            .unwrap()
            .get(&(self.url.clone(), self.model.clone()))
        {
            item.is_free = *free;
        }
        if let Some(path) = path
            && fs::create_dir_all(path.parent().unwrap()).is_ok()
        {
            let _ = crate::files::write_file(path, |file| {
                serde_json::to_writer(file, stats).map_err(std::io::Error::other)
            });
        }
    }

    fn payload(&self, messages: &[Message], inline: bool) -> Value {
        // The examples of a suggestion are not a conversation.
        let first = match inline {
            true => 0,
            false => messages.len().saturating_sub(MAX_HISTORY_TURNS),
        };
        let messages: Vec<_> = messages[first..]
            .iter()
            .map(|m| json!({"role":m.role,"content":m.content}))
            .collect();
        let mut body = json!({"model": self.model, "messages": messages});
        let is_openai = self.url == PROVIDERS[0].0;
        let reasons = is_openai && is_reasoning(&self.model);
        // OpenAI gave the limit another name, which the other services may not know.
        let limit = match is_openai {
            true => "max_completion_tokens",
            false => "max_tokens",
        };
        body[limit] = match (reasons, inline) {
            // The reasoning counts, and with little room no answer is left.
            (true, true) => json!(4000),
            (true, false) => json!(8000),
            (false, true) => json!(400),
            (false, false) => json!(2048),
        };
        if !reasons {
            body["temperature"] = json!(if inline { 0.2 } else { 0.5 });
        }
        body
    }
}

/// The models of OpenAI that refuse `temperature`: o1, o3…, and GPT-5 and later.
fn is_reasoning(model: &str) -> bool {
    let model = model.trim_start_matches("ft:");
    let number = |text: &str| {
        let end = text.find(|c: char| !c.is_ascii_digit());
        text[..end.unwrap_or(text.len())].parse::<u32>().ok()
    };
    let gpt = model.strip_prefix("gpt-").and_then(number);
    gpt.is_some_and(|version| version >= 5) || model.strip_prefix('o').and_then(number).is_some()
}

/// What the service says of an error, in one short line and without keys.
fn reason(data: &Value) -> Option<String> {
    let text = data["error"]["message"]
        .as_str()
        .or(data["error"].as_str())?;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = crate::privacy::redact(&text);
    let mut chars = text.trim_end_matches('.').chars();
    let mut short: String = chars.by_ref().take(200).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    (!short.is_empty()).then_some(short)
}

type StreamHandler<'a> = dyn FnMut(&str) -> bool + 'a;

// Stops reading, and drops the answer, as soon as the tab cancels. An end without the
// closing mark is a broken answer, never a complete one.
fn read_stream(
    reader: impl BufRead,
    s: &Strings,
    emit: &mut dyn FnMut(&str) -> bool,
) -> Result<Value, String> {
    let mut content = String::new();
    let mut usage = Value::Null;
    let mut finished = false;
    for line in reader.lines() {
        let line = line.map_err(|_| s.ai_connection_error.clone())?;
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            if !emit("") {
                return Err(s.ai_busy_error.clone());
            }
            continue;
        };
        if data == "[DONE]" {
            finished = true;
            break;
        }
        let value: Value = serde_json::from_str(data).map_err(|_| s.ai_response_error.clone())?;
        if !value["error"].is_null() {
            return Err(s.ai_response_error.clone());
        }
        let choice = &value["choices"][0];
        let delta = choice["delta"]["content"].as_str().unwrap_or_default();
        if !emit(delta) {
            return Err(s.ai_busy_error.clone());
        }
        content.push_str(delta);
        finished |= choice["finish_reason"].is_string();
        if value["usage"].is_object() {
            usage = value["usage"].clone();
        }
    }
    if !finished {
        return Err(s.ai_connection_error.clone());
    }
    Ok(json!({"choices":[{"message":{"content":content}}],"usage":usage}))
}

static FILE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r#"(?:^|\s)@(?:"([^"]+)"|([^\s,;"]+))"#).unwrap());
fn mention_name<'a>(m: &'a regex::Captures<'_>) -> &'a str {
    m.get(1).map_or_else(
        || m[2].trim_end_matches(['.', ')', ']', '!', '?']),
        |v| v.as_str(),
    )
}

pub fn mentions(prompt: &str) -> Vec<String> {
    let mut names = Vec::new();
    for m in FILE.captures_iter(prompt) {
        let name = mention_name(&m);
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    names
}

/// A typed name that can only be a file. Any other may be `@article{…` or a reference of
/// Typst, and is only a file when it exists.
fn is_document(name: &str) -> bool {
    let extension = Path::new(name).extension().unwrap_or_default();
    ["tex", "typ", "bib", "md"]
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
}

/// The files of a question, without looking at the disk: `known` are the ones picked or
/// already found.
pub fn attachments(prompt: &str, known: &[String]) -> Vec<String> {
    let mut names = candidates(prompt, known);
    names.retain(|name| known.contains(name) || is_document(name));
    names
}

/// Every name that may be a file.
pub fn candidates(prompt: &str, picked: &[String]) -> Vec<String> {
    let mut names = mentions(prompt);
    for name in picked {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

pub fn detach(prompt: &mut String, name: &str) {
    *prompt = FILE
        .replace_all(prompt, |m: &regex::Captures<'_>| {
            if mention_name(m) != name {
                return m[0].to_owned();
            }
            let prefix = m[0].split_once('@').unwrap().0;
            let suffix = m
                .get(2)
                .and_then(|v| v.as_str().strip_prefix(name))
                .unwrap_or_default();
            format!("{prefix}{suffix}")
        })
        .into_owned();
}

pub fn attachment(root: &Path, name: &str) -> Option<(String, bool)> {
    if name.contains(':')
        || Path::new(name)
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    let root = fs::canonicalize(root).ok()?;
    let path = fs::canonicalize(root.join(name)).ok()?;
    if !path.starts_with(&root) || !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take((4 * FILE_LIMIT + 4) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = match std::str::from_utf8(&bytes) {
        Ok(s) => s,
        Err(e) if e.error_len().is_none() && bytes.len() == 4 * FILE_LIMIT + 4 => {
            std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?
        }
        _ => return None,
    };
    if text.contains('\0') {
        return None;
    }
    let mut chars = text.chars();
    let body = chars.by_ref().take(FILE_LIMIT).collect();
    Some((body, chars.next().is_some()))
}

/// Puts the text of the files after the question, and their names in `files`.
pub fn attach(
    root: Option<&Path>,
    prompt: &mut Message,
    s: &Strings,
    format: crate::format::Format,
) -> Result<(), String> {
    // Its text is of a file: an `@` there is not a mention.
    if let Some(excerpt) = &prompt.excerpt {
        prompt.content += &excerpt.request(format);
        return Ok(());
    }
    let picked = std::mem::take(&mut prompt.files);
    for name in candidates(&prompt.content, &picked) {
        let Some((body, truncated)) = root.and_then(|p| attachment(p, &name)) else {
            if picked.contains(&name) || is_document(&name) {
                return Err(message(&s.ai_file_error, "file", &name));
            }
            continue;
        };
        prompt.content.push_str(&format!("\n\n@{name}\n{body}"));
        if truncated {
            prompt.truncated.push(name.clone());
        }
        prompt.files.push(name);
    }
    Ok(())
}

pub fn context_range(rope: &ropey::Rope, cursor: usize) -> std::ops::Range<usize> {
    let line = rope.char_to_line(cursor);
    rope.line_to_char(line.saturating_sub(40))..rope.line_to_char((line + 21).min(rope.len_lines()))
}
pub fn window(rope: &ropey::Rope, cursor: usize) -> String {
    let std::ops::Range { start, end } = context_range(rope, cursor);
    format!(
        "{}<CURSOR>{}",
        rope.slice(start..cursor),
        rope.slice(cursor..end)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streaming_finishes_or_cancels_without_committing_a_broken_response() {
        let s = Strings::default();
        let first = "data: {\"choices\":[{\"delta\":{\"content\":\"ç ã é 🙂\"}}]}\r\n\r\n";
        let body = format!("{first}data: [DONE]\n");
        let mut text = String::new();
        let value = read_stream(body.as_bytes(), &s, &mut |part| {
            text.push_str(part);
            true
        })
        .unwrap();
        assert_eq!(text, "ç ã é 🙂");
        assert_eq!(value["choices"][0]["message"]["content"], text);
        assert!(read_stream(body.as_bytes(), &s, &mut |_| false).is_err());
        assert!(read_stream(first.as_bytes(), &s, &mut |_| true).is_err());
    }

    #[test]
    fn confined_unicode_attachments() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        fs::create_dir(&root).unwrap();
        fs::write(dir.path().join("outside"), "secret").unwrap();
        fs::write(root.join("file a.tex"), "λ".repeat(4001)).unwrap();
        assert!(attachment(&root, "../outside").is_none());
        assert_eq!(
            attachment(&root, "file a.tex"),
            Some(("λ".repeat(4000), true))
        );
        assert_eq!(
            mentions("a@b.com @main.tex, @\"file a.tex\" @main.tex"),
            ["main.tex", "file a.tex"]
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join("outside"), root.join("link")).unwrap();
            assert!(attachment(&root, "link").is_none());
        }
    }
    #[test]
    fn a_typed_name_that_is_not_a_file_is_plain_text() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("dados ç.csv"), "1,2").unwrap();
        let s = Strings::default();
        let attach = |text: &str, picked: &[&str]| {
            let mut asked = Message::new("user", text.into());
            asked.files = picked.iter().map(|name| name.to_string()).collect();
            let format = crate::format::Format::Latex;
            attach(Some(dir.path()), &mut asked, &s, format).map(|()| asked)
        };
        let question = "Why does @article{silva fail, and @fig:ação 🙂?";
        let asked = attach(question, &[]).unwrap();
        assert_eq!(asked.content, question);
        assert!(asked.files.is_empty() && attachments(question, &[]).is_empty());
        let asked = attach("Explain @\"dados ç.csv\"", &[]).unwrap();
        assert!(asked.content.ends_with("1,2"));
        assert_eq!(asked.files, ["dados ç.csv"]);
        for name in ["a.tex", "a.typ", "a.BIB", "a.md"] {
            assert!(attach(&format!("see @{name}"), &[]).is_err());
            assert_eq!(attachments(&format!("see @{name}"), &[]), [name]);
        }
        assert!(attach("explain", &["gone.csv"]).is_err());
    }
    #[test]
    fn loopback_chat_request_uses_bearer_and_json() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut input = BufReader::new(&socket);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(input.read_line(&mut headers).unwrap() > 0);
            }
            assert!(headers.starts_with("POST /v1/chat/completions "));
            let headers = headers.to_ascii_lowercase();
            assert!(headers.contains("authorization: bearer test-token"));
            let size = headers
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "))
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let mut bytes = vec![0; size];
            input.read_exact(&mut bytes).unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["model"], "test");
            assert_eq!(
                body["messages"][0],
                json!({"role":"user","content":"prompt"})
            );
            let reply = r#"{"choices":[{"message":{"content":"answer"}}]}"#;
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nx-ratelimit-remaining-requests: 48\r\nx-ratelimit-limit-requests: 60\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",reply.len()).unwrap();
        });
        // The key of this address goes; the one of another does not.
        crate::vault::write(&key_name(&url), "test-token");
        crate::vault::write(&key_name("https://api.openai.com/v1"), "of-another");
        let client = Client {
            url,
            model: "test".into(),
        };
        let result = client.complete(
            &Strings::default(),
            &[Message::new("user", "prompt".into())],
            false,
        );
        server.join().unwrap();
        assert_eq!(result.unwrap(), "answer");
        let totals = usage("test");
        assert_eq!(
            (
                totals.requests,
                totals.prompt_tokens,
                totals.completion_tokens
            ),
            (1, 2, 2)
        );
        assert_eq!(totals.rate_limit_remaining, Some(48));
        assert_eq!(totals.rate_limit_limit, Some(60));
    }

    #[test]
    fn two_windows_add_to_the_same_usage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai_usage.json");
        let client = Client::new(&Config::default(), "ação");
        let (mut one, mut other) = (Ledger::new(), Ledger::new());
        let add = |window: &mut Ledger| {
            let delta = Usage {
                requests: 1,
                prompt_tokens: 10,
                ..Default::default()
            };
            client.record_in(window, Some(&path), delta);
        };
        add(&mut one);
        add(&mut other);
        add(&mut one);
        for ledger in [one, saved(&path).unwrap()] {
            let usage = &ledger[&crate::calendar::today()]["ação"];
            assert_eq!((usage.requests, usage.prompt_tokens), (3, 30));
        }
    }

    #[test]
    fn discovery_normalizes_filters_and_prices() {
        let data = json!({"data":[{"id":"models/gemini-2.5-flash"},{"id":"free","pricing":{"prompt":"0","completion":"0"}},{"id":"text-embedding-3"},{"id":"WHISPER"}]});
        let list = parse_models(&data).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list["free"]);
        assert!(!list["gemini-2.5-flash"]);
    }
    #[test]
    fn history_caps_and_inline_limits() {
        let client = Client::new(&Config::default(), "test");
        let msgs: Vec<_> = (0..9)
            .map(|i| Message::new("user", i.to_string()))
            .collect();
        let data = client.payload(&msgs, false);
        assert_eq!(data["messages"].as_array().unwrap().len(), 6);
        assert_eq!(data["messages"][0]["content"], "3");
        let data = client.payload(&msgs, true);
        assert_eq!(data["max_tokens"], 400);
        assert_eq!(data["temperature"], 0.2);
    }
    #[test]
    fn each_kind_of_model_receives_the_fields_it_accepts() {
        let fields = |url: &str, model: &str, inline| {
            let client = Client {
                url: url.into(),
                model: model.into(),
            };
            let mut body = client.payload(&[Message::new("user", "ação".into())], inline);
            let body = body.as_object_mut().unwrap();
            assert_eq!(body.remove("model").unwrap(), model);
            assert_eq!(body.remove("messages").unwrap()[0]["content"], "ação");
            Value::Object(body.clone())
        };
        let openai = PROVIDERS[0].0;
        for model in ["o1", "o4-mini", "gpt-5", "gpt-5.4-mini", "gpt-6.3-astra"] {
            let chat = fields(openai, model, false);
            assert_eq!(chat, json!({"max_completion_tokens": 8000}), "{model}");
            let inline = fields(openai, model, true);
            assert_eq!(inline, json!({"max_completion_tokens": 4000}));
        }
        for model in ["gpt-4.1-mini", "gpt-4o", "chatgpt-4o-latest", "omni"] {
            let chat = json!({"max_completion_tokens": 2048, "temperature": 0.5});
            assert_eq!(fields(openai, model, false), chat, "{model}");
        }
        for (url, _, _) in &PROVIDERS[1..] {
            let chat = json!({"max_tokens": 2048, "temperature": 0.5});
            assert_eq!(fields(url, "gpt-5", false), chat);
        }
    }

    #[test]
    fn an_error_shows_what_the_service_said() {
        use std::{io::Write, net::TcpListener};
        let said = |body: String| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/v1", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                let mut input = BufReader::new(socket.try_clone().unwrap());
                let (mut line, mut size) = (String::new(), 0);
                while input.read_line(&mut line).unwrap() > 2 {
                    let header = line.to_ascii_lowercase();
                    if let Some(length) = header.strip_prefix("content-length: ") {
                        size = length.trim().parse().unwrap();
                    }
                    line.clear();
                }
                input.read_exact(&mut vec![0; size]).unwrap();
                write!(socket, "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            let model = "refused".into();
            let client = Client { url, model };
            let asked = [Message::new("user", "prompt".into())];
            let error = client.complete(&Strings::default(), &asked, false);
            server.join().unwrap();
            error.unwrap_err()
        };
        let long = format!(
            "Unsupported\n parameter, key sk-{} {}",
            "a1".repeat(10),
            "ç🙂".repeat(200)
        );
        let error = said(json!({"error": {"message": long}}).to_string());
        assert!(
            error.contains("(HTTP 400: Unsupported parameter, key [REDACTED] ç🙂"),
            "{error}"
        );
        assert!(error.contains("…)") && !error.contains("a1a1"));
        assert!(error.chars().count() < 320, "{error}");
        assert!(said("not json".into()).contains("(HTTP 400)."));
    }
}
