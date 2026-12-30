//! Takes errors and warnings out of the TeX log.
//!
//! The log was made for a terminal of 79 columns: it breaks names in the middle and says
//! which file it is in by opening parentheses. The idea: to read once, from left to
//! right, with the stack of the open files; each known message becomes a clear text and
//! points to the command TeX refused, and not to the beginning of the line.
//!
//! In: the log, whole or in pieces while TeX runs. Out: `Diagnostic`.
use crate::editor::linter::Diagnostic;
use regex::Regex;
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};
static LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(error|warning):\s*)?(.+?\.(?:tex|sty|cls|bib)):(\d+):(?:(\d+):)?\s*(.*)")
        .unwrap()
});
static LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:on (?:input )?line |^l\.\s*|at lines? )(\d+)").unwrap());
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\(\s*"?([^()"]+?\.(?:tex|ltx|sty|cls|bib|aux|bbl|cfg|def|fd|out|toc|ldf|clo|lua|code))"?|[()]"#).unwrap()
});

fn resolve(main: &Path, root: Option<&Path>, name: &str) -> PathBuf {
    let name = name.trim_matches('"').replace('\\', "/");
    let name = name.trim_start_matches("./");
    let local = crate::files::paths::normalize(&main.parent().unwrap_or(Path::new(".")).join(name));
    if !local.is_file()
        && let Some(other) = root.map(|r| r.join(name)).filter(|p| p.is_file())
    {
        return crate::files::paths::normalize(&other);
    }
    local
}

/// TeX writes `l.12 text read` up to where it stopped: the last command or word is what
/// it did not understand. Marks that piece instead of the beginning of the line.
fn point_at_last_token(problem: &mut Diagnostic, read: &str, source: Option<&str>) {
    let start = match read.rfind('\\') {
        Some(at) if read[at + 1..].chars().all(char::is_alphanumeric) => at,
        _ => read.rfind(char::is_whitespace).map_or(0, |at| at + 1),
    };
    let token = &read[start..];
    if token.is_empty() || token.starts_with("...") {
        return;
    }
    if problem.message.starts_with("Undefined control sequence") && token.starts_with('\\') {
        problem.message = format!("Undefined control sequence: {token}");
    }
    // A generated or stale line number can be past EOF. Use TeX's context
    // only when it identifies one source line unambiguously.
    let tail = read.strip_prefix("...").unwrap_or(read);
    let before = source
        .and_then(|text| {
            let mut unique = None;
            let mut count = 0;
            for (i, line) in text.lines().enumerate() {
                let Some(offset) = line.find(tail) else {
                    continue;
                };
                let at = offset + start.checked_sub(read.len() - tail.len())?;
                let column = line.get(..at)?.chars().count();
                if i + 1 == problem.line {
                    return Some(column);
                }
                unique = Some((i + 1, column));
                count += 1;
            }
            let (line, column) = unique.filter(|_| count == 1)?;
            problem.line = line;
            Some(column)
        })
        .or_else(|| (tail == read).then(|| read[..start].chars().count()));
    if let Some(before) = before {
        problem.column = before + 1;
        problem.length = token.chars().count();
    }
}

