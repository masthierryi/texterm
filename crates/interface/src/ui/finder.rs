//! Ctrl+P: a single search for files, commands, settings, sections, labels and the text of
//! the files.
//!
//! `open` gathers everything in a list of `Entry`; the sections, the labels and the texts
//! arrive later, from a thread that reads the project. Each key makes the order again (`search`), and
//! `show` gives back what the person chose (`Goal`), which the program executes. The
//! first typed sign filters: `>` commands, `#` sections, `@` labels, `%` text, `:` a line.
//! The lines of the files come after everything that has a name. Case and
//! accents count in what the person wrote (`matching.rs`), never in commands and settings.
use super::matching::{self, Exact};
use crate::{
    config::Config,
    editor::{
        buffer::DocumentBuffer,
        keymap::{Action, COMMANDS},
    },
    format::{Format, landmarks},
    i18n::{Strings, tr},
    integrations::background,
    keybinds::Bindings,
    latex::Landmark,
    project::Project,
};
use egui::{Key, Modifiers};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
};

/// The most lines drawn. Typing one more letter is better than scrolling beyond them.
const SHOWN: usize = 60;
/// The most lines of text that a search brings.
const MOST_LINES: usize = 40;
/// Files longer than this are data, not text that somebody wrote.
const LARGEST: u64 = 4 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    File(PathBuf),
    /// A line of a file, or of the current document when it has no name yet.
    Line(Option<PathBuf>, usize),
    Command(Action),
    /// Compiles with this recipe.
    Recipe(String),
    ChooseFolder,
    /// A setting, by its name in the window.
    Setting(String),
}

struct Entry {
    /// `>`, `#`, `@` or `%`; the files do not have one.
    filter: Option<char>,
    text: String,
    /// What the search compares.
    folded: String,
    detail: String,
    goal: Goal,
}

impl Entry {
    fn new(filter: Option<char>, text: String, detail: String, goal: Goal) -> Self {
        Self {
            filter,
            folded: String::new(),
            text,
            detail,
            goal,
        }
    }

    /// The names of the program are found in any way they are typed.
    fn exact(&self, exact: Exact) -> Exact {
        match self.goal {
            Goal::Command(_) | Goal::Recipe(_) | Goal::Setting(_) | Goal::ChooseFolder => {
                Exact::NOTHING
            }
            Goal::File(_) | Goal::Line(..) => exact,
        }
    }

    fn icon(&self) -> &'static str {
        match (&self.goal, self.filter) {
            (Goal::Command(action), _) => super::menu_bar::icon_of(*action).unwrap_or("right"),
            (Goal::Setting(_), _) => "sliders",
            (Goal::Recipe(_), _) => "play",
            (Goal::ChooseFolder, _) => "folder",
            (_, Some('#')) => "list",
            (_, Some('@')) => "reference",
            (Goal::Line(..), _) => "right",
            (Goal::File(path), _) => match Format::of(path) {
                Format::Latex => "tex",
                Format::Typst => "typst",
                Format::Markdown => "markdown",
                Format::Plain => "file",
            },
        }
    }
}

/// A file whose lines are searched.
struct Text {
    path: Option<PathBuf>,
    name: String,
    text: String,
    /// The same lines, as the search compares them.
    folded: String,
}

pub struct Finder {
    query: String,
    entries: Vec<Entry>,
    texts: Vec<Text>,
    places: Option<Receiver<(Vec<Entry>, Vec<Text>)>>,
    /// The indices of the entries that match, the best first, and whether only the
    /// initials do.
    matches: Vec<(usize, bool)>,
    exact: Exact,
    selected: usize,
    /// The document on the screen, for `:120`.
    current: Option<PathBuf>,
}

