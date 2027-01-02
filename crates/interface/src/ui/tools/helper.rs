//! How to write something, for who knows what they want and not its command.
//!
//! The idea: one looks for the intention ("equation on top of another") in a short table
//! with the words of both languages, `data/writing.txt`. Each way shows its result and its
//! code in the format of the open document, with a button to insert it. Another format can
//! be chosen to read and copy. It is a tab of the cheatsheets. In: the search and the
//! format. Out: the code and the packages it needs.
use super::Insertion;
use crate::{
    config::Config,
    editor::{highlight, syntax::Syntax},
    format::Format,
    i18n::tr,
    network,
    symbols::fold,
    ui::widgets,
};
use std::sync::LazyLock;
mod preview;

/// Where the cursor stops.
const CURSOR: char = '□';
/// How many ways a search shows.
const SHOWN: usize = 12;

#[derive(Default)]
struct Way {
    title: &'static str,
    portuguese_title: &'static str,
    note: &'static str,
    renderer: &'static str,
    commands: Vec<&'static str>,
    words: Vec<String>,
    packages: Vec<&'static str>,
    imports: Vec<&'static str>,
    priority: Vec<&'static str>,
    partial: bool,
    is_math: bool,
    /// In LaTeX, Typst and Markdown; empty where there is no such thing.
    codes: [String; 3],
}

static WAYS: LazyLock<Vec<Way>> = LazyLock::new(|| {
    let mut ways: Vec<Way> = vec![];
    let mut language = 0;
    for line in include_str!("../../../data/writing.txt").lines() {
        if let Some(title) = line.strip_prefix("@@ ") {
            ways.push(Way {
                title,
                words: words(title),
                ..Default::default()
            });
            continue;
        }
        let way = ways.last_mut().unwrap();
        match line.split_once(' ') {
            Some(("@?", text)) => way.words.extend(words(text)),
            Some(("@command", commands)) => way.commands.extend(commands.split_whitespace()),
            Some(("@title-pt", title)) => {
                way.portuguese_title = title;
                way.words.extend(words(title));
            }
            Some(("@note", note)) => way.note = note,
            Some(("@renderer", renderer)) => way.renderer = renderer,
            Some(("@$", package)) => way.packages.push(package),
            Some(("@import", package)) => way.imports.push(package),
            Some(("@rank", query)) => way.priority.push(query),
            _ if line == "@partial" => way.partial = true,
            _ if line == "@math" => way.is_math = true,
            _ if line == "@latex" => language = 0,
            _ if line == "@typst" => language = 1,
            _ if line == "@markdown" => language = 2,
            _ => {
                let code = &mut way.codes[language];
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(line);
            }
        }
    }
    debug_assert!(
        ways.iter()
            .all(|way| way.partial || (!way.codes[0].is_empty() && !way.codes[1].is_empty()))
    );
    ways
});

fn words(text: &str) -> Vec<String> {
    let text = fold(text);
    let words = text.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn index(format: Format) -> usize {
    match format {
        Format::Typst => 1,
        Format::Markdown => 2,
        Format::Latex | Format::Plain => 0,
    }
}

/// Finds commands, titles and aliases in the open format. With nothing written, all.
fn search(query: &str, format: Format) -> Vec<&'static Way> {
    const EMPTY: [&str; 27] = [
        "a", "an", "and", "the", "of", "on", "in", "to", "with", "how", "do", "i", "is", "my", "o",
        "as", "os", "um", "uma", "e", "de", "da", "do", "em", "no", "na", "com",
    ];
    let mut terms = words(query);
    terms.retain(|term| !EMPTY.contains(&term.as_str()));
    let count = |way: &Way| {
        let has = |term: &&String| {
            let mut words = way.words.iter();
            // "matrices" is not in the table, and "matrix" begins alike.
            words.any(|word| {
                let same = word.chars().zip(term.chars()).take_while(|(a, b)| a == b);
                word.starts_with(term.as_str()) || same.count() >= 5
            })
        };
        terms.iter().filter(has).count()
    };
    let query_words = words(query);
    let command = query
        .trim()
        .trim_start_matches(['\\', '#'])
        .trim_end_matches("()");
    let exact_command = |way: &Way| way.commands.contains(&command);
    let exact_title =
        |way: &Way| words(way.title) == query_words || words(way.portuguese_title) == query_words;
    let title_matches = |way: &Way| {
        let titles = [words(way.title), words(way.portuguese_title)].concat();
        terms
            .iter()
            .filter(|term| titles.iter().any(|word| word.starts_with(term.as_str())))
            .count()
    };
    let exact_words = |way: &Way| terms.iter().filter(|term| way.words.contains(term)).count();
    let preferred = |way: &Way| {
        way.priority
            .iter()
            .any(|phrase| words(phrase) == query_words)
    };
    let ways = WAYS.iter();
    if terms.is_empty() {
        let mut found: Vec<_> = ways.collect();
        found.sort_by_key(|way| way.codes[index(format)].is_empty());
        return found;
    }
    let mut found: Vec<_> = ways
        .map(|way| (count(way), way))
        .filter(|(count, way)| {
            count * 2 >= terms.len() || preferred(way) || exact_command(way) || exact_title(way)
        })
        .collect();
    found.sort_by_key(|(count, way)| {
        std::cmp::Reverse((
            !way.codes[index(format)].is_empty(),
            exact_command(way),
            exact_title(way),
            preferred(way),
            title_matches(way),
            exact_words(way),
            *count,
        ))
    });
    found.truncate(SHOWN);
    found.into_iter().map(|(_, way)| way).collect()
}