pub fn parse(path: &Path, root: Option<&Path>, text: &str) -> Vec<Diagnostic> {
    let mut result = Vec::<Diagnostic>::new();
    let mut sources = BTreeMap::new();
    let mut pending: Option<usize> = None;
    let mut stack = Vec::<Option<PathBuf>>::new();
    let mut continuation = None::<usize>;
    static CONTINUED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:\([\w.-]+\)\s+|on (?:input )?line |(?:input )?line \d|(?:on page )?\d+ )")
            .unwrap()
    });
    // TeX breaks the paths at max_print_line, which is usually 79 bytes.
    let mut lines = text.lines().peekable();
    while let Some(raw) = lines.next() {
        let mut joined = std::borrow::Cow::Borrowed(raw);
        let mut width = raw.len();
        while width >= 78
            && (joined.starts_with("LaTeX Warning:")
                || joined.starts_with("Package ") && joined.contains("Warning:")
                || joined.rsplit_once('(').is_some_and(|(_, tail)| {
                    !tail.contains(')') && !tail.ends_with(".tex") && !tail.ends_with(".tex\"")
                }))
            && let Some(next) = lines.peek()
            && !["!", "l.", "Package ", "LaTeX ", ")", "(./"]
                .iter()
                .any(|prefix| next.starts_with(prefix))
        {
            width = next.len();
            joined.to_mut().push_str(lines.next().unwrap());
        }
        let line = joined.trim();
        let lower = line.to_lowercase();
        if let Some(i) = continuation.take()
            && !line.is_empty()
            && (CONTINUED.is_match(line) || joined.starts_with(' '))
            && !line.starts_with('!')
            && !line.starts_with(')')
            && !line.starts_with("LaTeX ")
            && !line.starts_with("Package ")
            && !line.contains(".tex")
            && !line.starts_with("l.")
        {
            result[i].message.push(' ');
            result[i].message.push_str(line);
            if let Some(c) = LINE.captures(&result[i].message) {
                result[i].line = c[1].parse().unwrap_or(1);
            } else {
                continuation = Some(i);
            }
            continue;
        }
        if line.starts_with("l.") {
            if let Some(i) = pending.take()
                && let Some(c) = LINE.captures(line)
            {
                let issue = &mut result[i];
                if let Some(open) = LINE.captures(&issue.message) {
                    // Environment mismatch: l.N points at the end, the message
                    // itself names the opening line.
                    issue.line = open[1].parse().unwrap_or(issue.line).max(1);
                } else {
                    issue.line = c[1].parse().unwrap_or(1).max(1);
                    let read = line[c[0].len()..].trim_start();
                    let source = issue.path.as_ref().and_then(|p| {
                        sources
                            .entry(p.clone())
                            .or_insert_with(|| std::fs::read_to_string(p).ok())
                            .as_deref()
                    });
                    point_at_last_token(issue, read, source);
                }
            }
            continue;
        }
        let warning = lower.contains("warning:")
            || lower.starts_with("warning ")
            || lower.contains("full \\hbox")
            || lower.contains("full \\vbox")
            || (lower.contains("undefined")
                && (lower.contains("reference ") || lower.contains("citation ")));
        let mut file = None;
        let mut column = 1;
        let (number, message) = if let Some(c) = LOCATION.captures(line) {
            file = Some(resolve(path, root, &c[2]));
            let is_error = !warning && c.get(4).is_none();
            pending = is_error.then_some(result.len());
            column = c.get(4).and_then(|m| m.as_str().parse().ok()).unwrap_or(1);
            (c[3].parse().unwrap_or(1), c[5].to_owned())
        } else if let Some(msg) = line.strip_prefix('!') {
            pending = Some(result.len());
            (1, msg.trim().to_owned())
        } else if [
            "undefined control sequence",
            "missing $ inserted",
            "emergency stop",
        ]
        .iter()
        .any(|msg| lower.starts_with(msg))
        {
            pending = Some(result.len());
            (1, line.into())
        } else if warning || lower.starts_with("error:") {
            let n = LINE
                .captures(line)
                .and_then(|c| c[1].parse().ok())
                .unwrap_or(1);
            if warning && !LINE.is_match(line) {
                continuation = Some(result.len());
            }
            (n, line.into())
        } else {
            for token in TOKENS.captures_iter(line) {
                if &token[0] == ")" {
                    stack.pop();
                } else {
                    stack.push(
                        token
                            .get(1)
                            .filter(|m| crate::project::tex(Path::new(m.as_str())))
                            .map(|m| resolve(path, root, m.as_str())),
                    );
                }
            }
            continue;
        };
        result.push(Diagnostic {
            path: file
                .or_else(|| stack.iter().rev().flatten().next().cloned())
                .or_else(|| Some(path.to_owned())),
            line: number.max(1),
            column: column.max(1),
            message,
            warning,
            compiler: true,
            length: 1,
            package: None,
        });
    }
    // Missing $ can also mean a stray underscore. Move only when the
    // linter actually found an unmatched delimiter in this file.
    let mut openings = BTreeMap::new();
    for d in &mut result {
        if d.message.starts_with("Missing $ inserted")
            && let Some(path) = d.path.as_deref()
        {
            let dollars = openings.entry(path).or_insert_with(|| {
                let Some(text) = sources
                    .entry(path.to_owned())
                    .or_insert_with(|| std::fs::read_to_string(path).ok())
                else {
                    return Vec::new();
                };
                let b = DocumentBuffer::new(Some(path.to_owned()), BufferKind::Document, text);
                syntax(&b, &Strings::default())
                    .into_iter()
                    .filter(|p| p.warning && b.rope().get_char(p.position(&b)) == Some('$'))
                    .collect()
            });
            if let Some(i) = dollars.iter().rposition(|p| p.line <= d.line) {
                let open = dollars.remove(i);
                d.line = open.line;
                d.column = open.column;
                d.length = open.length;
            }
        }
    }
    result
}
#[test]
fn file_and_log_positions() {
    let d = parse(
        Path::new("main.tex"),
        None,
        "error: main.tex:7:3: Missing token\n! Undefined command\nl.21 \\bad\nLaTeX Warning: Reference on input line 15.",
    );
    assert_eq!((d[0].line, d[0].column), (7, 3));
    assert_eq!(d[1].line, 21);
    assert!(d[2].warning);
}

