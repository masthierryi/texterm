//! The check of the open document, spelling and grammar, and the menu of the right
//! button.
//!
//! The idea: nothing runs while typing. One pause after the last key, the text (a `Rope`,
//! copied for free) goes to another thread and comes back as ranges. Until then, the old
//! ranges move with each edit. With both modules sleeping there is no dictionary in
//! memory nor thread.
use super::*;
use crate::{
    grammar::{self, Mistake},
    integrations::background,
    spelling::{Speller, decode, prose},
};
use ropey::Rope;
use std::{
    ops::Range,
    sync::{Arc, mpsc::Receiver},
    time::{Duration, Instant},
};

/// One types for this long before the text is checked again.
const PAUSE: Duration = Duration::from_millis(400);

/// What a check found, in characters of the text.
#[derive(Default)]
pub(super) struct Found {
    pub words: Vec<Range<usize>>,
    pub mistakes: Vec<Mistake>,
}

/// What is under the last click of the right button.
pub(super) struct Clicked {
    range: Range<usize>,
    proposals: Vec<String>,
    /// The word that may enter the dictionary, or the reason of the grammar.
    word: Option<String>,
    why: &'static str,
}

#[derive(Default)]
pub(super) struct Spelling {
    /// The languages of `speller`.
    languages: Vec<String>,
    speller: Option<Arc<Speller>>,
    loading: Option<Receiver<Arc<Speller>>>,
    /// The text seen last and its wrong words, taken along with each edit.
    text: Option<Rope>,
    pub found: Found,
    /// What was on in the last check.
    checks: (bool, bool),
    checked: Option<Rope>,
    checking: Option<Receiver<(Rope, Found)>>,
    due: Option<Instant>,
    pub clicked: Option<Clicked>,
}

impl Spelling {
    /// Reads the dictionaries again, for example after downloading one.
    pub fn reload(&mut self) {
        *self = Self::default();
    }

