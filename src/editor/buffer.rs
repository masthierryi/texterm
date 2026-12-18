use regex::Regex;
use ropey::Rope;
use std::{fs, io, ops::Range, path::PathBuf, sync::LazyLock};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BufferKind {
    Tex,
    Snippets,
    Keybinds,
    Themes,
    Recipes,
}

#[derive(Clone)]
pub struct DocumentBuffer {
    pub snippet_session: crate::snippets::engine::SnippetSession,
    pub path: Option<PathBuf>,
    pub session_created_images: Vec<PathBuf>,
    image_versions: std::collections::HashMap<PathBuf, (u64, Option<std::time::SystemTime>)>,
    pub kind: BufferKind,
    pub rope: Rope,
    pub cursor: usize,
    pub selection: Option<usize>,
    typing: Option<(usize, std::time::Instant)>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    saved: Rope,
    pub dirty: bool,
    pub review_snapshot: bool,
    pub(super) fold_options: super::folding::FoldOptions,
    pub(super) fold_cache: Option<(
        Rope,
        std::sync::Arc<std::collections::BTreeMap<usize, usize>>,
    )>,
    pub collapsed: std::collections::BTreeSet<usize>,
}

#[derive(Clone)]
struct Snapshot {
    review_snapshot: bool,
    rope: Rope,
    cursor: usize,
    selection: Option<usize>,
    collapsed: std::collections::BTreeSet<usize>,
}

pub fn drag_target(clip: egui::Rect, pos: egui::Pos2) -> (egui::Pos2, f32) {
    let edge = 16_f32.min(clip.height() / 2.);
    let speed = (clip.top() + edge - pos.y).max(0.) - (pos.y - clip.bottom() + edge).max(0.);
    (clip.clamp(pos), (speed * 0.3).clamp(-9., 9.))
}
#[test]
fn drag_outside_across_blank_lines() {
    let mut b = DocumentBuffer::new(None, BufferKind::Tex, "çã\r\n\r\né🙂");
    let rect = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(80., 60.));
    for (y, target, expected) in [(90., 100, 8), (30., 5, 4), (-20., 0, 0)] {
        let (p, speed) = drag_target(rect, egui::pos2(110., y));
        assert!(rect.contains(p));
        assert_eq!(speed.signum(), (30.0 - y).signum());
        b.drag_to(1, target);
        assert_eq!((b.selection, b.cursor), (Some(1), expected));
    }
}
impl DocumentBuffer {
    pub fn drag_to(&mut self, anchor: usize, target: usize) {
        self.cursor = target.min(self.len());
        self.cursor = self.cursor.min(self.line_end(self.line()));
        let anchor = anchor.min(self.len());
        self.selection = Some(anchor.min(self.line_end(self.rope.char_to_line(anchor))));
        self.typing = None;
    }
    pub fn new(path: Option<PathBuf>, kind: BufferKind, text: &str) -> Self {
        let rope = Rope::from_str(text);
        Self {
            snippet_session: Default::default(),
            path,
            kind,
            session_created_images: vec![],
            image_versions: Default::default(),
            saved: rope.clone(),
            rope,
            cursor: 0,
            selection: None,
            typing: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dirty: false,
            review_snapshot: false,
            fold_cache: None,
            fold_options: Default::default(),
            collapsed: Default::default(),
        }
    }

    pub fn open(path: PathBuf, kind: BufferKind) -> io::Result<Self> {
        let text = fs::read_to_string(&path)?;
        Ok(Self::new(Some(path), kind, &text))
    }

