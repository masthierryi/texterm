//! An open document: the text, the cursor, what can be undone and the disk.
//!
//! The idea: the text is a rope (`Rope`), edited and copied in almost constant time; undo
//! keeps the whole rope, and not the list of changes. Everything that changes the text
//! goes through a single function, `apply_edit`, and who needs to know (the session, the
//! spell checker) listens to it. Positions are in characters, never in bytes.
//!
//! In: a file or a text. Out: the same file, with the line ending it had.
use crate::line_endings::fragment_lf;
use crate::{config::MathDelimiters, format::Format};
use regex::Regex;
use ropey::Rope;
use std::{fs, io, ops::Range, path::PathBuf, sync::LazyLock};

mod multiple;
pub mod replica;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BufferKind {
    /// A file of the project, in any `Format`.
    #[serde(alias = "Tex")]
    Document,
    Snippets,
    Keybinds,
    Themes,
    Recipes,
    Dictionary,
}

pub use crate::line_endings::LineEnding;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MutationOrigin {
    LocalUser,
    Remote,
    Undo,
    Redo,
    Rollback,
    ExternalReload,
    Restore,
    Recovery,
}

/// Origin, revision after the edit, range of before in characters with LF, new text with
/// LF.
type MutationHook = std::sync::Arc<dyn Fn(MutationOrigin, u64, Range<usize>, &str) + Send + Sync>;

enum Replacement<'a> {
    Text(&'a str),
    // Keeps the shared structure and the exact bytes of the disk in the copies of the
    // whole document.
    Snapshot(Rope),
}

#[derive(Clone)]
pub struct DocumentBuffer {
    /// Last painted editor offset, restored once when switching back to this tab.
    pub scroll: [f32; 2],
    pub restore_scroll: bool,
    pub snippet_session: crate::snippets::engine::SnippetSession,
    pub path: Option<PathBuf>,
    pub session_created_images: Vec<PathBuf>,
    image_versions: std::collections::HashMap<PathBuf, (u64, Option<std::time::SystemTime>)>,
    pub kind: BufferKind,
    rope: Rope,
    revision: u64,
    // A separator added by the last format command, removable on a second press.
    pub(super) format_space: Option<usize>,
    line_ending: LineEnding,
    pub on_mutation: Option<MutationHook>,
    binding: replica::Binding,
    pub cursor: usize,
    pub selection: Option<usize>,
    pub secondary: Vec<Range<usize>>,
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
    let mut b = DocumentBuffer::new(None, BufferKind::Document, "çã\r\n\r\né🙂");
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
            scroll: [0.; 2],
            restore_scroll: false,
            snippet_session: Default::default(),
            path,
            kind,
            session_created_images: vec![],
            image_versions: Default::default(),
            revision: 0,
            format_space: None,
            on_mutation: None,
            binding: Default::default(),
            line_ending: LineEnding::detect(text).unwrap_or(LineEnding::Lf),
            saved: rope.clone(),
            rope,
            cursor: 0,
            selection: None,
            secondary: Vec::new(),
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
                    let _writer = crate::files::writer_lock::ProjectWriter::local(path)?;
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
    pub fn saved_text(&self) -> &Rope {
        &self.saved
    }
    pub fn save_to(&mut self, path: PathBuf) -> io::Result<()> {
        let _writer = crate::files::writer_lock::ProjectWriter::local(&path)?;
        crate::files::stage_document(&path, |file| {
            let mut file = io::BufWriter::new(file);
            self.rope.write_to(&mut file)?;
            io::Write::flush(&mut file)
        })?
        .publish()?;
        self.finish_save(path)
    }

    /// The file has a text that this document neither read nor wrote.
    pub fn changed_on_disk(&self) -> bool {
        let Some(path) = &self.path else { return false };
        // A deleted file has nothing to lose. Saving tells any other error.
        fs::read(path).is_ok_and(|bytes| {
            std::str::from_utf8(&bytes).map_or(true, |on_disk| self.saved != on_disk)
        })
    }

    /// Drops the unsaved edits in favor of the file. Undo brings them back.
    pub fn use_disk_version(&mut self) -> io::Result<()> {
        let path = self.path.as_ref().ok_or(io::ErrorKind::NotFound)?;
        let text = fs::read_to_string(path)?;
        self.checkpoint();
        self.line_ending = LineEnding::detect(&text).unwrap_or(self.line_ending);
        self.apply_edit(
            0..self.len(),
            Replacement::Snapshot(Rope::from_str(&text)),
            MutationOrigin::ExternalReload,
        );
        self.saved = self.rope.clone();
        self.dirty = false;
        self.review_snapshot = false;
        self.collapsed.clear();
        self.move_to(self.cursor.min(self.len()), false);
        Ok(())
    }