    pub fn update(&mut self, ctx: &Context, config: &Config, buffer: &DocumentBuffer) {
        // Logs and data files are not running text.
        let is_prose = buffer.kind == BufferKind::Document
            && buffer
                .path
                .as_deref()
                .is_none_or(|p| crate::project::tex(p) || Format::of(p).is_prose());
        let has_words = config.has(Module::Spelling) && config.spell_check;
        let has_grammar = config.has(Module::Grammar) && config.grammar_check;
        if !(has_words || has_grammar) || !is_prose {
            if self.text.take().is_some() {
                self.found = Found::default();
                self.checked = None;
            }
            return;
        }
        if self.checks != (has_words, has_grammar) {
            self.checks = (has_words, has_grammar);
            self.checked = None;
        }
        if has_words
            && self.loading.is_none()
            && (self.speller.is_none() || self.languages != config.spell_languages)
        {
            self.languages = config.spell_languages.clone();
            let languages = self.languages.clone();
            self.loading = Some(background(ctx, move || {
                Arc::new(Speller::load(&languages).unwrap_or_default())
            }));
        }
        if let Some(speller) = self.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.loading = None;
            self.speller = Some(speller);
            self.checked = None;
        }
        let speller = self.speller.clone().filter(|s| has_words && !s.is_empty());
        if speller.is_none() && !has_grammar {
            return;
        }
        let rope = buffer.rope();
        if self.text.as_ref().is_none_or(|old| !old.is_instance(rope)) {
            let old = self.text.replace(rope.clone());
            let grown = old.map(|old| rope.len_chars() as isize - old.len_chars() as isize);
            let is_edit = grown.is_some_and(|grown| grown.abs() < 200);
            match grown {
                Some(grown) if is_edit => self.shift(buffer.cursor, grown),
                _ => self.found = Found::default(),
            }
            self.due = Some(Instant::now() + if is_edit { PAUSE } else { Duration::ZERO });
        }
        if let Some((text, found)) = self.checking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.checking = None;
            if text.is_instance(rope) {
                self.found = found;
                self.checked = Some(text);
            }
        }
        let is_checked = self
            .checked
            .as_ref()
            .is_some_and(|text| text.is_instance(rope));
        if is_checked || self.checking.is_some() {
            return;
        }
        if let Some(wait) = self
            .due
            .and_then(|due| due.checked_duration_since(Instant::now()))
        {
            ctx.request_repaint_after(wait);
            return;
        }
        let text = rope.clone();
        let format = buffer.format();
        let languages = config.spell_languages.clone();
        self.checking = Some(background(ctx, move || {
            let source = text.to_string();
            let words = speller.map_or_else(Vec::new, |speller| speller.check(&source, format));
            let mut mistakes = Vec::new();
            if has_grammar {
                let (chars, prose) = prose(&source, format);
                mistakes = grammar::check(&chars, &prose, &languages);
            }
            (text, Found { words, mistakes })
        }));
    }

    /// Follows an edit that ended at the cursor until the next check.
    fn shift(&mut self, cursor: usize, grown: isize) {
        let start = cursor.saturating_sub(grown.max(0) as usize);
        let follow = |range: &mut Range<usize>| {
            if range.end < start {
                return true;
            }
            if range.start < start {
                return false;
            }
            range.start = range.start.saturating_add_signed(grown);
            range.end = range.end.saturating_add_signed(grown);
            range.start >= cursor
        };
        self.found.words.retain_mut(follow);
        self.found.mistakes.retain_mut(|m| follow(&mut m.chars));
    }

    /// Keeps what is under the click. Spelling comes first: without the right word, the
    /// sentence cannot be read.
    fn click(&mut self, buffer: &DocumentBuffer, position: usize) {
        let is_here = |r: &Range<usize>| r.start <= position && position <= r.end;
        let fit = |r: &Range<usize>| r.start.min(buffer.len())..r.end.min(buffer.len());
        let word = self.speller.as_ref().and_then(|speller| {
            let range = fit(self.found.words.iter().find(|r| is_here(r))?);
            let chars: Vec<char> = buffer.rope().slice(range.clone()).chars().collect();
            let word = decode(&chars);
            Some(Clicked {
                range,
                proposals: speller.suggest(&word),
                word: Some(word),
                why: "",
            })
        });
        self.clicked = word.or_else(|| {
            let mistake = self.found.mistakes.iter().find(|m| is_here(&m.chars))?;
            Some(Clicked {
                range: fit(&mistake.chars),
                proposals: vec![mistake.proposal.clone()],
                word: None,
                why: mistake.why,
            })
        });
    }

    fn learn(&mut self, word: &str) -> std::io::Result<()> {
        self.checked = None;
        self.due = None;
        let speller = self.speller.as_ref();
        speller.map_or(Ok(()), |speller| speller.learn(word))
    }
}

pub(super) enum EditorMenu {
    Replace(Range<usize>, String),
    Learn(String),
    ShowInPdf(usize),
    Extract,
    Cut,
    Paste,
    All,
}

const EXTRACT: &str = "Move selection to a new file...";

/// The menu of the right button. Gives back what was chosen.
pub(super) fn editor_menu(
    response: &egui::Response,
    spelling: &mut Spelling,
    buffer: &DocumentBuffer,
    strings: &Strings,
    has_pdf: bool,
    position: impl Fn(Pos2) -> usize,
) -> Option<EditorMenu> {
    use ui::widgets::{divider, item, popup_width, row, row_width};
    if response.secondary_clicked()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        spelling.click(buffer, position(pointer));
    }
    let mut chosen = None;
    response.context_menu(|ui| {
        let fixed = [
            "Cut",
            &strings.tree_copy,
            &strings.tree_paste,
            "Show in the PDF",
            "Add to dictionary",
            EXTRACT,
        ];
        let words = spelling
            .clicked
            .iter()
            .flat_map(|clicked| clicked.proposals.iter().map(String::as_str));
        popup_width(ui, &words.chain(fixed).collect::<Vec<_>>());
        let keys = row_width(ui, tr("Select all"), "Ctrl+A");
        ui.set_min_width(keys.max(ui.min_size().x));
        if let Some(clicked) = &spelling.clicked {
            if !clicked.why.is_empty() {
                ui.weak(tr(clicked.why));
            }
            for proposal in &clicked.proposals {
                if item(ui, proposal).clicked() {
                    let range = clicked.range.clone();
                    chosen = Some(EditorMenu::Replace(range, proposal.clone()));
                }
            }
            if clicked.proposals.is_empty() {
                ui.weak(tr("No suggestions"));
            }
            if let Some(word) = &clicked.word
                && item(ui, "Add to dictionary").clicked()
            {
                chosen = Some(EditorMenu::Learn(word.clone()));
            }
            divider(ui);
        }
        let selected = buffer.selected();
        if !selected.is_empty() {
            if row(ui, "Cut", "Ctrl+X", None).clicked() {
                chosen = Some(EditorMenu::Cut);
            }
            if row(ui, &strings.tree_copy, "Ctrl+C", None).clicked() {
                ui.ctx()
                    .copy_text(buffer.rope().slice(selected).to_string());
                ui.close();
            }
        }
        if row(ui, &strings.tree_paste, "Ctrl+V", None).clicked() {
            chosen = Some(EditorMenu::Paste);
        }
        if row(ui, "Select all", "Ctrl+A", None).clicked() {
            chosen = Some(EditorMenu::All);
        }
        if !buffer.selected().is_empty()
            && Action::Extract.fits(buffer.format())
            && item(ui, EXTRACT).clicked()
        {
            chosen = Some(EditorMenu::Extract);
        }
        if has_pdf && item(ui, "Show in the PDF").clicked() {
            chosen = Some(EditorMenu::ShowInPdf(buffer.cursor));
        }
        if chosen.is_some() {
            ui.close();
        }
    });
    chosen
}