    pub fn track_image(&mut self, path: PathBuf) {
        if let Ok(meta) = path.metadata() {
            self.image_versions
                .insert(path.clone(), (meta.len(), meta.modified().ok()));
        }
        if !self.session_created_images.contains(&path) {
            self.session_created_images.push(path);
        }
    }
    pub fn discard_images(&mut self) -> io::Result<()> {
        self.settle_images(None)
    }
    fn settle_images(&mut self, text: Option<&str>) -> io::Result<()> {
        let mut error = None;
        self.session_created_images.retain(|path| {
            let retained = text.is_some_and(|source| {
                path.file_name()
                    .is_some_and(|name| source.contains(name.to_string_lossy().as_ref()))
            });
            if !retained {
                let remove = || -> io::Result<()> {
                    let metadata = fs::symlink_metadata(path)?;
                    if !metadata.is_file() || path.canonicalize()? != *path {
                        return Ok(());
                    }
                    if let Some(version) = self.image_versions.get(path)
                        && *version != (metadata.len(), metadata.modified().ok())
                    {
                        return Ok(());
                    }
                    fs::remove_file(path)
                };
                if let Err(e) = remove()
                    && e.kind() != io::ErrorKind::NotFound
                {
                    error = Some(e);
                    return true;
                }
            }
            self.image_versions.remove(path);
            false
        });
        error.map_or(Ok(()), Err)
    }
    pub fn save_to(&mut self, path: PathBuf) -> io::Result<()> {
        crate::config::write_file(&path, |file| {
            let mut file = io::BufWriter::new(file);
            self.rope.write_to(&mut file)?;
            io::Write::flush(&mut file)
        })?;
        self.finish_save(path)
    }
    pub fn finish_save(&mut self, path: PathBuf) -> io::Result<()> {
        self.path = Some(path);
        self.typing = None;
        self.saved = self.rope.clone();
        self.dirty = false;
        self.review_snapshot = false;
        if self.session_created_images.is_empty() {
            return Ok(());
        }
        self.settle_images(Some(&self.rope.to_string()))
    }

    pub fn len(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn line(&self) -> usize {
        self.rope.char_to_line(self.cursor)
    }

    pub fn column(&self) -> usize {
        self.cursor - self.rope.line_to_char(self.line())
    }

    pub fn line_range(&self, line: usize) -> Range<usize> {
        self.rope.line_to_char(line)..self.rope.line_to_char(line + 1)
    }

    // Rope clones share an immutable root until the next edit, including undo/redo.
    pub fn same_revision(&self, source: &Rope) -> bool {
        self.rope.is_instance(source)
    }

    pub fn line_end(&self, line: usize) -> usize {
        let range = self.line_range(line);
        let text = self.rope.slice(range.clone());
        range.end
            - text
                .chars_at(text.len_chars())
                .reversed()
                .take_while(|c| matches!(c, '\n' | '\r'))
                .count()
    }

    pub fn selected(&self) -> Range<usize> {
        let anchor = self.selection.unwrap_or(self.cursor);
        self.cursor.min(anchor)..self.cursor.max(anchor)
    }

    pub fn move_to(&mut self, position: usize, extend: bool) {
        self.typing = None;
        self.selection = extend.then_some(self.selection.unwrap_or(self.cursor));
        self.cursor = position.min(self.len());
    }

    pub fn reveal_position(&mut self, pos: usize) {
        self.move_to(pos, false);
        if !self.collapsed.is_empty() {
            let line = self.line();
            let folds = self.cached_folds();
            self.collapsed.retain(|start| {
                !(*start < line && folds.get(start).is_some_and(|end| line <= *end))
            });
        }
    }
    pub fn vertical(&mut self, offset: isize, extend: bool) {
        let mut target = self
            .line()
            .saturating_add_signed(offset)
            .min(self.rope.len_lines() - 1);
        if !self.collapsed.is_empty() {
            let folds = self.cached_folds();
            for start in &self.collapsed {
                if let Some(end) = folds.get(start)
                    && target > *start
                    && target <= *end
                {
                    target = if offset > 0 && end + 1 < self.rope.len_lines() {
                        end + 1
                    } else {
                        *start
                    };
                    break;
                }
            }
        }
        self.move_to(
            (self.rope.line_to_char(target) + self.column()).min(self.line_end(target)),
            extend,
        );
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            review_snapshot: self.review_snapshot,
            rope: self.rope.clone(),
            cursor: self.cursor,
            selection: self.selection,
            collapsed: self.collapsed.clone(),
        }
    }