    /// Takes the merged text after another program changed the file.
    pub fn merge_disk(&mut self, disk: &str, merged: &str) {
        self.checkpoint();
        self.saved = Rope::from_str(disk);
        let cursor = self.cursor;
        self.apply_edit(
            0..self.len(),
            Replacement::Snapshot(Rope::from_str(merged)),
            MutationOrigin::ExternalReload,
        );
        self.move_to(cursor.min(self.len()), false);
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

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn trace_mutations(
        &mut self,
    ) -> std::sync::mpsc::Receiver<(MutationOrigin, u64, Range<usize>, String)> {
        let (send, changes) = std::sync::mpsc::channel();
        self.on_mutation = Some(std::sync::Arc::new(move |origin, revision, range, text| {
            send.send((origin, revision, range, text.to_owned()))
                .unwrap();
        }));
        changes
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// The language it is written in. The settings files do not have one.
    pub fn format(&self) -> Format {
        match (&self.kind, &self.path) {
            (BufferKind::Document, Some(path)) => Format::of(path),
            (BufferKind::Document, None) => Format::untitled(),
            _ => Format::Plain,
        }
    }
    /// A `.bib`, which has a syntax of its own.
    pub fn is_bibliography(&self) -> bool {
        let extension = self.path.as_deref().and_then(std::path::Path::extension);
        extension.is_some_and(|extension| extension.eq_ignore_ascii_case("bib"))
    }

    pub fn is_latex(&self) -> bool {
        self.format() == Format::Latex
    }
    #[expect(clippy::len_without_is_empty, reason = "nothing asks for it")]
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

    // The copies of a rope share the same root until the next edit, also when undoing and
    // redoing.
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
        self.secondary.clear();
        self.typing = None;
        self.selection = extend.then_some(self.selection.unwrap_or(self.cursor));
        let at = position.min(self.len());
        self.cursor = at - usize::from(self.splits_crlf(at));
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
        if let Some(file) = &mut self.binding.0 {
            file.checkpoint();
            return;
        }
        if self.undo_stack.len() == 256 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.snapshot());
        self.redo_stack.clear();
    }

    fn restore(&mut self, state: Snapshot, origin: MutationOrigin) {
        self.typing = None;
        self.snippet_session = Default::default();
        self.review_snapshot = state.review_snapshot;
        self.apply_edit(0..self.len(), Replacement::Snapshot(state.rope), origin);
        self.cursor = state.cursor;
        self.selection = state.selection;
        self.collapsed = state.collapsed;
    }

    /// The next step that changes the text: one that left it equal does not spend a key.
    fn step(states: &mut Vec<Snapshot>, now: &ropey::Rope) -> Option<Snapshot> {
        while let Some(state) = states.pop() {
            if state.rope != *now {
                return Some(state);
            }
        }
        None
    }

    pub fn undo(&mut self) {
        if self.binding.0.is_some() {
            self.replay_history(MutationOrigin::Undo);
        } else if let Some(state) = Self::step(&mut self.undo_stack, &self.rope) {
            self.redo_stack.push(self.snapshot());
            self.restore(state, MutationOrigin::Undo);
        }
    }

    pub fn redo(&mut self) {
        if self.binding.0.is_some() {
            self.replay_history(MutationOrigin::Redo);
        } else if let Some(state) = Self::step(&mut self.redo_stack, &self.rope) {
            self.undo_stack.push(self.snapshot());
            self.restore(state, MutationOrigin::Redo);
        }
    }

    /// Cancels a provisional figure or refuses a file name without rolling back the live
    /// revision, letting go of who listens or creating an undo step.
    pub fn rollback(&mut self, before: Self) {
        if !self.same_revision(&before.rope) {
            self.restore(before.snapshot(), MutationOrigin::Rollback);
        }
        self.cursor = before.cursor;
        self.selection = before.selection;
        self.typing = before.typing;
        self.snippet_session = before.snippet_session;
        self.undo_stack = before.undo_stack;
        self.redo_stack = before.redo_stack;
        self.dirty = before.dirty;
    }