fn insertion(way: &Way, format: Format) -> Insertion {
    let code = &way.codes[index(format)];
    let template = code.replace(CURSOR, "$0");
    let expanded = crate::snippets::parser::render_template(&template, 0);
    let is_latex = format == Format::Latex;
    Insertion {
        text: expanded.text,
        cursor: expanded
            .fields
            .iter()
            .find(|(n, _)| *n == 0)
            .map(|(_, range)| range.start),
        template: Some(template),
        format: Some(format),
        renderer: way.renderer,
        packages: way.packages.iter().copied().filter(|_| is_latex).collect(),
        imports: way
            .imports
            .iter()
            .copied()
            .filter(|_| format == Format::Typst)
            .collect(),
        is_math: way.is_math,
    }
}

pub struct Helper {
    query: String,
    format: Format,
    view: Option<Format>,
    selected: usize,
    link_blocked: bool,
    previews: preview::Previews,
}

const FIELD: &str = "writing_helper_field";

pub fn focus(ctx: &egui::Context) {
    ctx.memory_mut(|memory| memory.request_focus(FIELD.into()));
}

impl Helper {
    fn card(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        settings: (&Config, &crate::i18n::Strings),
        way: &'static Way,
        format: Format,
        selected: bool,
    ) -> (bool, bool) {
        let (config, strings) = settings;
        let mut insert = false;
        let p = crate::theme::palette(config);
        let response = ui.interact(rect, ui.id().with(way.title), egui::Sense::click());
        ui.painter().rect(
            rect,
            corner_radius(config),
            p.panel,
            (
                if selected { 2. } else { 1. },
                if selected { p.accent } else { p.border },
            ),
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(8.);
        let font = config.ui_font_size;
        let part = |top: f32, bottom: f32| {
            egui::Rect::from_min_max(
                egui::pos2(inner.left(), inner.top() + top * font),
                egui::pos2(inner.right(), inner.top() + bottom * font),
            )
        };
        let usable = !way.codes[index(format)].is_empty();
        ui.scope_builder(egui::UiBuilder::new().max_rect(part(0., 2.5)), |ui| {
            ui.add(egui::Label::new(egui::RichText::new(tr(way.title)).strong()).truncate())
                .on_hover_text(tr(way.note));
        });
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(part(2.5, 16.5))
                .layout(egui::Layout::top_down(egui::Align::Center)),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(part(2.5, 16.5)));
                if usable {
                    self.previews.show(ui, config, strings, way, format);
                } else {
                    ui.weak(tr("No equivalent in this format"));
                }
            },
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(part(16.5, 26.5))
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(part(16.5, 26.5)));
                if usable {
                    code(ui, config, way, format);
                }
            },
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_max(
                    egui::pos2(inner.left(), inner.top() + 26.5 * font),
                    inner.max,
                ))
                .layout(egui::Layout::bottom_up(egui::Align::LEFT)),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    if usable
                        && format == self.format
                        && widgets::primary(ui, config, "Insert").clicked()
                    {
                        insert = true;
                    }
                    if usable && widgets::tool_text(ui, config, "Copy").clicked() {
                        ui.ctx().copy_text(shown_code(way, format));
                    }
                    if usable && format == Format::Latex {
                        for package in &way.packages {
                            documentation_button(
                                ui,
                                config,
                                &format!("CTAN: {package}"),
                                ctan_url(package),
                                &mut self.link_blocked,
                            );
                        }
                    }
                    if usable && format == Format::Typst {
                        if way.imports.is_empty() {
                            documentation_button(
                                ui,
                                config,
                                tr("Typst docs"),
                                typst_docs_url(None),
                                &mut self.link_blocked,
                            );
                        } else {
                            for package in &way.imports {
                                let name = package
                                    .split(':')
                                    .next()
                                    .unwrap_or(package)
                                    .rsplit('/')
                                    .next()
                                    .unwrap_or(package);
                                documentation_button(
                                    ui,
                                    config,
                                    &format!("{} ({name})", tr("Typst docs")),
                                    typst_docs_url(Some(package)),
                                    &mut self.link_blocked,
                                );
                            }
                        }
                    }
                });
            },
        );
        (response.clicked(), insert)
    }

    pub fn new(format: Format) -> Self {
        let query = String::new();
        Self {
            query,
            format,
            view: None,
            selected: 0,
            link_blocked: false,
            previews: Default::default(),
        }
    }
}

