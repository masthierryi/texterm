//! Ctrl+P: uma busca só para arquivos, comandos, ajustes, seções e rótulos.
//!
//! `open` junta tudo em uma lista de `Entry`; as seções e os rótulos chegam
//! depois, de uma thread que lê o projeto. Cada tecla refaz a ordem (`search`),
//! e `show` devolve o que a pessoa escolheu (`Goal`), que o programa executa.
//! O primeiro sinal digitado filtra: `>` comandos, `#` seções, `@` rótulos,
//! `:` uma linha.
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
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// O máximo de linhas desenhadas. Digitar mais uma letra é melhor que rolar além delas.
const SHOWN: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    File(PathBuf),
    /// Uma linha de um arquivo, ou do documento atual quando ele ainda não tem nome.
    Line(Option<PathBuf>, usize),
    Command(Action),
    ChooseFolder,
    /// Um ajuste, pelo nome dele na janela.
    Setting(String),
}

struct Entry {
    /// `>`, `#` ou `@`; os arquivos não têm um.
    filter: Option<char>,
    text: String,
    /// O que a busca compara: minúsculas, sem acento.
    plain: String,
    detail: String,
    goal: Goal,
}

impl Entry {
    fn new(filter: Option<char>, text: String, detail: String, goal: Goal) -> Self {
        Self {
            filter,
            plain: plain(&text),
            text,
            detail,
            goal,
        }
    }

    fn icon(&self) -> &'static str {
        match (&self.goal, self.filter) {
            (Goal::Command(action), _) => super::menu_bar::icon_of(*action).unwrap_or("right"),
            (Goal::Setting(_), _) => "sliders",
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

pub struct Finder {
    query: String,
    entries: Vec<Entry>,
    places: Option<Receiver<Vec<Entry>>>,
    /// Os índices das entradas que casam, a melhor primeiro.
    matches: Vec<usize>,
    selected: usize,
    /// O documento na tela, para `:120`.
    current: Option<PathBuf>,
}

impl Finder {
    /// Os títulos e rótulos chegam depois, de uma linha que lê o projeto. Um documento
    /// aberto vale mais que o seu arquivo, e o texto não salvo também é achado.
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
            short.unwrap_or(path).to_string_lossy().replace('\\', "/")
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
            .filter(|path| crate::project::compiles(path))
            .filter(|path| !open.iter().any(|(p, _)| p.as_ref() == Some(path)))
            .cloned()
            .collect();
        let places = background(ctx, move || {
            let open = open
                .into_iter()
                .map(|(path, rope)| (path, rope.to_string()));
            let closed = closed.into_iter().filter_map(|path| {
                let text = std::fs::read_to_string(&path).ok()?;
                Some((Some(path), text))
            });
            let mut places = Vec::new();
            for (path, text) in open.chain(closed) {
                let format = path.as_deref().map_or_else(Format::untitled, Format::of);
                for (line, kind, title) in landmarks(format, &text) {
                    let filter = match kind {
                        Landmark::Section => '#',
                        Landmark::Label => '@',
                    };
                    let file = path.as_deref().map(&name).unwrap_or_default();
                    let detail = format!("{file}:{}", line + 1);
                    let goal = Goal::Line(path.clone(), line);
                    places.push(Entry::new(Some(filter), title, detail, goal));
                }
            }
            places
        });
        let mut finder = Self {
            query: String::new(),
            entries,
            places: Some(places),
            matches: vec![],
            selected: 0,
            current: buffers[active].path.clone(),
        };
        finder.search();
        finder
    }

    /// Abre já filtrado: `:` espera o número de uma linha, `>` um comando.
    pub fn filter(&mut self, sign: &str) {
        self.query = sign.into();
        self.search();
    }

    fn search(&mut self) {
        self.entries.retain(|entry| entry.filter != Some(':'));
        let query = self.query.trim_start();
        if let Some(number) = query.strip_prefix(':') {
            self.matches.clear();
            self.selected = 0;
            if let Ok(number) = number.trim().parse::<usize>() {
                let text = tr("Line {}").replace("{}", &number.to_string());
                let goal = Goal::Line(self.current.clone(), number.max(1) - 1);
                self.matches.push(self.entries.len());
                self.entries
                    .push(Entry::new(Some(':'), text, String::new(), goal));
            }
            return;
        }
        let filter = query.chars().next().filter(|c| ">#@".contains(*c));
        let words = plain(query.trim_start_matches(['>', '#', '@']));
        let words: Vec<_> = words.split_whitespace().collect();
        let mut found: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| filter.is_none() || entry.filter == filter)
            .filter_map(|(index, entry)| {
                let scores = words.iter().map(|word| score(&entry.plain, word));
                Some((scores.sum::<Option<i32>>()?, index))
            })
            .collect();
        found.sort_by_key(|&(score, index)| (-score, index));
        self.matches = found.into_iter().map(|(_, index)| index).collect();
        self.selected = 0;
    }

