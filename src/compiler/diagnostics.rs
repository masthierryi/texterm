use regex::Regex;
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};
#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub path: Option<PathBuf>,
    pub line: usize,
    pub column: usize,
    pub warning: bool,
    pub message: String,
    pub compiler: bool,
    pub length: usize,
}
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

pub fn parse(path: &Path, root: Option<&Path>, text: &str) -> Vec<Diagnostic> {
    let mut result = Vec::<Diagnostic>::new();
    let mut pending: Option<usize> = None;
    let mut stack = Vec::<Option<PathBuf>>::new();
    let mut continuation = None::<usize>;
    static CONTINUED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:\([\w.-]+\)\s+|on (?:input )?line |(?:input )?line \d|(?:on page )?\d+ )")
            .unwrap()
    });
    // TeX wraps paths at max_print_line (normally 79 bytes).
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
                result[i].line = c[1].parse().unwrap_or(1);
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
            pending = None;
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
        });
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
use crate::i18n::Strings;
use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver},
};

/// Disk diagnostics are refreshed off the UI thread. Open ropes always win,
/// including unsaved edits that remove the last issue in a file.
#[derive(Default)]
pub struct Live {
    folder: Option<PathBuf>,
    watcher: Option<notify::RecommendedWatcher>,
    changes: Option<Receiver<()>>,
    pending: Option<Receiver<Vec<Diagnostic>>>,
    disk: Vec<Diagnostic>,
    open: HashMap<PathBuf, (ropey::Rope, Vec<Diagnostic>)>,
}

fn syntax(buffer: &DocumentBuffer, strings: &Strings) -> Vec<Diagnostic> {
    let mut analyzer = Analyzer::default();
    analyzer.scan(buffer, strings);
    analyzer.diagnostics(buffer)
}

impl Live {
    fn watch(&mut self, ctx: &egui::Context, folder: &Path) {
        use notify::Watcher;
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        if let Ok(mut watcher) =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(event) = event
                    && !matches!(event.kind, notify::EventKind::Access(_))
                    && event.paths.iter().any(|p| crate::project::tex(p))
                {
                    let _ = tx.send(());
                    ctx.request_repaint();
                }
            })
            && watcher
                .watch(folder, notify::RecursiveMode::Recursive)
                .is_ok()
        {
            self.watcher = Some(watcher);
            self.changes = Some(rx);
        }
    }

    pub fn extend(
        &mut self,
        ctx: &egui::Context,
        main: Option<&Path>,
        buffers: &[DocumentBuffer],
        active: usize,
        strings: &Strings,
        issues: &mut Vec<Diagnostic>,
    ) {
        let folder = main
            .filter(|p| crate::project::tex(p))
            .and_then(Path::parent);
        let changed = self.folder.as_deref() != folder;
        if changed {
            *self = Self::default();
            self.folder = folder.map(Path::to_owned);
            if let Some(folder) = folder {
                self.watch(ctx, folder);
            }
        }
        let Some(folder) = folder else { return };
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(items) => {
                    self.disk = items;
                    self.pending = None;
                }
                // The scan died. Allow the next change to start another one.
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if changed
            || self.pending.is_none()
                && self
                    .changes
                    .as_ref()
                    .is_some_and(|rx| rx.try_iter().count() > 0)
        {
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
                    if let Ok(b) = DocumentBuffer::open(path, BufferKind::Tex) {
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
            if index == active {
                continue;
            }
            if self
                .open
                .get(path)
                .is_none_or(|(old, _)| !old.is_instance(b.rope()))
            {
                self.open
                    .insert(path.clone(), (b.rope().clone(), syntax(b, strings)));
            }
            issues.extend(self.open[path].1.iter().cloned());
        }
        issues.extend(
            self.disk
                .iter()
                .filter(|d| !buffers.iter().any(|b| b.path == d.path))
                .cloned(),
        );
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
        BufferKind::Tex,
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
        DocumentBuffer::new(Some(main.clone()), BufferKind::Tex, ""),
        DocumentBuffer::new(Some(child.clone()), BufferKind::Tex, "ok\n  $$"),
    ];
    let mut live = Live::default();
    let mut issues = Vec::new();
    let ctx = egui::Context::default();
    let strings = Strings::default();
    live.extend(&ctx, Some(&main), &buffers, 0, &strings, &mut issues);
    live.disk = live
        .pending
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    issues.clear();
    live.extend(&ctx, Some(&main), &buffers, 0, &strings, &mut issues);
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].path, Some(child));
    assert_eq!((issues[0].line, issues[0].column), (2, 3));
    assert_eq!(issues[1].path, Some(other));
    assert_eq!(issues[1].line, 2);
}
