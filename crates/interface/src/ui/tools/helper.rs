//! How to write something, for who knows what they want and not its command.
//!
//! The idea: one looks for the intention ("equation on top of another") in a short table
//! with the words of both languages, `data/writing.txt`. Each way shows the code of the
//! open document with a button to insert it, and beside it the same in the other language,
//! LaTeX or Typst, which teaches one to who knows the other. In: the search and the format.
//! Out: the code and the packages it needs.
use super::{Answer, Desk, Insertion, Panel};
use crate::{
    config::Config,
    editor::{highlight, syntax::Syntax},
    format::Format,
    i18n::tr,
    symbols::fold,
    ui::{dialogs::sized_modal, widgets},
};
use std::sync::LazyLock;

/// Where the cursor stops.
const CURSOR: char = '□';
/// How many ways a search shows.
const SHOWN: usize = 6;

#[derive(Default)]
struct Way {
    title: &'static str,
    words: Vec<String>,
    packages: Vec<&'static str>,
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
            Some(("@$", package)) => way.packages.push(package),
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

/// The ways that have at least half of the words, the ones with more of them first. With
/// nothing written, all.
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
    let ways = WAYS
        .iter()
        .filter(|way| !way.codes[index(format)].is_empty());
    if terms.is_empty() {
        return ways.collect();
    }
    let mut found: Vec<_> = ways
        .map(|way| (count(way), way))
        .filter(|(count, _)| count * 2 >= terms.len())
        .collect();
    found.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    found.truncate(SHOWN);
    found.into_iter().map(|(_, way)| way).collect()
}

fn insertion(way: &Way, format: Format) -> Insertion {
    let code = &way.codes[index(format)];
    let is_latex = format == Format::Latex;
    Insertion {
        text: code.replace(CURSOR, ""),
        cursor: code.chars().position(|c| c == CURSOR),
        packages: way.packages.iter().copied().filter(|_| is_latex).collect(),
        is_math: way.is_math,
    }
}

pub struct Helper {
    query: String,
    format: Format,
}

impl Helper {
    pub fn new(format: Format) -> Self {
        let query = String::new();
        Self { query, format }
    }
}

/// The name of the language over the code, in a box of its own.
fn code(ui: &mut egui::Ui, config: &Config, way: &Way, format: Format) {
    let (name, syntax) = match format {
        Format::Typst => ("Typst", Syntax::Typst),
        Format::Markdown => ("Markdown", Syntax::Markdown),
        Format::Latex | Format::Plain => ("LaTeX", Syntax::Latex),
    };
    ui.weak(name);
    let mut text = way.codes[index(format)].replace(CURSOR, "");
    if way.is_math {
        text = format!("${text}$");
    }
    let p = crate::theme::palette(config);
    egui::Frame::new()
        .fill(p.bg.to_opaque())
        .stroke((1., p.border))
        .inner_margin(6.)
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(name)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let font = egui::FontId::monospace(config.ui_font_size * 0.92);
                    let job = highlight::layout(&text, syntax, &font, p);
                    ui.add(egui::Label::new(job).extend().selectable(true));
                });
        });
}

impl Panel for Helper {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let mut chosen = None;
        let config = desk.config.clone();
        let width = config.ui_font_size * 56.;
        let title = tr("Writing helper");
        let other = match self.format {
            Format::Typst | Format::Markdown => Format::Latex,
            _ => Format::Typst,
        };
        let modal = sized_modal(ctx, &config, "helper", title, width, |ui| {
            let hint = "What do you want to write? For example: one equation on top of another";
            let field = widgets::field(ui, &mut self.query)
                .hint_text(tr(hint))
                .desired_width(f32::INFINITY);
            let field = ui.add(field);
            if ctx.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }
            let found = search(&self.query, self.format);
            if enter && !self.query.trim().is_empty() {
                chosen = found.first().copied();
            }
            if found.is_empty() {
                ui.weak(&desk.strings.finder_empty);
            }
            let height = (ctx.content_rect().height() - 200.).clamp(120., 560.);
            let mut area = egui::ScrollArea::vertical().max_height(height);
            if field.changed() {
                area = area.vertical_scroll_offset(0.);
            }
            area.auto_shrink([false, true]).show(ui, |ui| {
                for (i, way) in found.into_iter().enumerate() {
                    ui.push_id(way.title, |ui| {
                        if i > 0 {
                            ui.separator();
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(tr(way.title));
                            if widgets::primary(ui, &config, "Insert").clicked() {
                                chosen = Some(way);
                            }
                            if self.format == Format::Latex {
                                for package in &way.packages {
                                    ui.weak(format!("\\usepackage{{{package}}}"));
                                }
                            }
                        });
                        let has_other = !way.codes[index(other)].is_empty();
                        if has_other && ui.available_width() > config.ui_font_size * 36. {
                            ui.columns(2, |columns| {
                                code(&mut columns[0], &config, way, self.format);
                                code(&mut columns[1], &config, way, other);
                            });
                        } else {
                            code(ui, &config, way, self.format);
                            if has_other {
                                code(ui, &config, way, other);
                            }
                        }
                    });
                }
            });
        });
        match chosen {
            Some(way) => Some(Answer::Insert(insertion(way, self.format))),
            None => modal.should_close().then_some(Answer::Close),
        }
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

/// Each way has LaTeX and Typst, and a name in the other languages.
#[test]
fn every_way_is_whole() {
    let words = include_str!("../../../../core/locales/pt-BR.toml");
    for way in WAYS.iter() {
        let [latex, typst, markdown] = &way.codes;
        assert!(!latex.is_empty() && !typst.is_empty(), "{}", way.title);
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