const FORMATS: [Format; 3] = [Format::Latex, Format::Typst, Format::Markdown];

fn format_selector(ui: &mut egui::Ui, config: &Config, format: &mut Format) -> bool {
    let mut changed = false;
    let button = widgets::dropdown_button(ui, format.name(), 110.);
    widgets::dropdown(&button).show(|ui| {
        widgets::dropdown_spacing(ui);
        for choice in FORMATS {
            if widgets::tool_text(ui, config, choice.name()).clicked() {
                *format = choice;
                changed = true;
                ui.close();
            }
        }
    });
    changed
}

fn shown_code(way: &Way, format: Format) -> String {
    let insertion = insertion(way, format);
    let notes = insertion.dependency_notes(format);
    let text = insertion.text;
    let code = if way.is_math {
        format!("${text}$")
    } else {
        text
    };
    notes + &code
}

fn ctan_url(package: &str) -> String {
    format!("https://ctan.org/pkg/{package}")
}

fn typst_docs_url(package: Option<&str>) -> String {
    match package
        .and_then(|path| path.strip_prefix("@preview/"))
        .and_then(|path| path.split_once(':').map(|(name, _)| name))
    {
        Some(name) => format!("https://typst.app/universe/package/{name}/"),
        None => "https://typst.app/docs/".into(),
    }
}

fn documentation_button(
    ui: &mut egui::Ui,
    config: &Config,
    label: &str,
    url: String,
    blocked: &mut bool,
) {
    if widgets::tool_text(ui, config, label).clicked() {
        *blocked = network::allow(&url).is_err();
        if !*blocked {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
}

/// Shows only the example code. Dependency instructions remain in Copy and Insert.
fn code(ui: &mut egui::Ui, config: &Config, way: &Way, format: Format) {
    let syntax = match format {
        Format::Typst => Syntax::Typst,
        Format::Markdown => Syntax::Markdown,
        Format::Latex | Format::Plain => Syntax::Latex,
    };
    let example = insertion(way, format);
    let notes = example.dependency_notes(format);
    let shown = shown_code(way, format);
    let text = shown.strip_prefix(&notes).unwrap_or(&shown);
    let p = crate::theme::palette(config);
    let font = egui::FontId::monospace(config.ui_font_size * 0.92);
    let height = ui.fonts_mut(|fonts| fonts.row_height(&font)) * 6.;
    egui::Frame::new()
        .corner_radius(corner_radius(config))
        .fill(p.bg.to_opaque())
        .stroke((1., p.border))
        .inner_margin(6.)
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .max_height(height)
                .id_salt("code")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let job = highlight::layout(text, syntax, &font, p);
                    ui.add(egui::Label::new(job).extend().selectable(true));
                });
        });
}