/// Dotted lines under the ranges that are on the screen.
pub(super) fn paint_wrong<'a>(
    painter: &egui::Painter,
    output: &egui::text_edit::TextEditOutput,
    words: impl Iterator<Item = &'a Range<usize>>,
    visible: impl Fn(usize) -> Option<usize>,
    color: egui::Color32,
) {
    let origin = output.galley_pos.to_vec2();
    let place = |index| {
        output
            .galley
            .pos_from_cursor(CCursor::new(index))
            .translate(origin)
    };
    for word in words {
        let (Some(start), Some(end)) = (visible(word.start), visible(word.end)) else {
            continue;
        };
        let (a, b) = (place(start), place(end));
        if a.top() != b.top() || !painter.clip_rect().intersects(a.union(b)) {
            continue;
        }
        let line = [
            pos2(a.left(), a.bottom() - 1.),
            pos2(b.left(), a.bottom() - 1.),
        ];
        painter.extend(egui::Shape::dotted_line(&line, color, 3., 0.9));
    }
}

impl Texterm {
    pub(super) fn editor_menu_action(&mut self, action: EditorMenu, ctx: &Context) {
        self.focus_editor = true;
        match action {
            EditorMenu::Replace(range, word) => {
                let buffer = &mut self.buffers[self.active];
                if range.end <= buffer.len() {
                    buffer.replace(range, &word);
                    self.reveal_cursor = true;
                }
            }
            EditorMenu::Learn(word) => {
                if let Err(error) = self.spelling.learn(&word) {
                    self.report(&self.strings.save_error.clone(), &error.to_string());
                }
            }
            EditorMenu::Extract => self.action(Action::Extract, ctx),
            EditorMenu::Cut => {
                let buffer = &mut self.buffers[self.active];
                let range = buffer.selected();
                ctx.copy_text(buffer.rope().slice(range.clone()).to_string());
                buffer.replace(range, "");
            }
            EditorMenu::All => {
                let buffer = &mut self.buffers[self.active];
                buffer.move_to(0, false);
                buffer.move_to(buffer.len(), true);
            }
            EditorMenu::Paste => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            EditorMenu::ShowInPdf(position) => {
                if let Some(path) = self.active().path.clone() {
                    self.sync_forward(path, position);
                }
            }
        }
    }
}

#[test]
fn wrong_words_move_with_the_text_until_the_next_check() {
    let mut spelling = Spelling {
        found: Found {
            words: vec![2..5, 10..14, 20..24],
            ..Default::default()
        },
        ..Default::default()
    };
    // Three characters typed at 8.
    spelling.shift(11, 3);
    assert_eq!(spelling.found.words, [2..5, 13..17, 23..27]);
    // Typing inside a word forgets it.
    spelling.shift(15, 1);
    assert_eq!(spelling.found.words, [2..5, 24..28]);
    // Two characters deleted before the last.
    spelling.shift(20, -2);
    assert_eq!(spelling.found.words, [2..5, 22..26]);
}