    /// `Some(None)` fecha sem ir a lugar nenhum.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        c: &Config,
        s: &Strings,
        has_folder: bool,
    ) -> Option<Option<Goal>> {
        if let Some(places) = self.places.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.places = None;
            self.entries.extend(places);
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
                    // Os dois-pontos ficam; digita-se depois deles.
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
                        for (row, &index) in self.matches.iter().take(SHOWN).enumerate() {
                            let entry = &self.entries[index];
                            let mark = entry.filter.filter(|_| !has_shell);
                            let mark = mark.map_or(String::new(), |c| format!("{c} "));
                            let label = format!("{mark}{}", entry.text);
                            let background = ui.painter().add(egui::Shape::Noop);
                            let icon = Some(entry.icon());
                            let response =
                                super::widgets::icon_row(ui, icon, &label, &entry.detail, None);
                            if row == self.selected {
                                let (fill, radius) = if style.code() {
                                    (palette.selection, 2)
                                } else if style.blocks() {
                                    (
                                        if palette.is_dark() {
                                            super::styles::blocks::GREEN
                                        } else {
                                            palette.selection
                                        },
                                        0,
                                    )
                                } else if has_shell {
                                    (super::styles::graphic::press_fill(palette), 6)
                                } else {
                                    (palette.accent.gamma_multiply(0.2), 0)
                                };
                                let shape = egui::Shape::rect_filled(response.rect, radius, fill);
                                ui.painter().set(background, shape);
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

/// `Introdução` vira `introducao`, e é achada com ou sem acento.
pub(super) fn plain(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Maior é melhor. Um pedaço inteiro vence letras espalhadas, e o começo de uma palavra
/// vence o meio.
pub(super) fn score(text: &str, word: &str) -> Option<i32> {
    let shorter_is_better = |base: i32| base - text.len().min(200) as i32;
    if let Some(at) = text.find(word) {
        let starts_word = !text[..at].ends_with(char::is_alphanumeric);
        return Some(shorter_is_better(if starts_word { 2000 } else { 1000 }));
    }
    let mut letters = word.chars().peekable();
    let mut first = None;
    for (position, c) in text.chars().enumerate() {
        if letters.next_if_eq(&c).is_some() {
            let span = position - *first.get_or_insert(position);
            if letters.peek().is_none() {
                return Some(shorter_is_better(500 - span.min(200) as i32));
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
    fn whole_words_then_pieces_then_scattered_letters() {
        let rank = |text, word| score(&plain(text), &plain(word));
        assert!(rank("Resultados", "resul") > rank("Os Resultados finais", "resul"));
        assert!(rank("x resul", "resul") > rank("irresul", "resul"));
        assert!(rank("irresul", "resul") > rank("rxexsxuxl", "resul"));
        assert_eq!(rank("abc", "acb"), None);
        assert!(rank("Introdução 🙂", "introducao").is_some());
        assert!(rank("Introducao", "INTRODUÇÃO").is_some());
    }

    #[test]
    fn finds_files_commands_and_places_in_both_styles() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let chapter = root.join("capítulo.tex");
        std::fs::write(&chapter, "\n\\section{Discussão}\\label{sec:disc}").unwrap();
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
            let config = Config {
                ui_style: style.into(),
                ..Default::default()
            };
            let ctx = egui::Context::default();
            let mut finder = Finder::open(&ctx, &config, &s, &keys, &project, &buffers, 0);
            let frame = |finder: &mut Finder, events| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut result = None;
                let mut output = ctx.run_ui(input, |ui| {
                    if ui.ctx().current_pass_index() == 0 {
                        result = finder.show(ui.ctx(), &config, &s, true);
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
                ("# tela", Goal::Line(Some(root.join("main.tex")), 0)),
                ("> draft run", Goal::Command(Action::DraftRun)),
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
        }
    }
}