/// Use the style's square surfaces where specified.
fn corner_radius(config: &Config) -> u8 {
    let style = crate::ui::styles::active(config);
    if style.is_terminal() || style.skin().look().radius == 0 {
        0
    } else {
        config.corner_radius.min(6)
    }
}

impl Helper {
    /// Draws the search and results inside the cheatsheet.
    pub fn contents(
        &mut self,
        ui: &mut egui::Ui,
        config: &Config,
        strings: &crate::i18n::Strings,
        format: Format,
        height: f32,
    ) -> Option<Insertion> {
        if self.format != format {
            self.format = format;
            self.view = None;
            self.selected = 0;
        }
        let mut format = self.view.unwrap_or(format);
        let ctx = ui.ctx().clone();
        let top = ui.cursor().top();
        let searching =
            ctx.memory(|memory| memory.has_focus(FIELD.into())) && !egui::Popup::is_any_open(&ctx);
        let (up, down, enter) = ctx.input_mut(|i| {
            let modifiers = egui::Modifiers::NONE;
            (
                searching && i.consume_key(modifiers, egui::Key::ArrowUp),
                searching && i.consume_key(modifiers, egui::Key::ArrowDown),
                searching && i.consume_key(modifiers, egui::Key::Enter),
            )
        });
        let mut chosen = None;
        let hint = "What do you want to write? For example: one equation on top of another";
        let mut field = None;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 120. - ui.spacing().item_spacing.x).max(40.);
            let input = widgets::field(ui, &mut self.query)
                .id(FIELD.into())
                .hint_text(tr(hint))
                .desired_width(width);
            field = Some(ui.add(input));
            if format_selector(ui, config, &mut format) {
                self.view = (format != self.format).then_some(format);
                self.selected = 0;
                self.link_blocked = false;
                focus(&ctx);
            }
        });
        let field = field.unwrap();
        if ctx.memory(|memory| memory.focused().is_none()) {
            field.request_focus();
        }
        let can_insert = format == self.format;
        if !can_insert {
            ui.weak(tr("Select the document format to insert."));
        }
        if self.link_blocked {
            ui.weak(tr(network::REFUSED));
        }
        let found = search(&self.query, format);
        if field.changed() {
            self.selected = 0;
        }
        if !found.is_empty() {
            self.selected = self.selected.min(found.len() - 1);
            if up {
                self.selected = (self.selected + found.len() - 1) % found.len();
            } else if down {
                self.selected = (self.selected + 1) % found.len();
            }
            if enter && can_insert && !found[self.selected].codes[index(format)].is_empty() {
                chosen = Some(found[self.selected]);
            }
        }
        if found.is_empty() {
            ui.weak(&strings.finder_empty);
        }
        let height = (height - (ui.cursor().top() - top)).max(0.);
        let columns = if ui.available_width() >= config.ui_font_size * 48. {
            2
        } else {
            1
        };
        let card_height = config.ui_font_size * 32.5;
        let spacing = ui.spacing().item_spacing;
        let mut area = egui::ScrollArea::vertical()
            .max_height(height)
            .id_salt("writing_grid");
        if field.changed() {
            area = area.vertical_scroll_offset(0.);
        } else if up || down {
            area = area.vertical_scroll_offset(
                (self.selected / columns) as f32 * (card_height + spacing.y),
            );
        }
        area.auto_shrink([false, false]).show_rows(
            ui,
            card_height,
            found.len().div_ceil(columns),
            |ui, rows| {
                let width =
                    (ui.available_width() - spacing.x * (columns - 1) as f32) / columns as f32;
                for row in rows {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), card_height),
                        egui::Sense::hover(),
                    );
                    for col in 0..columns {
                        let i = row * columns + col;
                        let Some(&way) = found.get(i) else { continue };
                        let left = rect.left() + col as f32 * (width + spacing.x);
                        let card = egui::Rect::from_min_size(
                            egui::pos2(left, rect.top()),
                            egui::vec2(width, card_height),
                        );
                        ui.push_id(way.title, |ui| {
                            let (clicked, insert) = self.card(
                                ui,
                                card,
                                (config, strings),
                                way,
                                format,
                                self.selected == i,
                            );
                            if clicked {
                                self.selected = i;
                            }
                            if insert && can_insert {
                                chosen = Some(way);
                            }
                        });
                    }
                }
            },
        );
        chosen.map(|way| insertion(way, format))
    }
}