impl Finder {
    /// The titles and labels arrive later, from a thread that reads the project. An open
    /// document counts more than its file, and unsaved text is also found.
    pub fn open(
        ctx: &egui::Context,
        config: &Config,
        s: &Strings,
        keys: &Bindings,
        project: &Project,
        buffers: &[DocumentBuffer],
        active: usize,
    ) -> Self {
        let root = project.project_root.clone();
        let name = move |path: &Path| {
            let short = root
                .as_deref()
                .and_then(|root| path.strip_prefix(root).ok());
            crate::privacy::shown(short.unwrap_or(path)).replace('\\', "/")
        };
        let files = project
            .entries
            .iter()
            .filter(|p| !project.dirs.contains(*p));
        let mut entries: Vec<_> = files
            .clone()
            .map(|path| Entry::new(None, name(path), String::new(), Goal::File(path.clone())))
            .collect();
        let awake = COMMANDS
            .iter()
            .filter(|action| action.is_awake(crate::modules::awake()));
        entries.extend(awake.map(|&action| {
            let label = crate::i18n::tr(action.label(s)).to_owned();
            let chord = keys.chord(action).to_owned();
            Entry::new(Some('>'), label, chord, Goal::Command(action))
        }));
        let format = buffers[active].path.as_deref();
        if format.map_or_else(Format::untitled, Format::of) == Format::Latex {
            let automatic = (crate::recipes::AUTO_RECIPE, tr("Automatic"));
            let named = config.recipes.iter().map(|r| (&*r.name, &*r.name));
            entries.extend([automatic].into_iter().chain(named).map(|(name, label)| {
                let text = format!("{}: {label}", tr("Compile with"));
                let goal = Goal::Recipe(name.to_owned());
                Entry::new(Some('>'), text, tr("Recipe").into(), goal)
            }));
        }
        let settings = super::settings_modal::labels(config, s).into_iter();
        entries.extend(settings.map(|name| {
            let goal = Goal::Setting(name.clone());
            Entry::new(None, name, tr("Setting").into(), goal)
        }));
        let open: Vec<_> = buffers
            .iter()
            .enumerate()
            .filter(|(index, b)| b.path.is_some() || *index == active)
            .map(|(_, b)| (b.path.clone(), b.rope().clone()))
            .collect();
        let closed: Vec<_> = files
            .filter(|path| {
                let is_note = path.extension().is_some_and(|e| e == "txt");
                is_note || Format::by_name(path) != Format::Plain
            })
            .filter(|path| !open.iter().any(|(p, _)| p.as_ref() == Some(path)))
            .cloned()
            .collect();
        let exact = Exact::of(config);
        let places = background(ctx, move || {
            let open = open
                .into_iter()
                .map(|(path, rope)| (path, rope.to_string()));
            let closed = closed.into_iter().filter_map(|path| {
                let size = std::fs::metadata(&path).ok()?.len();
                let text = (size <= LARGEST).then(|| std::fs::read_to_string(&path))?;
                let text = text.ok()?;
                Some((Some(path), text))
            });
            let (mut places, mut texts) = (Vec::new(), Vec::new());
            for (path, text) in open.chain(closed) {
                let format = path.as_deref().map_or_else(Format::untitled, Format::of);
                let file = path.as_deref().map(&name).unwrap_or_default();
                let has_places = path.as_deref().is_none_or(crate::project::compiles);
                let found = has_places.then(|| landmarks(format, &text));
                for (line, kind, title) in found.into_iter().flatten() {
                    let filter = match kind {
                        Landmark::Section => '#',
                        Landmark::Label => '@',
                    };
                    let detail = format!("{file}:{}", line + 1);
                    let goal = Goal::Line(path.clone(), line);
                    places.push(Entry::new(Some(filter), title, detail, goal));
                }
                texts.push(Text {
                    path,
                    name: file,
                    folded: exact.fold(&text),
                    text,
                });
            }
            (places, texts)
        });
        let mut finder = Self {
            query: String::new(),
            entries,
            texts: vec![],
            places: Some(places),
            matches: vec![],
            exact,
            selected: 0,
            current: buffers[active].path.clone(),
        };
        finder.search();
        finder
    }

    /// Opens already filtered: `:` waits for the number of a line, `>` for a command.
    pub fn filter(&mut self, sign: &str) {
        self.query = sign.into();
        self.search();
    }