    fn checkpoint(&mut self) {
        self.typing = None;
        if self.undo_stack.len() == 256 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.snapshot());
        self.redo_stack.clear();
    }

    fn restore(&mut self, state: Snapshot) {
        self.typing = None;
        self.snippet_session = Default::default();
        self.review_snapshot = state.review_snapshot;
        self.rope = state.rope;
        self.cursor = state.cursor;
        self.selection = state.selection;
        self.collapsed = state.collapsed;
        self.dirty = self.rope != self.saved;
    }

    pub fn undo(&mut self) {
        if let Some(state) = self.undo_stack.pop() {
            self.redo_stack.push(self.snapshot());
            self.restore(state);
        }
    }

    pub fn redo(&mut self) {
        if let Some(state) = self.redo_stack.pop() {
            self.undo_stack.push(self.snapshot());
            self.restore(state);
        }
    }

    pub(crate) fn edit(&mut self, range: Range<usize>, text: &str) {
        let lines = self.rope.len_lines();
        let last = self.rope.char_to_line(range.end);
        let first = self.rope.char_to_line(range.start);
        let at_start = self.rope.line_to_char(first) == range.start;
        let ordinary = first == last
            && self
                .fold_cache
                .as_ref()
                .is_some_and(|(source, _)| self.same_revision(source))
            && self.ordinary_line(first);
        self.cursor = range.start + text.chars().count();
        self.selection = None;
        self.rope.remove(range.clone());
        self.rope.insert(range.start, text);
        if ordinary
            && lines == self.rope.len_lines()
            && self.ordinary_line(first)
            && let Some((source, _)) = &mut self.fold_cache
        {
            *source = self.rope.clone();
        }
        if !self.collapsed.is_empty() && (lines != self.rope.len_lines() || first != last) {
            let delta = self.rope.len_lines() as isize - lines as isize;
            self.collapsed = self
                .collapsed
                .iter()
                .filter_map(|&line| {
                    if line < first || (line == first && !at_start) {
                        Some(line)
                    } else if line >= last {
                        line.checked_add_signed(delta)
                    } else {
                        None
                    }
                })
                .collect();
        }
        self.dirty = self.rope != self.saved;
    }

    pub fn restore_snapshot(&mut self, text: &str) {
        self.replace(0..self.len(), text);
        self.move_to(0, false);
        self.review_snapshot = self.dirty;
    }

    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        let text = self.normalize_newlines(text);
        self.checkpoint();
        self.edit(range, &text);
    }

    pub fn newline(&self) -> &'static str {
        let line = self.rope.line(0);
        let mut ending = line.chars_at(line.len_chars()).reversed();
        if ending.next() == Some('\n') && ending.next() == Some('\r') {
            "\r\n"
        } else {
            "\n"
        }
    }

    fn normalize_newlines<'a>(&self, text: &'a str) -> std::borrow::Cow<'a, str> {
        if self.newline() == "\r\n" && text.contains('\n') {
            return text.replace("\r\n", "\n").replace('\n', "\r\n").into();
        }
        text.into()
    }

    pub fn insert(&mut self, text: &str, width: usize) {
        self.insert_edit(text, width, false);
    }
    fn insert_edit(&mut self, text: &str, width: usize, join: bool) {
        if text.is_empty() {
            return;
        }
        let text = self.normalize_newlines(text);
        if !join {
            self.checkpoint();
        }
        self.edit(self.selected(), &text);
        if self.kind == BufferKind::Tex
            && !text.contains('\n')
            && self.cursor == self.line_end(self.line())
        {
            let start = self.rope.line_to_char(self.line());
            let line = self.rope.slice(start..self.cursor).to_string();
            let body = line.trim_start_matches([' ', '\t']);
            if body.starts_with('}') || ITEM.is_match(body) || END.is_match(body) {
                let mut state = Indentation::default();
                for previous in self.rope.lines().take(self.line()) {
                    state.advance(&previous.to_string());
                }
                let prefix = line.len() - body.len();
                let indent = state.depth(body) * width;
                if prefix != indent || line[..prefix].contains('\t') {
                    let cursor = self.cursor - prefix + indent;
                    self.edit(start..start + prefix, &" ".repeat(indent));
                    self.cursor = cursor;
                }
            }
        }
    }

    pub fn type_text(&mut self, text: &str, config: &crate::config::Config) {
        let width = config.indent_width;
        if self.kind == BufferKind::Tex && text.len() == 1 && self.selected().is_empty() {
            let c = text.chars().next().unwrap();
            let escaped = self
                .rope
                .slice(..self.cursor)
                .chars_at(self.cursor)
                .reversed()
                .take_while(|c| *c == '\\')
                .count()
                % 2
                == 1;
            if !escaped && "})]$".contains(c) && self.rope.get_char(self.cursor) == Some(c) {
                if c == '}' && self.cursor + 1 == self.line_end(self.line()) {
                    let start = self.line_range(self.line()).start;
                    let text = self.rope.slice(start..=self.cursor).to_string();
                    if END.is_match(text.trim_start()) {
                        let mut state = Indentation::default();
                        for prior in self.rope.lines().take(self.line()) {
                            state.advance(&prior.to_string());
                        }
                        let desired = state.depth(text.trim_start()) * width;
                        let leading = text.len() - text.trim_start().len();
                        if leading != desired {
                            let end = self.cursor - leading + desired + 1;
                            self.replace(start..start + leading, &" ".repeat(desired));
                            self.move_to(end, false);
                            return;
                        }
                    }
                }
                self.move_to(self.cursor + 1, false);
                return;
            }
            if !escaped && let Some(i) = "{[($".find(c) {
                let end = "}])$".as_bytes()[i] as char;
                self.insert(&format!("{c}{end}"), width);
                self.move_to(self.cursor - 1, false);
                return;
            }
        }
        let word = config.undo_grouping == crate::config::UndoGrouping::Smart
            && text.chars().count() == 1
            && text.chars().all(|c| c.is_alphanumeric() || c == '_');
        // Replacing a selection starts a new undo step. Let the rest of
        // that word join it, keeping ordinary Vim insertion per character.
        let replacing = !self.selected().is_empty();
        let now = std::time::Instant::now();
        let join = word
            && !replacing
            && self.typing.is_some_and(|(cursor, time)| {
                cursor == self.cursor
                    && now.duration_since(time) < std::time::Duration::from_millis(500)
            });
        self.insert_edit(text, width, join);
        self.typing = (word && (config.editor_mode != "vim" || replacing || join))
            .then_some((self.cursor, now));
    }

    fn selected_lines(&self) -> (usize, usize) {
        let r = self.selected();
        (
            self.rope.char_to_line(r.start),
            self.rope.char_to_line(r.end.saturating_sub(1).max(r.start)),
        )
    }
    pub fn indent(&mut self, width: usize, remove: bool) {
        if !remove && self.selected().is_empty() {
            self.insert(&" ".repeat(width), width);
            return;
        }
        self.edit_prefixes(|line| {
            if remove {
                (
                    line.chars().take(width).take_while(|c| *c == ' ').count(),
                    String::new(),
                )
            } else {
                (0, " ".repeat(width))
            }
        });
    }
    pub fn comment(&mut self) {
        let (a, b) = self.selected_lines();
        let remove = (a..=b).all(|i| self.rope.line(i).to_string().trim_start().starts_with('%'));
        self.edit_prefixes(|line| {
            let indent = line.chars().take_while(|c| matches!(c, ' ' | '\t')).count();
            let body = &line[indent..];
            if remove {
                (
                    indent + if body.starts_with("% ") { 2 } else { 1 },
                    line[..indent].into(),
                )
            } else {
                (indent, format!("{}% ", &line[..indent]))
            }
        });
    }
    fn edit_prefixes(&mut self, edit: impl Fn(&str) -> (usize, String)) {
        let (a, b) = self.selected_lines();
        self.checkpoint();
        for i in (a..=b).rev() {
            let start = self.rope.line_to_char(i);
            let (old, new) = edit(&self.rope.line(i).to_string());
            let shift = |p: usize| {
                if p < start {
                    p
                } else {
                    start + new.chars().count() + p.saturating_sub(start + old)
                }
            };
            self.selection = self.selection.map(shift);
            self.cursor = shift(self.cursor);
            self.rope.remove(start..start + old);
            self.rope.insert(start, &new);
        }
        self.dirty = self.rope != self.saved;
    }
    pub fn move_lines(&mut self, down: bool) {
        let (a, b) = self.selected_lines();
        if (!down && a == 0) || (down && b + 1 >= self.rope.len_lines()) {
            return;
        }
        let first = if down { a } else { a - 1 };
        let last = if down { b + 1 } else { b };
        let range = self.line_range(first).start..self.line_end(last);
        let mut lines: Vec<_> = (first..=last)
            .map(|i| {
                self.rope
                    .slice(self.line_range(i).start..self.line_end(i))
                    .to_string()
            })
            .collect();
        let shift = if down {
            (lines.last().unwrap().chars().count() + self.newline().len()) as isize
        } else {
            -((lines[0].chars().count() + self.newline().len()) as isize)
        };
        if down {
            lines.rotate_right(1)
        } else {
            lines.rotate_left(1)
        }
        let cursor = self.cursor;
        let anchor = self.selection;
        self.replace(range, &lines.join(self.newline()));
        self.cursor = cursor.saturating_add_signed(shift).min(self.len());
        self.selection = anchor.map(|p| p.saturating_add_signed(shift).min(self.len()));
    }
    pub fn empty_pair(&self) -> bool {
        self.kind == BufferKind::Tex
            && self.selected().is_empty()
            && self.cursor > 0
            && matches!(
                (
                    self.rope.get_char(self.cursor - 1),
                    self.rope.get_char(self.cursor)
                ),
                (Some('{'), Some('}'))
                    | (Some('['), Some(']'))
                    | (Some('('), Some(')'))
                    | (Some('$'), Some('$'))
            )
    }

    pub fn enter(&mut self, width: usize) {
        self.enter_line(width, false);
    }
    pub fn enter_line(&mut self, width: usize, list_item: bool) {
        let range = self.selected();
        let line = self.rope.char_to_line(range.start);
        let prefix = self
            .rope
            .slice(self.rope.line_to_char(line)..range.start)
            .to_string();
        let mut indent: String = prefix
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .collect();
        if self.kind == BufferKind::Tex {
            let mut state = Indentation::default();
            for previous in self.rope.lines().take(line) {
                state.advance(&previous.to_string());
            }
            let before = state.depth(prefix.trim_start());
            state.advance(&prefix);
            let after = state.depth("");
            if state.nesting.last().is_some_and(is_list) {
                // Keep the actual row indentation, including tabs and custom list spacing.
                if list_item {
                    indent.push_str(r"\item ");
                }
            } else if after > before {
                indent.push_str(&" ".repeat((after - before) * width));
            }
        }
        self.replace(range, &format!("{}{indent}", self.newline()));
    }

    pub fn smart_reindent(&mut self, range: Range<usize>, width: usize) {
        if self.kind != BufferKind::Tex {
            return;
        }
        let first = self.rope.char_to_line(range.start.min(self.len()));
        let last = self
            .rope
            .char_to_line(range.end.saturating_sub(1).max(range.start).min(self.len()));
        let mut state = Indentation::default();
        let mut edits = Vec::new();
        for (line_number, line) in self.rope.lines().enumerate().take(last + 1) {
            let line = line.to_string();
            let body = line.trim_start_matches([' ', '\t']);
            let leading = line.len() - body.len();
            if line_number >= first {
                let indentation = if body.trim().is_empty() {
                    0
                } else {
                    state.depth(body) * width
                };
                if leading != indentation || line[..leading].contains('\t') {
                    edits.push((self.rope.line_to_char(line_number), leading, indentation));
                }
            }
            state.advance(body);
        }
        if edits.is_empty() {
            return;
        }
        self.checkpoint();
        for &(start, old, new) in edits.iter().rev() {
            self.rope.remove(start..start + old);
            self.rope.insert(start, &" ".repeat(new));
            let shift = |position: usize| {
                if position < start {
                    position
                } else if position <= start + old {
                    start + new
                } else {
                    position - old + new
                }
            };
            self.selection = self.selection.map(shift);
            self.cursor = shift(self.cursor);
        }
        self.dirty = self.rope != self.saved;
    }
}

static STRUCTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\(begin|end)\s*\{([^{}\r\n]+)\}|\\[A-Za-z@]+|\\[^\r\n]|[%{}]")
        .expect("Valid LaTeX structure pattern")
});
static END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\\end\s*\{[^{}]+\}").expect("Valid environment end pattern"));
static ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\\item\b").expect("Valid list item pattern"));

#[derive(Clone, Default)]
struct Indentation {
    nesting: Vec<Scope>,
}

#[derive(Clone)]
enum Scope {
    Environment { name: String, item: bool },
    Brace,
}

impl Indentation {
    fn close_environment(&mut self, name: &str) {
        if let Some(index) = self.nesting.iter().rposition(
            |scope| matches!(scope, Scope::Environment { name: current, .. } if current == name),
        ) {
            self.nesting.truncate(index);
        }
    }

    fn close_brace(&mut self) {
        if let Some(index) = self
            .nesting
            .iter()
            .rposition(|scope| matches!(scope, Scope::Brace))
        {
            self.nesting.remove(index);
        }
    }

    fn depth(&self, mut body: &str) -> usize {
        let mut state = self.clone();
        loop {
            if let Some(rest) = body.strip_prefix('}') {
                state.close_brace();
                body = rest.trim_start();
            } else if let Some(ending) = END.find(body) {
                let closing = ending.as_str();
                let name_start = closing.find('{').unwrap_or_default() + 1;
                state.close_environment(&closing[name_start..closing.len() - 1]);
                body = body[ending.end()..].trim_start();
            } else {
                break;
            }
        }
        let new_item = ITEM.is_match(body);
        let item_scope = new_item
            .then(|| state.nesting.iter().rposition(is_list))
            .flatten();
        state
            .nesting
            .iter()
            .enumerate()
            .map(|(index, scope)| match scope {
                Scope::Environment { name, .. } if name == "document" => 0,
                Scope::Environment { item: true, .. } if Some(index) != item_scope => 2,
                _ => 1,
            })
            .sum()
    }