    fn splits_crlf(&self, at: usize) -> bool {
        at > 0 && self.rope.get_char(at) == Some('\n') && self.rope.char(at - 1) == '\r'
    }

    /// The only write to the live rope. Who calls takes care of the undo groups and of
    /// any selection rule beyond putting the cursor after the new text.
    fn apply_edit(
        &mut self,
        mut range: Range<usize>,
        replacement: Replacement<'_>,
        origin: MutationOrigin,
    ) {
        assert!(range.start <= range.end && range.end <= self.len());
        // A cursor inside a CRLF stays before it. A deletion that touches one half takes
        // both, so that the file and the LF transaction do not diverge.
        if self.splits_crlf(range.end) {
            if range.is_empty() {
                range.end -= 1;
            } else {
                range.end += 1;
            }
        }
        if self.splits_crlf(range.start) {
            range.start -= 1;
        }
        #[cfg(debug_assertions)]
        let (old_revision, old_len) = {
            for at in [range.start, range.end] {
                debug_assert_eq!(self.rope.byte_to_char(self.rope.char_to_byte(at)), at);
            }
            (self.revision, self.len())
        };
        // Does not build the position map of the whole document when nobody is listening.
        let publish = self.binding.0.is_some()
            && !matches!(
                origin,
                MutationOrigin::Remote | MutationOrigin::Undo | MutationOrigin::Redo
            );
        let transaction = (self.on_mutation.is_some() || publish).then(|| {
            let offsets = self.positions();
            let start = offsets.source(range.start).unwrap();
            let end = offsets.source(range.end).unwrap();
            start..end
        });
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
        let inserted = match replacement {
            Replacement::Text(text) => {
                let text = self.line_ending.render(text);
                self.rope.remove(range.clone());
                self.rope.insert(range.start, &text);
                text.chars().count()
            }
            Replacement::Snapshot(rope) => {
                assert_eq!(range, 0..self.len());
                self.rope = rope;
                self.len()
            }
        };
        self.format_space = None;
        self.revision = self
            .revision
            .checked_add(1)
            .expect("buffer revision exhausted");
        self.secondary.clear();
        self.cursor = range.start + inserted;
        self.selection = None;
        #[cfg(debug_assertions)]
        {
            debug_assert_eq!(self.revision, old_revision + 1);
            debug_assert_eq!(self.len(), old_len - range.len() + inserted);
            for at in [range.start, self.cursor] {
                debug_assert_eq!(self.rope.byte_to_char(self.rope.char_to_byte(at)), at);
            }
        }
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
        if let Some(mut span) = transaction {
            let mut text = self.rope.slice(range.start..self.cursor).to_string();
            if range.start == 0 {
                // A BOM at the beginning is outside the coordinates of the text. If an
                // edit exposes or moves it, it enters the change.
                if self.rope.get_char(self.cursor) == Some('\u{feff}') {
                    span.end += usize::from(range.end != 0);
                    text.push('\u{feff}');
                }
                if text.starts_with('\u{feff}') {
                    text.remove(0);
                }
            }
            let text = fragment_lf(&text);
            if publish && let Some(file) = &mut self.binding.0 {
                file.edit(origin, span.clone(), &text, self.line_ending);
            }
            if let Some(hook) = &self.on_mutation {
                hook(origin, self.revision, span, &text);
            }
        }
    }

    /// Joins an undo group that already exists (typing, mirrors, indentation).
    pub fn edit(&mut self, range: Range<usize>, text: &str) {
        self.apply_edit(range, Replacement::Text(text), MutationOrigin::LocalUser);
    }

    pub fn restore_snapshot(&mut self, text: &str) {
        self.checkpoint();
        self.apply_edit(
            0..self.len(),
            Replacement::Text(text),
            MutationOrigin::Restore,
        );
        self.move_to(0, false);
        self.review_snapshot = self.dirty;
    }

    /// The history already wrote the exact content, and who observes also brings the text
    /// of the disk. Both adopt its line ending and become what is saved.
    fn load_disk_text(&mut self, text: &str, origin: MutationOrigin, cursor: usize) {
        self.line_ending = LineEnding::detect(text).unwrap_or(self.line_ending);
        self.apply_edit(
            0..self.len(),
            Replacement::Snapshot(Rope::from_str(text)),
            origin,
        );
        self.saved = self.rope.clone();
        self.dirty = false;
        self.review_snapshot = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.snippet_session = Default::default();
        self.collapsed.clear();
        self.fold_cache = None;
        self.move_to(cursor, false);
    }