#[test]
fn an_error_marks_the_command_that_tex_did_not_know() {
    let log = "! Undefined control sequence.\nl.12 \\input{ação}\\foo\n              \nx\n./main.tex:3: Undefined control sequence.\nl.3 ...çã 🙂 \\bar\n";
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.tex");
    std::fs::write(&main, "a\nb\nção maçã 🙂 \\bar fim\n").unwrap();
    let found = parse(&main, None, log);
    let marks: Vec<_> = found.iter().map(|d| (d.line, d.column, d.length)).collect();
    assert_eq!(marks, [(12, 13, 4), (3, 12, 4)]);
    assert_eq!(found[0].message, "Undefined control sequence: \\foo");
}

#[test]
fn included_errors_follow_the_file_stack() {
    let issues = parse(
        Path::new("book/main.tex"),
        None,
        r#"(./main.tex
(./part one.tex (./nested.tex
! Bad macro.
l.42 \bad
)
Package sample Warning: Bad value
(sample) on input line 8.
)
LaTeX Warning: Main on input line 55."#,
    );
    for (item, (name, line)) in
        issues
            .iter()
            .zip([("nested.tex", 42), ("part one.tex", 8), ("main.tex", 55)])
    {
        assert_eq!(item.path, Some(Path::new("book").join(name)));
        assert_eq!(item.line, line);
    }
    assert_eq!(issues.len(), 3);
}

use crate::editor::{
    buffer::{BufferKind, DocumentBuffer},
    linter::Analyzer,
};
use crate::{files::watch::FileWatch, i18n::Strings};
use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver},
};

/// The diagnostics of the disk are made again off the screen. An open document always
/// counts more, including an unsaved edit that removes the last error of a file.
#[derive(Default)]
pub struct Live {
    folder: Option<PathBuf>,
    /// Only for folders outside the open project, which has its own.
    watch: Option<FileWatch>,
    /// Some file on the disk changed since the last reading.
    stale: bool,
    /// Grows whenever the problems may have changed.
    pub revision: u64,
    active: usize,
    open_paths: Vec<Option<PathBuf>>,
    pending: Option<Receiver<Vec<Diagnostic>>>,
    disk: Vec<Diagnostic>,
    open: BTreeMap<PathBuf, (ropey::Rope, Vec<Diagnostic>)>,
}