#[test]
fn an_intention_finds_its_code() {
    use Format::{Latex, Markdown, Typst};
    for (query, format, expected) in [
        ("equation on top of another", Latex, "\\begin{align}"),
        ("many equations together", Typst, "$ a &= b"),
        ("várias equações juntas", Latex, "\\begin{align}"),
        (
            "uma equação em cima da outra",
            Markdown,
            "$$\n\\begin{aligned}",
        ),
        ("two images side by side", Latex, "\\begin{figure}"),
        ("lista numerada", Typst, "+ First"),
        ("piecewise", Latex, "\\[\n  f(x)"),
        ("fração", Latex, "\\frac"),
        ("matrices", Typst, "mat("),
        ("citar um livro", Markdown, "[@key]"),
    ] {
        let found = search(query, format);
        let first = insertion(found[0], format).text;
        assert!(first.starts_with(expected), "{query}: {first}");
        assert!(found.len() <= SHOWN);
    }
    assert!(search("xyz 🙂", Latex).is_empty());
    assert_eq!(search(" the ", Latex).len(), WAYS.len());
    let align = insertion(search("align", Latex)[0], Latex);
    assert_eq!(align.packages, ["amsmath"]);
    let before: String = align.text.chars().take(align.cursor.unwrap()).collect();
    assert!(before.ends_with("&= d"), "{before}");
}

/// Who writes the first article finds each part of it with the words of who never did.
#[test]
fn a_whole_article_is_discoverable() {
    for (query, title) in [
        ("começar um artigo", "Article to start from"),
        ("título e autor", "Title, author and date"),
        ("resumo", "Abstract"),
        ("new section", "Sections and subsections"),
        ("agradecimentos", "Section without a number"),
        ("sumário", "Table of contents"),
        ("novo parágrafo", "New paragraph"),
        ("negrito", "Bold and italic text"),
        ("porcentagem", "Signs such as % and $ in the text"),
        ("comentário", "Comment that is not printed"),
        ("português", "Language of the document"),
        ("margens", "Page size and margins"),
        ("espaçamento entre linhas", "Space between lines"),
        ("fórmula no meio da frase", "Formula inside the text"),
        ("x squared", "Exponent and index"),
        ("raiz quadrada", "Square root"),
        ("bibliografia", "List of references"),
    ] {
        for format in [Format::Latex, Format::Typst] {
            assert_eq!(search(query, format)[0].title, title, "{query}");
        }
    }
}

/// Partial entries explicitly lack a LaTeX or Typst equivalent.
#[test]
fn every_way_is_whole() {
    let words = include_str!("../../../../core/locales/pt-BR.toml");
    for way in WAYS.iter() {
        let [latex, typst, markdown] = &way.codes;
        if way.partial {
            assert!(latex.is_empty() ^ typst.is_empty(), "{}", way.title);
        } else {
            assert!(!latex.is_empty() && !typst.is_empty(), "{}", way.title);
        }
        for code in [latex, typst, markdown] {
            assert!(code.matches(CURSOR).count() <= 1, "{code}");
        }
        assert!(
            words.contains(&format!("\n\"{}\" = ", way.title)),
            "{}",
            way.title
        );
    }
}

#[test]
fn drawings_and_equations_are_discoverable() {
    for format in [Format::Latex, Format::Typst, Format::Markdown] {
        let found = search("figure in code", format);
        let usable = |way: &&&Way| !way.codes[index(format)].is_empty();
        let titles: Vec<_> = found.iter().map(|way| way.title).collect();
        for title in [
            "Drawing with TikZ",
            "Function plot with pgfplots",
            "Commutative diagram with tikz-cd",
            "Electrical circuit with circuitikz",
            "Drawing with CeTZ",
            "Diagram with Fletcher",
            "Figure with a caption",
        ] {
            assert!(titles.contains(&title), "{format:?}: {titles:?}");
        }
        assert!(
            found
                .iter()
                .skip_while(usable)
                .all(|way| way.codes[index(format)].is_empty())
        );
        let equations = search("one equation above another", format);
        if format != Format::Markdown {
            assert!(equations.iter().any(|way| way.title == "Numbered equation"));
        }
        assert!(
            equations
                .iter()
                .any(|way| way.title == "Equation on its own line")
        );
    }
    assert_eq!(
        search("circuitikz", Format::Latex)[0].title,
        "Electrical circuit with circuitikz"
    );
    assert_eq!(
        search("fletcher", Format::Typst)[0].title,
        "Diagram with Fletcher"
    );
    assert_eq!(
        search("desenho cetz", Format::Typst)[0].title,
        "Drawing with CeTZ"
    );
}