    fn advance(&mut self, body: &str) {
        if ITEM.is_match(body.trim_start())
            && let Some(Scope::Environment { item, .. }) =
                self.nesting.iter_mut().rev().find(|scope| is_list(scope))
        {
            *item = true;
        }
        for token in STRUCTURE.captures_iter(body) {
            match &token[0] {
                "%" => break,
                "{" => self.nesting.push(Scope::Brace),
                "}" => self.close_brace(),
                _ => match token.get(1).map(|command| command.as_str()) {
                    Some("begin") => self.nesting.push(Scope::Environment {
                        name: token[2].to_owned(),
                        item: false,
                    }),
                    Some("end") => self.close_environment(&token[2]),
                    _ => {}
                },
            }
        }
    }
}

#[test]
fn typing_transactions() {
    use crate::config::{Config, UndoGrouping};
    for smart in [true, false] {
        let config = Config {
            indent_width: 2,
            undo_grouping: if smart {
                UndoGrouping::Smart
            } else {
                UndoGrouping::Character
            },
            ..Default::default()
        };
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "");
        for s in ["🙂", " ", "ç", "ã", "é"] {
            b.type_text(s, &config);
        }
        b.undo();
        assert_eq!(b.rope.to_string(), if smart { "🙂 " } else { "🙂 çã" });
        b.redo();
        b.enter(2);
        b.undo();
        assert_eq!(b.rope.to_string(), "🙂 çãé");
        b.type_text("x", &config);
        if let Some((_, time)) = &mut b.typing {
            *time -= std::time::Duration::from_secs(1);
        }
        b.type_text("y", &config);
        b.undo();
        assert_eq!(b.rope.to_string(), "🙂 çãéx");
        b.move_to(2, false);
        b.move_to(b.len(), true);
        for ch in ["é", "ç", "ã"] {
            b.type_text(ch, &config);
        }
        b.undo();
        assert_eq!(b.rope.to_string(), if smart { "🙂 çãéx" } else { "🙂 éç" });
    }
}
fn is_list(scope: &Scope) -> bool {
    matches!(scope, Scope::Environment { name, .. } if matches!(name.as_str(), "itemize" | "enumerate"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indentation_preserves_crlf_and_aligns_list_items() {
        let original = "\\begin{document}\r\n\\begin{itemize}\r\n\\item First\r\n{continuation\r\n}\r\n\\item Second\r\n\\end{itemize}\r\n\\end{document}\r\n";
        let expected = "\\begin{document}\r\n\\begin{itemize}\r\n  \\item First\r\n    {continuation\r\n    }\r\n  \\item Second\r\n\\end{itemize}\r\n\\end{document}\r\n";
        let mut buffer = DocumentBuffer::new(None, BufferKind::Tex, original);
        buffer.smart_reindent(0..buffer.len(), 2);
        assert_eq!(buffer.rope.to_string(), expected);
        buffer.smart_reindent(0..buffer.len(), 2);
        buffer.undo();
        assert_eq!(buffer.rope.to_string(), original);
        assert!(!buffer.dirty);
        buffer.redo();
        assert_eq!(buffer.rope.to_string(), expected);
    }

    #[test]
    fn typing_a_closer_dedents_in_the_same_undo_step() {
        let mut buffer = DocumentBuffer::new(None, BufferKind::Tex, "\\begin{align}");
        buffer.move_to(buffer.len(), false);
        buffer.enter(2);
        assert_eq!(buffer.rope.to_string(), "\\begin{align}\n  ");
        buffer.insert("\\end{align}", 2);
        assert_eq!(buffer.rope.to_string(), "\\begin{align}\n\\end{align}");
        buffer.undo();
        assert_eq!(buffer.rope.to_string(), "\\begin{align}\n  ");
    }
}

#[test]
fn restoring_a_snapshot_is_undoable_and_needs_explicit_save() {
    let mut b = DocumentBuffer::new(None, BufferKind::Tex, "saved");
    b.replace(0..5, "working");
    b.restore_snapshot("past");
    assert!(b.dirty && b.review_snapshot);
    assert_eq!(b.rope, "past");
    b.undo();
    assert_eq!(b.rope, "working");
    assert!(!b.review_snapshot);
    b.redo();
    assert!(b.review_snapshot);
    assert_eq!(b.rope, "past");
}

#[test]
fn reverse_selection_indent_move_comment_and_undo() {
    let mut b = DocumentBuffer::new(None, BufferKind::Tex, "α\r\n  b\r\nc");
    b.move_to(7, false);
    b.move_to(0, true);
    b.indent(2, false);
    assert_eq!(b.rope.to_string(), "  α\r\n    b\r\nc");
    b.indent(2, true);
    assert_eq!(b.rope.to_string(), "α\r\n  b\r\nc");
    b.comment();
    assert_eq!(b.rope.to_string(), "% α\r\n  % b\r\nc");
    b.comment();
    b.move_lines(true);
    assert_eq!(b.rope.to_string(), "c\r\nα\r\n  b");
    b.undo();
    assert_eq!(b.rope.to_string(), "α\r\n  b\r\nc");
}