    /// Follows a file that another program changed. Undo brings the text from before: it
    /// may have been written here an instant ago.
    pub fn reload_external(&mut self, text: &str) -> bool {
        if self.dirty || self.rope == text {
            return false;
        }
        if self.binding.0.is_none() {
            self.checkpoint();
        }
        let undo = std::mem::take(&mut self.undo_stack);
        self.load_disk_text(text, MutationOrigin::ExternalReload, self.cursor);
        self.undo_stack = undo;
        true
    }

    pub fn restore_history(&mut self, text: &str) {
        self.load_disk_text(text, MutationOrigin::Restore, 0);
    }

    pub fn recover(&mut self, text: &str, cursor: usize, ending: Option<LineEnding>) {
        self.line_ending = ending
            .or_else(|| LineEnding::detect(text))
            .unwrap_or(self.line_ending);
        self.apply_edit(
            0..self.len(),
            Replacement::Snapshot(Rope::from_str(text)),
            MutationOrigin::Recovery,
        );
        self.move_to(cursor, false);
        self.dirty = true;
        self.review_snapshot = true;
    }

    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        self.checkpoint();
        self.edit(range, text);
    }

    pub fn newline(&self) -> &'static str {
        match self.line_ending {
            LineEnding::Lf => "\n",
            LineEnding::Crlf => "\r\n",
        }
    }

    pub fn insert(&mut self, text: &str, width: usize) {
        self.insert_edit(text, width, false);
    }
    fn insert_edit(&mut self, text: &str, width: usize, join: bool) {
        if text.is_empty() {
            return;
        }
        if !join {
            self.checkpoint();
        }
        self.edit(self.selected(), text);
        if self.is_latex() && !text.contains('\n') && self.cursor == self.line_end(self.line()) {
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
        let has_pairs = self.format() != Format::Plain;
        if has_pairs && text.len() == 1 && self.selected().is_empty() {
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
                if c == '}' && self.is_latex() && self.cursor + 1 == self.line_end(self.line()) {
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
                if config.math_delimiters == MathDelimiters::Smart {
                    self.grow_brackets(c);
                }
                self.move_to(self.cursor + 1, false);
                return;
            }
            let is_sized = config.math_delimiters == MathDelimiters::Always
                && !escaped
                && matches!(c, '(' | '[')
                && self.is_tex_math(self.cursor);
            if is_sized {
                let close = if c == '(' { ')' } else { ']' };
                self.insert(&format!("\\left{c}\\right{close}"), width);
                self.move_to(self.cursor - "\\right)".len(), false);
                return;
            }
            if !escaped && let Some(i) = "{[($".find(c) {
                let end = "}])$".as_bytes()[i] as char;
                self.insert(&format!("{c}{end}"), width);
                self.move_to(self.cursor - 1, false);
                return;
            }
        }
        if has_pairs && !self.selected().is_empty() && self.surround(text, config) {
            return;
        }
        let word = config.undo_grouping == crate::config::UndoGrouping::Smart
            && text.chars().count() == 1
            && text.chars().all(|c| c.is_alphanumeric() || c == '_');
        // Replacing a selection starts a new undo step. The rest of the word joins it,
        // and the common insertion of Vim stays letter by letter.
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

    fn is_tex_math(&self, at: usize) -> bool {
        use super::syntax::{Place, place};
        self.format().has_latex_math() && place(self, at) == Place::Math
    }

    /// On closing a `(` of a formula that has a fraction or a sum inside, both become
    /// `\left(` and `\right)`. Not in `f(x)`: the space `\left` puts before it would be
    /// wrong.
    fn grow_brackets(&mut self, close: char) {
        const TALL: &[&str] = &[
            "\\frac",
            "\\dfrac",
            "\\cfrac",
            "\\binom",
            "\\sum",
            "\\prod",
            "\\int",
            "\\iint",
            "\\oint",
            "\\bigcup",
            "\\bigcap",
            "\\lim",
            "\\begin{",
            "\\left",
            "\\underbrace",
            "\\overbrace",
        ];
        let open = match close {
            ')' => '(',
            ']' => '[',
            _ => return,
        };
        if !self.is_tex_math(self.cursor) {
            return;
        }
        let mut depth = 0;
        let mut at = self.cursor;
        let mut letters = self.rope.chars_at(self.cursor).reversed();
        // A formula does not go beyond this; a loose bracket does not cost the whole
        // file.
        let start = loop {
            let Some(c) = letters.next() else { return };
            at -= 1;
            if self.cursor - at > 4000 || c == '$' {
                return;
            }
            match c {
                c if c == close => depth += 1,
                c if c == open && depth == 0 => break at,
                c if c == open => depth -= 1,
                _ => {}
            }
        };
        let inside = self.rope.slice(start + 1..self.cursor).to_string();
        let before: String = self.rope.slice(start.saturating_sub(6)..start).into();
        // `\(`, `\bigl(` and `\left(` already say the size; `\sqrt[` is an argument.
        let is_free = !before.ends_with('\\')
            && !before
                .rsplit_once('\\')
                .is_some_and(|(_, name)| name.chars().all(char::is_alphabetic));
        if is_free && TALL.iter().any(|name| inside.contains(name)) {
            let end = self.cursor;
            self.replace(start..end, &format!("\\left{open}{inside}\\right"));
        }
    }

    /// Typing a bracket or `$` over a selection wraps it. In a formula, the opening one
    /// makes both grow with the content (`\left( … \right)`) and the closing one puts
    /// them plain.
    fn surround(&mut self, typed: &str, config: &crate::config::Config) -> bool {
        let range = self.selected();
        let before = range
            .start
            .checked_sub(1)
            .and_then(|i| self.rope.get_char(i));
        // In `x^{…}` and `\frac{…}{…}` the brace is a group, not a symbol.
        let is_group =
            typed == "{" && before.is_some_and(|c| "^_}".contains(c) || c.is_alphabetic());
        let grows = matches!(typed, "(" | "[" | "{")
            && !is_group
            && config.math_delimiters != MathDelimiters::Plain
            && self.is_tex_math(range.start);
        let (open, close) = match typed {
            "(" if grows => ("\\left(", "\\right)"),
            "[" if grows => ("\\left[", "\\right]"),
            "{" if grows => ("\\left\\{", "\\right\\}"),
            "(" | ")" => ("(", ")"),
            "[" | "]" => ("[", "]"),
            "{" | "}" => ("{", "}"),
            "$" => ("$", "$"),
            // Over a selection, these are marks, and not letters.
            "*" | "_" | "`" if !self.is_latex() => (typed, typed),
            _ => return false,
        };
        let inside = self.rope.slice(range.clone()).to_string();
        self.replace(range.clone(), &format!("{open}{inside}{close}"));
        let start = range.start + open.chars().count();
        self.move_to(start, false);
        self.move_to(start + range.len(), true);
        true
    }

    fn selected_lines(&self) -> (usize, usize) {
        let r = self.selected();
        (
            self.rope.char_to_line(r.start),
            self.rope.char_to_line(r.end.saturating_sub(1).max(r.start)),
        )
    }
    /// Tab: without a selection, only spaces at the cursor.
    pub fn indent(&mut self, width: usize, remove: bool) {
        if !remove && self.selected().is_empty() {
            self.insert(&" ".repeat(width), width);
            return;
        }
        self.indent_lines(width, remove);
    }

    /// Selects the whole line; again, also the one below.
    pub fn select_line(&mut self) {
        let (first, last) = self.selected_lines();
        let whole = self.line_range(first).start..self.line_range(last).end;
        let last = match self.selected() == whole && whole.end < self.len() {
            true => last + 1,
            false => last,
        };
        self.move_to(whole.start, false);
        self.move_to(self.line_range(last).end, true);
    }

    pub fn indent_lines(&mut self, width: usize, remove: bool) {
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
        let Some((open, close)) = self.format().comment() else {
            return;
        };
        let (a, b) = self.selected_lines();
        let is_blank = |i| self.rope.line(i).chars().all(char::is_whitespace);
        // Blank lines stay blank, unless there is nothing else.
        let lines: Vec<usize> = (a..=b).filter(|&i| a == b || !is_blank(i)).collect();
        let remove = lines
            .iter()
            .all(|&i| self.rope.line(i).to_string().trim_start().starts_with(open));
        self.checkpoint();
        for &i in lines.iter().rev() {
            let line = self.rope.line(i).to_string();
            let line = line.trim_end_matches(['\r', '\n']);
            let start = self.rope.line_to_char(i);
            let end = start + line.chars().count();
            let indent = line.chars().take_while(|c| matches!(c, ' ' | '\t')).count();
            if remove {
                let body = line.trim_start();
                if !close.is_empty() && body.trim_end().ends_with(close) {
                    let spaces = body.len() - body.trim_end().len();
                    let has_space = body.trim_end().ends_with(&format!(" {close}"));
                    let size = close.len() + usize::from(has_space);
                    self.edit_prefix(end - spaces - size, size, "");
                }
                let size = open.len() + usize::from(body[open.len()..].starts_with(' '));
                self.edit_prefix(start + indent, size, "");
            } else {
                if !close.is_empty() {
                    self.edit_prefix(end, 0, &format!(" {close}"));
                }
                self.edit_prefix(start + indent, 0, &format!("{open} "));
            }
        }
    }
    fn edit_prefixes(&mut self, edit: impl Fn(&str) -> (usize, String)) {
        let (a, b) = self.selected_lines();
        self.checkpoint();
        for i in (a..=b).rev() {
            let start = self.rope.line_to_char(i);
            let (old, new) = edit(&self.rope.line(i).to_string());
            self.edit_prefix(start, old, &new);
        }
    }

    fn edit_prefix(&mut self, start: usize, old: usize, new: &str) {
        if old == 0 && new.is_empty() {
            return;
        }
        let (cursor, selection) = (self.cursor, self.selection);
        self.edit(start..start + old, new);
        let shift = |p: usize| {
            if p < start {
                p
            } else {
                self.cursor + p.saturating_sub(start + old)
            }
        };
        self.selection = selection.map(shift);
        self.cursor = shift(cursor);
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
    /// Copies the lines of the selection below them and goes there.
    pub fn duplicate_lines(&mut self) {
        let (a, b) = self.selected_lines();
        let end = self.line_end(b);
        let text = self.rope.slice(self.line_range(a).start..end).to_string();
        let copy = format!("{}{text}", self.newline());
        let (cursor, anchor) = (self.cursor, self.selection);
        let shift = copy.chars().count();
        self.replace(end..end, &copy);
        self.cursor = (cursor + shift).min(self.len());
        self.selection = anchor.map(|at| (at + shift).min(self.len()));
    }
    pub fn delete_lines(&mut self) {
        let (a, b) = self.selected_lines();
        let mut range = self.line_range(a).start..self.line_range(b).end;
        if b + 1 == self.rope.len_lines() && a > 0 {
            // The last line takes the break that comes before it.
            range.start = self.line_end(a - 1);
        }
        self.replace(range, "");
    }
    pub fn empty_pair(&self) -> bool {
        self.format() != Format::Plain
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
        let code = || super::syntax::code_lines(&self.rope, self.format());
        if list_item
            && let Some(item) = super::syntax::next_item(&prefix, self.format())
            && !code().iter().any(|lines| lines.contains(&line))
        {
            if item.is_empty() {
                // Enter on an item without text ends the list.
                let start = self.rope.line_to_char(line);
                self.replace(start..range.end, "");
                return;
            }
            indent = item;
        }
        if self.is_latex() {
            let mut state = Indentation::default();
            for previous in self.rope.lines().take(line) {
                state.advance(&previous.to_string());
            }
            let before = state.depth(prefix.trim_start());
            state.advance(&prefix);
            let after = state.depth("");
            if state.nesting.last().is_some_and(is_list) {
                // Keeps the indentation of the line as it is, with tabs and the spaces of
                // the list.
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
        if !self.is_latex() {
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
            self.edit_prefix(start, old, &" ".repeat(new));
        }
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
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "");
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
    use crate::line_endings::normalize_source_lf;

    #[test]
    fn canonical_mutations_replay_across_edits_and_snapshots() {
        use MutationOrigin::*;
        let raw = "\u{feff}ç ã é 🙂\r\nfim";
        let mut b = DocumentBuffer::new(None, BufferKind::Document, raw);
        let changes = b.trace_mutations();
        let mut source = normalize_source_lf(raw).0.chars().collect::<Vec<_>>();
        let mut revision = 0;
        let mut check = |b: &DocumentBuffer, expected| {
            let (origin, next, range, text) = changes.try_recv().unwrap();
            revision += 1;
            assert_eq!((origin, next), (expected, revision));
            assert!(!text.contains('\r'));
            source.splice(range, text.chars());
            assert_eq!(
                source.iter().collect::<String>(),
                normalize_source_lf(&b.rope.to_string()).0
            );
        };
        b.replace(b.len() - 3..b.len(), "é\n🙂");
        check(&b, LocalUser);
        b.undo();
        check(&b, Undo);
        b.redo();
        check(&b, Redo);
        b.restore_snapshot("ç\nã\né");
        check(&b, Restore);
        b.restore_history(raw);
        check(&b, Restore);
        b.recover("🙂\r\né", 99, None);
        check(&b, Recovery);
        assert_eq!(b.cursor, b.len());
        assert!(b.dirty && b.review_snapshot);
        assert!(!b.reload_external("ignored"));
        assert!(changes.try_recv().is_err());
    }

    #[test]
    fn crlf_round_trip_after_deleting_all_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ação.tex");
        let raw = "ç ã é 🙂\r\nfim\r\n";
        fs::write(&path, raw).unwrap();
        let mut b = DocumentBuffer::open(path.clone(), BufferKind::Document).unwrap();
        let changes = b.trace_mutations();
        b.replace(0..b.len(), "");
        b.insert("ç ã é 🙂\nfim\r\n", 4);
        b.save_to(path.clone()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), raw.as_bytes());
        assert_eq!(changes.try_recv().unwrap().2, 0..12);
        assert_eq!(changes.try_recv().unwrap().3, "ç ã é 🙂\nfim\n");
        b.replace(8..9, "");
        assert_eq!(b.rope, "ç ã é 🙂fim\r\n");
        assert_eq!(changes.try_recv().unwrap().2, 7..8);
        b.undo();
        assert_eq!(b.rope, raw);
        assert!(!b.dirty);
    }

    #[test]
    fn prefixes_move_and_reindent_emit_ordered_edits() {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "ç\r\nã\r\né🙂");
        let changes = b.trace_mutations();
        b.move_to(4, true);
        b.indent(2, false);
        b.indent(2, true);
        b.comment();
        b.comment();
        b.move_lines(true);
        assert_eq!(b.rope, "é🙂\r\nç\r\nã");
        b.move_to(0, false);
        b.insert("  ", 2);
        b.smart_reindent(0..b.len(), 2);
        let events = changes.try_iter().collect::<Vec<_>>();
        assert_eq!(events.len(), 11);
        assert_eq!(events[0].2, 2..2);
        assert_eq!(events[1].2, 0..0);
        assert_eq!(events[8].3, "é🙂\nç\nã");
        for (i, (origin, revision, _, _)) in events.iter().enumerate() {
            assert_eq!(
                (*origin, *revision),
                (MutationOrigin::LocalUser, i as u64 + 1)
            );
        }
    }

    #[test]
    fn indentation_preserves_crlf_and_aligns_list_items() {
        let original = "\\begin{document}\r\n\\begin{itemize}\r\n\\item First\r\n{continuation\r\n}\r\n\\item Second\r\n\\end{itemize}\r\n\\end{document}\r\n";
        let expected = "\\begin{document}\r\n\\begin{itemize}\r\n  \\item First\r\n    {continuation\r\n    }\r\n  \\item Second\r\n\\end{itemize}\r\n\\end{document}\r\n";
        let mut buffer = DocumentBuffer::new(None, BufferKind::Document, original);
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
        let mut buffer = DocumentBuffer::new(None, BufferKind::Document, "\\begin{align}");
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
    let mut b = DocumentBuffer::new(None, BufferKind::Document, "saved");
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
    let mut b = DocumentBuffer::new(None, BufferKind::Document, "α\r\n  b\r\nc");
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

#[test]
fn typed_brackets_wrap_the_selection() {
    let config = crate::config::Config::default();
    for (text, typed, expected) in [
        ("ação 😀 fim", "(", "ação (😀) fim"),
        ("ação 😀 fim", "$", "ação $😀$ fim"),
        ("ação 😀 fim", "}", "ação {😀} fim"),
        ("$xaç 😀 y$", "(", "$xaç \\left(😀\\right) y$"),
        ("$xaç 😀 y$", "}", "$xaç {😀} y$"),
        ("ação 😀 fim", "x", "ação x fim"),
    ] {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, text);
        b.move_to(5, false);
        b.move_to(6, true);
        b.type_text(typed, &config);
        assert_eq!(b.rope().to_string(), expected);
        if typed != "x" {
            assert_eq!(b.rope().slice(b.selected()).to_string(), "😀");
            b.undo();
            assert_eq!(b.rope().to_string(), text);
        }
    }
}

#[test]
fn brackets_of_a_formula_grow_with_it() {
    use crate::config::{Config, MathDelimiters};
    let config = Config::default();
    let typed = |name: &str, before: &str, text: &str, config: &Config| {
        let mut b = DocumentBuffer::new(Some(name.into()), BufferKind::Document, before);
        b.move_to(b.len(), false);
        for c in text.chars() {
            b.type_text(c.encode_utf8(&mut [0; 4]), config);
        }
        b.rope().to_string()
    };
    // Only what is tall grows, and only inside mathematics.
    let tall = r"ç (a+\frac{1}{2})";
    assert_eq!(
        typed("a.tex", "$", tall, &config),
        r"$ç \left(a+\frac{1}{2}\right)"
    );
    assert_eq!(
        typed("a.md", "é $", tall, &config),
        r"é $ç \left(a+\frac{1}{2}\right)"
    );
    for (name, before, text) in [
        ("a.tex", "$", "f(x) [a_1]"),
        ("a.tex", "", r"(\frac{1}{2})"),
        ("a.typ", "$", r"(\frac{1}{2})"),
        ("a.tex", "$", r"\sqrt[\frac{1}{2}]"),
        ("a.tex", r"$\left", r"(\sum x"),
    ] {
        let found = typed(name, before, text, &config);
        assert!(found.starts_with(&format!("{before}{text}")), "{found}");
    }
    let always = Config {
        math_delimiters: MathDelimiters::Always,
        ..Config::default()
    };
    assert_eq!(typed("a.tex", "$", "(x", &always), r"$\left(x\right)");
    assert_eq!(typed("a.tex", "", "(x", &always), "(x)");

    let around = |name: &str, text: &str, typed: &str| {
        let mut b = DocumentBuffer::new(Some(name.into()), BufferKind::Document, text);
        let at = text.chars().position(|c| c == '🙂').unwrap();
        b.move_to(at, false);
        b.move_to(at + 1, true);
        b.type_text(typed, &config);
        let one = b.rope().to_string();
        b.undo();
        assert_eq!(b.rope().to_string(), text);
        one
    };
    assert_eq!(around("a.tex", "$é 🙂$", "("), r"$é \left(🙂\right)$");
    assert_eq!(around("a.tex", "$é 🙂$", "{"), r"$é \left\{🙂\right\}$");
    assert_eq!(around("a.tex", "$x^🙂$", "{"), "$x^{🙂}$");
    assert_eq!(around("a.md", "$é 🙂$", "["), r"$é \left[🙂\right]$");
    assert_eq!(around("a.tex", "$é 🙂$", ")"), "$é (🙂)$");
    assert_eq!(around("a.tex", "é 🙂", "("), "é (🙂)");
    assert_eq!(around("a.typ", "$é 🙂$", "("), "$é (🙂)$");
}

#[test]
fn lists_comments_and_pairs_follow_the_format() {
    let config = crate::config::Config::default();
    let open = |name: &str, text: &str| {
        let mut b = DocumentBuffer::new(Some(name.into()), BufferKind::Document, text);
        b.cursor = b.len();
        b
    };
    let mut b = open("a.md", "- ação 🙂");
    b.enter_line(4, true);
    b.type_text("é", &config);
    b.enter_line(4, true);
    b.enter_line(4, true);
    assert_eq!(b.rope.to_string(), "- ação 🙂\n- é\n");
    let mut b = open("a.md", "linha ç\n\n  outra 🙂");
    b.selection = Some(0);
    b.comment();
    assert_eq!(
        b.rope.to_string(),
        "<!-- linha ç -->\n\n  <!-- outra 🙂 -->"
    );
    b.comment();
    assert_eq!(b.rope.to_string(), "linha ç\n\n  outra 🙂");
    let mut b = open("a.typ", "é");
    b.comment();
    assert_eq!(b.rope.to_string(), "// é");
    let mut b = open("a.md", "100% de");
    b.selection = Some(0);
    b.type_text("*", &config);
    assert_eq!(b.rope.to_string(), "*100% de*");
    let mut b = open("a.txt", "ç");
    b.type_text("(", &config);
    b.comment();
    assert_eq!(b.rope.to_string(), "ç(");
}