    fn search(&mut self) {
        // What the last search made goes away with it.
        self.entries
            .retain(|entry| !matches!(entry.filter, Some(':' | '%')));
        let query = self.query.trim_start();
        if let Some(number) = query.strip_prefix(':') {
            self.matches.clear();
            self.selected = 0;
            if let Ok(number) = number.trim().parse::<usize>() {
                let text = tr("Line {}").replace("{}", &number.to_string());
                let goal = Goal::Line(self.current.clone(), number.max(1) - 1);
                self.matches.push((self.entries.len(), false));
                self.entries
                    .push(Entry::new(Some(':'), text, String::new(), goal));
            }
            return;
        }
        let filter = query.chars().next().filter(|c| ">#@%".contains(*c));
        let query = query.trim_start_matches(['>', '#', '@', '%']);
        let (own, others) = (Exact::NOTHING.fold(query), self.exact.fold(query));
        for entry in &mut self.entries {
            if entry.folded.is_empty() {
                entry.folded = entry.exact(self.exact).fold(&entry.text);
            }
        }
        let mut found: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| filter.is_none() || entry.filter == filter)
            .filter_map(|(index, entry)| {
                let is_own = entry.exact(self.exact) == Exact::NOTHING;
                let words = if is_own { &own } else { &others }.split_whitespace();
                let scores = words.map(|word| score(&entry.folded, word));
                let scores: Vec<i32> = scores.collect::<Option<_>>()?;
                let is_similar = scores.iter().any(|score| *score <= SIMILAR);
                Some((is_similar, scores.iter().sum::<i32>(), index))
            })
            .collect();
        found.sort_by_key(|&(is_similar, score, index)| (is_similar, -score, index));
        let found = found.into_iter();
        self.matches = found.map(|(similar, _, index)| (index, similar)).collect();
        self.selected = 0;
        // One or two letters are in every line.
        let is_long = query.trim().chars().count() > 2;
        if filter == Some('%') || filter.is_none() && is_long {
            let query = query.trim().to_owned();
            self.search_lines(&query);
        }
    }

    /// The lines of the files with the whole query, which a section or a label above does not
    /// show yet.
    fn search_lines(&mut self, query: &str) {
        let wanted = self.exact.fold(query);
        if wanted.is_empty() {
            return;
        }
        let mut found = Vec::new();
        for own in &mut self.texts {
            if own.folded.is_empty() {
                own.folded = self.exact.fold(&own.text);
            }
            let lines = own.folded.lines().zip(own.text.lines()).enumerate();
            for (line, (folded, text)) in lines {
                let Some(at) = folded.find(&wanted) else {
                    continue;
                };
                let goal = Goal::Line(own.path.clone(), line);
                let mut shown = self.matches.iter();
                if shown.any(|(index, _)| self.entries[*index].goal == goal) {
                    continue;
                }
                // A paragraph may be a single long line: the piece around the word shows.
                let before = folded[..at].chars().count().saturating_sub(24);
                let start = if before > 0 { "…" } else { "" };
                let piece: String = text.chars().skip(before).take(120).collect();
                let detail = format!("{}:{}", own.name, line + 1);
                let text = format!("{start}{}", piece.trim());
                found.push(Entry::new(Some('%'), text, detail, goal));
                if found.len() == MOST_LINES {
                    break;
                }
            }
            if found.len() == MOST_LINES {
                break;
            }
        }
        let first = self.entries.len();
        // Before what matches only by its initials.
        let place = self.matches.partition_point(|(_, is_similar)| !is_similar);
        let lines = (first..first + found.len()).map(|index| (index, false));
        self.matches.splice(place..place, lines);
        self.entries.append(&mut found);
    }

    /// `Some(None)` closes without going anywhere.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        c: &mut Config,
        s: &Strings,
        has_folder: bool,
    ) -> Option<Option<Goal>> {
        if let Some((places, texts)) = self.places.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.places = None;
            self.entries.extend(places);
            self.texts = texts;
            self.search();
        }
        let shown = self.matches.len().min(SHOWN);
        let (up, down, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        if shown > 0 {
            self.selected = (self.selected + shown + usize::from(down) - usize::from(up)) % shown;
        }
        let mut goal = None;
        let palette = crate::theme::palette(c);
        let style = super::styles::active(c);
        let has_shell = style.has_shell();
        let screen = ctx.content_rect();
        let offset = (screen.height() * 0.09).min(72.);
        let top = egui::vec2(0., if style.code() { 6. } else { offset });
        let area = egui::Modal::default_area("finder".into())
            .anchor(egui::Align2::CENTER_TOP, top)
            .fade_in(false);
        let mut frame = style.modal_frame(&ctx.global_style(), palette);
        let mut modal = egui::Modal::new("finder".into());
        let mut input = egui::Frame::NONE;
        if style.code() {
            frame.fill = palette.panel;
            modal = modal.backdrop_color(egui::Color32::TRANSPARENT);
            input = input
                .fill(palette.raised)
                .corner_radius(3)
                .stroke((1., palette.hot));
        }
        if style.blocks() {
            input = input
                .fill(palette.bg)
                .stroke((2., super::styles::blocks::IRON));
        }
        let modal = modal
            .area(area)
            .frame(frame.inner_margin(8))
            .show(ctx, |ui| {
                ui.set_width((c.ui_font_size * 46.).min(screen.width() - 60.));
                let field = egui::TextEdit::singleline(&mut self.query)
                    .id("finder_query".into())
                    .hint_text(&s.finder_hint)
                    .frame(input.inner_margin(egui::Margin {
                        left: if has_shell { 36 } else { 6 },
                        right: 6,
                        top: if style.code() { 4 } else { 9 },
                        bottom: if style.code() { 4 } else { 9 },
                    }))
                    .desired_width(f32::INFINITY);
                let field = ui.add(field);
                if has_shell {
                    let center = field.rect.left_center() + egui::vec2(18., 0.);
                    let size = super::icons::SIZE;
                    let place = egui::Rect::from_center_size(center, egui::Vec2::splat(size));
                    super::icons::paint(ui.painter(), place, "search", size, palette.soft);
                }
                field.request_focus();
                if self.query == ":" {
                    // The colon stays; one types after it.
                    let mut state =
                        egui::TextEdit::load_state(ui.ctx(), field.id).unwrap_or_default();
                    let end = egui::text::CCursor::new(1);
                    let end = egui::text::CCursorRange::one(end);
                    state.cursor.set_char_range(Some(end));
                    egui::TextEdit::store_state(ui.ctx(), field.id, state);
                }
                if field.changed() {
                    self.search();
                }
                super::widgets::divider(ui);
                egui::ScrollArea::vertical()
                    .max_height((screen.height() * 0.6).clamp(160., 420.))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        for (row, &(index, is_similar)) in
                            self.matches.iter().take(SHOWN).enumerate()
                        {
                            let entry = &self.entries[index];
                            let mark = entry.filter.filter(|_| !has_shell);
                            let mark = mark.map_or(String::new(), |c| format!("{c} "));
                            let label = format!("{mark}{}", entry.text);
                            let background = ui.painter().add(egui::Shape::Noop);
                            let icon = Some(entry.icon());
                            let mut detail = entry.detail.clone();
                            if is_similar {
                                let space = if detail.is_empty() { "" } else { "  " };
                                detail = format!("{}{space}{detail}", tr("initials"));
                            }
                            let response =
                                super::widgets::icon_row(ui, icon, &label, &detail, None);
                            if row == self.selected {
                                let (fill, radius) = if style.code() {
                                    (palette.selection, 2)
                                } else if has_shell {
                                    (super::styles::graphic::press_fill(palette), 6)
                                } else {
                                    (palette.accent.gamma_multiply(0.2), 0)
                                };
                                let shape = egui::Shape::rect_filled(response.rect, radius, fill);
                                ui.painter().set(background, shape);
                                if style.blocks() {
                                    // Its rows are full: the chosen one gets an edge.
                                    let edge = (2., egui::Color32::WHITE);
                                    let inside = egui::StrokeKind::Inside;
                                    ui.painter().rect_stroke(response.rect, 0., edge, inside);
                                }
                                if up || down {
                                    response.scroll_to_me(None);
                                }
                            }
                            if response.clicked() || enter && row == self.selected {
                                goal = Some(entry.goal.clone());
                            }
                        }
                        if self.matches.is_empty() && self.places.is_none() {
                            ui.weak(&s.finder_empty);
                        }
                    });
                super::widgets::divider(ui);
                ui.horizontal(|ui| {
                    ui.add_space(8.);
                    let help = egui::RichText::new(&s.finder_filters).small();
                    ui.label(help.color(palette.muted));
                    if matching::toggles(ui, c) {
                        self.exact = Exact::of(c);
                        self.entries.iter_mut().for_each(|e| e.folded.clear());
                        self.texts.iter_mut().for_each(|t| t.folded.clear());
                        self.search();
                    }
                    if !has_folder && super::widgets::tool_text(ui, c, &s.folder).clicked() {
                        goal = Some(Goal::ChooseFolder);
                    }
                });
            });
        if goal.is_some() {
            Some(goal)
        } else {
            modal.should_close().then_some(None)
        }
    }
}