#[test]
fn commands_find_the_equivalent_in_the_open_format() {
    for query in [r"\frac", "frac"] {
        let way = search(query, Format::Typst)[0];
        assert_eq!(way.title, "Fraction");
        assert_eq!(insertion(way, Format::Typst).text, "frac(a, b)");
    }
    let way = search("pagebreak", Format::Latex)[0];
    assert_eq!(insertion(way, Format::Latex).text, r"\newpage");
}

#[test]
fn commands_rank_before_titles_and_titles_before_aliases() {
    let equations = search("equation", Format::Latex);
    assert_eq!(equations[0].title, "Numbered equation");
    for query in ["fraction", "fração"] {
        let found = search(query, Format::Latex);
        assert_eq!(found[0].title, "Fraction");
        assert!(
            found
                .iter()
                .any(|way| way.title == "Brackets that grow with the formula")
        );
    }
    assert_eq!(search("numerador", Format::Typst)[0].title, "Fraction");
    assert_eq!(search("denominator", Format::Latex)[0].title, "Fraction");
    assert_eq!(
        search("fluxograma", Format::Typst)[0].title,
        "Diagram with Fletcher"
    );
}

#[test]
fn every_result_has_a_translated_usage_note_and_title() {
    let locale = include_str!("../../../../core/locales/pt-BR.toml");
    for way in WAYS.iter() {
        assert!(!way.note.is_empty(), "{}", way.title);
        assert!(!way.portuguese_title.is_empty(), "{}", way.title);
        assert!(!way.commands.is_empty(), "{}", way.title);
        assert!(
            locale.contains(&format!("\n\"{}\" = ", way.note)),
            "{}",
            way.note
        );
        assert!(locale.contains(&format!(
            "\n\"{}\" = \"{}\"",
            way.title, way.portuguese_title
        )));
    }
}

#[test]
fn examples_expand_fields_and_mark_renderer_specific_markdown() {
    let fraction = search("fraction", Format::Typst)[0];
    let template = insertion(fraction, Format::Typst).template.unwrap();
    let expanded = crate::snippets::parser::render_template(&template, 0);
    assert_eq!(expanded.text, "frac(a, b)");
    assert!(expanded.fields.iter().any(|(n, _)| *n == 1));
    assert!(expanded.fields.iter().any(|(n, _)| *n == 2));
    for way in WAYS.iter().filter(|way| !way.renderer.is_empty()) {
        assert!(matches!(way.renderer, "math" | "pandoc"), "{}", way.title);
        assert!(!way.codes[2].is_empty(), "{}", way.title);
    }
    assert_eq!(search("fraction", Format::Markdown)[0].renderer, "math");
}

#[test]
fn copied_examples_include_dependency_instructions() {
    let align = search("align", Format::Latex)[0];
    assert!(
        shown_code(align, Format::Latex)
            .starts_with("% \\usepackage{amsmath} % add this to the preamble\n\\begin{align}")
    );
    let drawing = search("cetz", Format::Typst)[0];
    assert!(shown_code(drawing, Format::Typst).starts_with(
        "// #import \"@preview/cetz:0.4.2\" // add this to the document preamble\n#cetz.canvas"
    ));
    let fraction = search("fraction", Format::Markdown)[0];
    assert!(
        shown_code(fraction, Format::Markdown)
            .starts_with("<!-- Requires Markdown math support. -->\n$\\frac")
    );
    let footnote = search("footnote", Format::Markdown)[0];
    assert!(
        shown_code(footnote, Format::Markdown)
            .starts_with("<!-- Requires Pandoc Markdown extensions. -->\n")
    );
}