fn syntax(buffer: &DocumentBuffer, strings: &Strings) -> Vec<Diagnostic> {
    let mut analyzer = Analyzer::default();
    analyzer.scan(buffer, strings);
    analyzer.diagnostics(buffer)
}

impl Live {
    /// Reads the files of the project again, after something from outside changed them.
    pub fn rescan(&mut self) {
        self.stale = true;
    }

    pub fn update(
        &mut self,
        ctx: &egui::Context,
        main: Option<&Path>,
        watched_root: Option<&Path>,
        buffers: &[DocumentBuffer],
        active: usize,
        strings: &Strings,
    ) {
        let folder = main
            .filter(|p| crate::project::tex(p))
            .and_then(Path::parent);
        if self.folder.as_deref() != folder {
            let is_watched =
                |folder| watched_root.is_some_and(|root| Path::starts_with(folder, root));
            *self = Self {
                folder: folder.map(Path::to_owned),
                watch: folder
                    .filter(|folder| !is_watched(folder))
                    .and_then(|folder| {
                        FileWatch::folder(
                            folder,
                            notify::RecursiveMode::Recursive,
                            ctx.clone(),
                            |event| event.paths.iter().any(|p| crate::project::tex(p)),
                        )
                        .ok()
                    }),
                stale: true,
                revision: self.revision + 1,
                ..Default::default()
            };
        }
        if self.active != active || !self.open_paths.iter().eq(buffers.iter().map(|b| &b.path)) {
            self.active = active;
            self.open_paths = buffers.iter().map(|b| b.path.clone()).collect();
            self.revision += 1;
        }
        let Some(folder) = folder else { return };
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(items) => {
                    self.disk = items;
                    self.revision += 1;
                    self.pending = None;
                }
                // The reading died. Lets the next change start another.
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        self.stale |= self.watch.as_ref().is_some_and(FileWatch::changed);
        if self.stale && self.pending.is_none() {
            self.stale = false;
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let folder = folder.to_owned();
            let ctx = ctx.clone();
            let strings = strings.clone();
            std::thread::spawn(move || {
                let mut paths = super::synctex::tex_files(&folder, None);
                paths.sort();
                let mut result = Vec::new();
                for path in paths {
                    if let Ok(b) = DocumentBuffer::open(path, BufferKind::Document) {
                        result.extend(syntax(&b, &strings));
                    }
                }
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        }
        self.open
            .retain(|path, _| buffers.iter().any(|b| b.path.as_ref() == Some(path)));
        for (index, b) in buffers.iter().enumerate() {
            let Some(path) = b
                .path
                .as_ref()
                .filter(|p| p.starts_with(folder) && crate::project::tex(p))
            else {
                continue;
            };
            if index != active
                && self
                    .open
                    .get(path)
                    .is_none_or(|(old, _)| !old.is_instance(b.rope()))
            {
                self.open
                    .insert(path.clone(), (b.rope().clone(), syntax(b, strings)));
                self.revision += 1;
            }
        }
    }

    /// The problems of all the files of the project, except the active one.
    pub fn issues(&self) -> impl Iterator<Item = &Diagnostic> {
        let active = self.open_paths.get(self.active).and_then(Option::as_ref);
        let open = self
            .open
            .iter()
            .filter(move |(path, _)| Some(*path) != active);
        let disk = self
            .disk
            .iter()
            .filter(|d| !self.open_paths.contains(&d.path));
        open.flat_map(|(_, (_, issues))| issues).chain(disk)
    }
}

#[test]
fn stack_warnings_and_explicit_locations() {
    let issues = parse(
        Path::new("book/main.tex"),
        None,
        r"(./main.tex (./sub/a.tex
Overfull \hbox (3.0pt too wide) in paragraph at lines 4--6
! Missing $ inserted.
l.12 x
)
Citation 'sample' undefined on input line 24.
sub/b.tex:32:7: Undefined control sequence.
Emergency stop.",
    );
    assert_eq!(issues.len(), 5);
    assert_eq!(issues[0].path.as_deref(), Some(Path::new("book/sub/a.tex")));
    assert!(issues[0].warning && issues[0].line == 4);
    assert_eq!(issues[1].line, 12);
    assert_eq!(issues[2].path.as_deref(), Some(Path::new("book/main.tex")));
    assert!(issues[2].warning && issues[2].line == 24);
    assert_eq!((issues[3].line, issues[3].column), (32, 7));
    assert!(!issues[4].warning);
}

#[test]
fn live_unicode_columns_and_literal_text() {
    let b = DocumentBuffer::new(
        Some("sub/a.tex".into()),
        BufferKind::Document,
        "αβ { \\verb|$}| % }\n\\begin{align}\n  \\[\n$$",
    );
    let positions: Vec<_> = syntax(&b, &Strings::default())
        .iter()
        .map(|d| (d.line, d.column))
        .collect();
    assert_eq!(positions, [(1, 4), (2, 1), (3, 3), (4, 1)]);
}

#[test]
fn project_scan_prefers_unsaved_buffers() {
    let root = tempfile::tempdir().unwrap();
    let main = root.path().join("main.tex");
    let child = root.path().join("part.tex");
    let other = root.path().join("sub/chapter.tex");
    std::fs::create_dir(root.path().join("sub")).unwrap();
    std::fs::write(&child, "{").unwrap();
    std::fs::write(&other, "ok\n\\end{table}").unwrap();
    let buffers = [
        DocumentBuffer::new(Some(main.clone()), BufferKind::Document, ""),
        DocumentBuffer::new(Some(child.clone()), BufferKind::Document, "ok\n  $$"),
    ];
    let mut live = Live::default();
    let ctx = egui::Context::default();
    let strings = Strings::default();
    let update = |live: &mut Live| live.update(&ctx, Some(&main), None, &buffers, 0, &strings);
    update(&mut live);
    live.disk = live
        .pending
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let revision = live.revision;
    update(&mut live);
    assert_eq!(live.revision, revision, "nothing changed");
    let issues: Vec<_> = live.issues().cloned().collect();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].path, Some(child));
    assert_eq!((issues[0].line, issues[0].column), (2, 3));
    assert_eq!(issues[1].path, Some(other));
    assert_eq!(issues[1].line, 2);
}