/// `Introdução` becomes `introducao`, and is found with or without the accent.
pub(super) fn plain(text: &str) -> String {
    Exact::NOTHING.fold(text)
}

/// The best score of initials; a whole piece is always above it.
const SIMILAR: i32 = 500;

/// Greater is better. A whole piece beats initials (`mt` finds `main.tex`), and the
/// beginning of a word beats the middle. Letters lost inside other words are no match.
pub(super) fn score(text: &str, word: &str) -> Option<i32> {
    let shorter_is_better = |base: i32| base - text.len().min(200) as i32;
    if let Some(at) = text.find(word) {
        let starts_word = !text[..at].ends_with(char::is_alphanumeric);
        return Some(shorter_is_better(if starts_word { 2000 } else { 1000 }));
    }
    let mut letters = word.chars().peekable();
    let mut first = None;
    let (mut is_start, mut is_next) = (true, false);
    for (position, c) in text.chars().enumerate() {
        let can_match = is_start || is_next;
        is_start = !c.is_alphanumeric();
        is_next = can_match && letters.next_if_eq(&c).is_some();
        if is_next {
            let span = position - *first.get_or_insert(position);
            if letters.peek().is_none() {
                return Some(shorter_is_better(SIMILAR - span.min(200) as i32));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::BufferKind;

    #[test]
    fn whole_words_then_pieces_then_initials() {
        let rank = |text, word| score(&plain(text), &plain(word));
        assert!(rank("Resultados", "resul") > rank("Os Resultados finais", "resul"));
        assert!(rank("x resul", "resul") > rank("irresul", "resul"));
        assert!(rank("irresul", "resul") > rank("rx/ex-sul", "resul"));
        assert_eq!(rank("rxexsxuxl", "resul"), None);
        assert!(rank("chapters/main.tex", "cmt").is_some());
        for path in [
            "dissertation/figures/arrival-ratio.tex",
            "dados/minha história.md",
        ] {
            assert_eq!(rank(path, "diário"), None, "{path}");
        }
        assert_eq!(rank("abc", "acb"), None);
        assert!(rank("Introdução 🙂", "introducao").is_some());
        assert!(rank("Introducao", "INTRODUÇÃO").is_some());
    }

    #[test]
    fn finds_files_commands_and_places_in_both_styles() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let chapter = root.join("capítulo.tex");
        std::fs::write(
            &chapter,
            "\n\\section{Discussão}\\label{sec:disc}\nOs pêssegos 🙂 maduros",
        )
        .unwrap();
        std::fs::write(root.join("main.tex"), "\\section{Old}").unwrap();
        let project = Project::open(root.clone()).unwrap();
        let text = "\\section{Só na tela}";
        let buffers = [DocumentBuffer::new(
            Some(root.join("main.tex")),
            BufferKind::Document,
            text,
        )];
        let keys = Bindings::parse(crate::keybinds::template()).unwrap();
        let s = Strings::default();
        for style in &crate::ui::styles::names() {
            let style = style.as_str();
            let mut config = Config {
                search_match_case: false,
                search_match_accents: false,
                ui_style: style.into(),
                ..Default::default()
            };
            let ctx = egui::Context::default();
            let mut finder = Finder::open(&ctx, &config, &s, &keys, &project, &buffers, 0);
            let mut frame = |finder: &mut Finder, events| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut result = None;
                let mut output = ctx.run_ui(input, |ui| {
                    if ui.ctx().current_pass_index() == 0 {
                        result = finder.show(ui.ctx(), &mut config, &s, true);
                    }
                });
                output.textures_delta.clear();
                result
            };
            while finder.places.is_some() {
                frame(&mut finder, vec![]);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            for (query, goal) in [
                ("capitulo", Goal::File(chapter.clone())),
                ("#discussao", Goal::Line(Some(chapter.clone()), 1)),
                ("@disc", Goal::Line(Some(chapter.clone()), 1)),
                ("PESSEGOS", Goal::Line(Some(chapter.clone()), 2)),
                ("%discuss", Goal::Line(Some(chapter.clone()), 1)),
                ("# tela", Goal::Line(Some(root.join("main.tex")), 0)),
                ("> draft run", Goal::Command(Action::DraftRun)),
                (
                    "compile with automatic",
                    Goal::Recipe(crate::recipes::AUTO_RECIPE.into()),
                ),
            ] {
                finder.query = query.into();
                finder.search();
                let enter = egui::Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                };
                assert_eq!(frame(&mut finder, vec![enter]), Some(Some(goal)), "{query}");
            }
            finder.query = "#old".into();
            finder.search();
            assert!(finder.matches.is_empty(), "the open document wins");
            finder.query = "%old".into();
            finder.search();
            assert!(finder.matches.is_empty(), "also in the text");
            // Asked to, case and accents count, but never in the names of the program.
            finder.exact = Exact::of(&Config::default());
            finder.entries.iter_mut().for_each(|e| e.folded.clear());
            finder.texts.iter_mut().for_each(|t| t.folded.clear());
            for (query, count) in [("capitulo", 0), ("capítulo", 1), ("#discussão", 0)] {
                finder.query = query.into();
                finder.search();
                assert_eq!(finder.matches.len(), count, "{query}");
            }
            finder.query = "> draft run".into();
            finder.search();
            assert!(!finder.matches.is_empty());
        }
    }
}