#[test]
fn reported_end_resolves_to_opening_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    std::fs::write(
        &path,
        "\\begin{document}\nç ã é 🙂 $x\nmore\n\\end{document}",
    )
    .unwrap();
    let d = parse(
        &path,
        None,
        "! Missing $ inserted.\nl.4 \\end{document}\n! LaTeX Error: \\begin{itemize} on input line 2 ended by \\end{document}.\nl.4 \\end{document}",
    );
    assert_eq!((d[0].line, d[0].column, d[0].length), (2, 9, 1));
    assert_eq!(d[1].line, 2);
}

#[test]
fn stale_tex_line_recovers_unique_source_context() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    std::fs::write(&path, "first\n  ação 🙂 \\oops more\nlast").unwrap();
    let d = parse(
        &path,
        None,
        "! Undefined control sequence.\nl.999 ação 🙂 \\oops",
    );
    assert_eq!((d[0].line, d[0].column), (2, 10));
}

#[test]
fn missing_dollar_does_not_reuse_a_previous_paragraph() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    std::fs::write(&path, "a $x\n\nfoo_bar\n").unwrap();
    let d = parse(
        &path,
        None,
        "! Missing $ inserted.\nl.2 \n! Missing $ inserted.\nl.3 foo_",
    );
    assert_eq!((d[0].line, d[1].line), (1, 3));
}
