//! The list that appears while writing: commands, environments, labels, citations, files.
//!
//! The idea: what comes before the cursor says what is wanted (inside `\cite{`, a
//! citation); only there is searched, by beginning and then by letters in order. In: the
//! text, the cursor and the names of the project. Out: the options, and the replacement
//! each one makes.
#[cfg(test)]
use super::buffer::BufferKind;
use super::buffer::DocumentBuffer;
use super::snippets::Tabstops;
use crate::{
    format::Format,
    names::{Name, Names},
    symbols,
};
use egui::{Event, Key};
const COMMANDS: &str = "section{} subsection{} subsubsection{} textbf{} textit{} textcolor{}{} texttt{} underline{} emph{} frac{}{} sqrt{} sum int lim usepackage[]{} label{} ref{} eqref{} cite{} citep{} citet{} cref{} Cref{} includegraphics[]{} begin{} end{} documentclass[]{} title{} author{} date{} maketitle item chapter{} paragraph{} caption{} footnote{} href{}{} url{} input{} include{} newcommand{}{} part{} color{} SI{}{} qty{}{} left right times cdot infty partial nabla sin cos tan log exp alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa lambda mu nu xi omicron pi varpi rho varrho sigma varsigma tau upsilon phi varphi chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega";
/// Commands whose argument cites something the project defines.
const REFERENCES: &[&str] = &[
    "ref", "eqref", "pageref", "autoref", "cref", "Cref", "nameref", "vref",
];
const FILES: &[&str] = &[
    "input",
    "include",
    "includegraphics",
    "subfile",
    "bibliography",
    "addbibresource",
];
const TYPST: &str = "set show let import include figure image table grid align text heading par page enum list terms cite bibliography link footnote quote raw strong emph underline strike highlight super sub smallcaps lorem outline pagebreak colbreak columns block box rect circle ellipse line polygon place pad stack rotate scale counter context measure numbering datetime rgb luma cmyk math.equation figure.caption table.header table.cell table.hline sys calc";
const ENVS: &str = "equation equation* align align* gather gather* itemize tabular figure cases pmatrix bmatrix document table matrix array center alignat alignat* flalign flalign* eqnarray eqnarray* multline multline* subequations tikzpicture lstlisting algorithm algorithmic theorem proof minipage tabularx longtable enumerate description";
/// The types of entry and the fields a new one opens with.
const ENTRIES: [(&str, &str); 14] = [
    (
        "article",
        "author title journal year volume number pages doi",
    ),
    ("book", "author title publisher year"),
    ("inproceedings", "author title booktitle year pages doi"),
    (
        "incollection",
        "author title booktitle publisher year pages",
    ),
    ("phdthesis", "author title school year"),
    ("mastersthesis", "author title school year"),
    ("techreport", "author title institution year"),
    ("misc", "author title year url"),
    ("online", "author title url urldate"),
    ("proceedings", "title year editor"),
    ("manual", "title organization year"),
    ("inbook", "author title chapter publisher year"),
    ("unpublished", "author title note"),
    ("string", ""),
];
const FIELDS: &str = "abstract address annote author booktitle chapter crossref date doi edition editor eprint archiveprefix primaryclass file howpublished institution isbn issn journal journaltitle keywords language location month note number organization pages publisher school series title translator type url urldate volume year";
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Command,
    Environment,
    /// A label, a citation or a file between braces.
    Name,
    /// A new entry of a bibliography, which comes with its fields.
    Entry,
    /// The name of a field, which comes with its braces.
    Field,
}

#[derive(Clone, Debug, PartialEq)]
struct Item {
    /// What was typed, without the backslash of the command.
    text: String,
    detail: String,
    sign: Option<char>,
}

pub struct Completion {
    start: usize,
    end: usize,
    kind: Kind,
    items: Vec<Item>,
    index: usize,
}
impl Completion {
    pub fn detect(b: &DocumentBuffer, names: &Names) -> Option<Self> {
        let format = b.format();
        if format == Format::Plain || !b.selected().is_empty() {
            return None;
        }
        let line = b
            .rope()
            .slice(b.line_range(b.line()).start..b.cursor)
            .to_string();
        if b.is_bibliography() {
            return Self::bibliography(b, &line);
        }
        if format != Format::Latex {
            let found = Self::markup(b, &line, names, format);
            let is_latex = || {
                format.has_latex_math()
                    && super::syntax::place(b, b.cursor) == super::syntax::Place::Math
            };
            if found.is_some() || !is_latex() {
                return found;
            }
        }
        let (before, suffix) = line.rsplit_once('\\')?;
        if before.ends_with('\\') || before.replace("\\%", "").contains('%') {
            return None;
        }
        if let Some(completion) = Self::name(b, suffix, names) {
            return Some(completion);
        }
        let environment = suffix.strip_prefix("begin{");
        let env = environment.is_some();
        // Typing '}' steps over the brace that closed itself. It enters the replaced
        // stretch, but never the name of the environment searched.
        let fragment = environment.unwrap_or(suffix);
        let closed = environment.and_then(|name| name.strip_suffix('}'));
        let prefix = closed.unwrap_or(fragment);
        if prefix.is_empty() && (!env || closed.is_some()) {
            return None;
        }
        let own = if env {
            &names.environments
        } else {
            &names.commands
        };
        let known = (if env { ENVS } else { COMMANDS }).split_whitespace();
        let mut items: Vec<Item> = own
            .iter()
            .map(|name| (name.text.as_str(), name.detail.as_str()))
            .chain(known.map(|name| (name, "")))
            .filter(|(text, _)| {
                let name = text.split(['{', '[']).next();
                name.is_some_and(|name| name.starts_with(prefix))
            })
            .map(|(text, detail)| Item {
                text: text.to_owned(),
                detail: detail.to_owned(),
                sign: symbols::character(&format!("\\{text}")).filter(|_| !env),
            })
            .collect();
        // The symbols also answer to synonyms: `\somat` finds `\sum`.
        if !env && prefix.chars().all(char::is_alphabetic) && prefix.chars().count() > 1 {
            for symbol in symbols::search(prefix) {
                let name = &symbol.command[1..];
                if !items.iter().any(|item| item.text == name) {
                    items.push(Item {
                        text: name.to_owned(),
                        detail: symbol.package.map(str::to_owned).unwrap_or_default(),
                        sign: Some(symbol.character),
                    });
                }
            }
        }
        if items.is_empty() || closed.is_some() && items.iter().any(|item| item.text == prefix) {
            return None;
        }
        Some(Self {
            start: b.cursor - fragment.chars().count(),
            end: b.cursor,
            items,
            kind: if env {
                Kind::Environment
            } else {
                Kind::Command
            },
            index: 0,
        })
    }

    /// `\cite{a,b|` completes `b`; the accents and the words of the title count.
    fn name(b: &DocumentBuffer, suffix: &str, names: &Names) -> Option<Self> {
        let (command, typed) = suffix.split_once('{')?;
        let command = command.split('[').next()?.trim_end_matches('*');
        let is_citation = command.contains("cite") || command.contains("Cite");
        let list: &[Name] = if is_citation {
            &names.citations
        } else if REFERENCES.contains(&command) {
            &names.labels
        } else if FILES.contains(&command) {
            &names.files
        } else {
            return None;
        };
        if typed.contains('}') {
            return None;
        }
        let typed = typed.rsplit(',').next()?.trim_start();
        Self::among(b, typed, list.iter().collect())
    }

    /// `@art` starts an entry, and a word alone in a line is a field.
    fn bibliography(b: &DocumentBuffer, line: &str) -> Option<Self> {
        let (kind, typed, names) = if let Some(typed) = line.trim_start().strip_prefix('@') {
            let names = ENTRIES.map(|(name, fields)| (name, fields.replace(' ', ", ")));
            (Kind::Entry, typed, names.to_vec())
        } else {
            let typed = line.trim_start();
            let names = FIELDS.split(' ').map(|name| (name, String::new()));
            (Kind::Field, typed, names.collect())
        };
        let is_word = typed.chars().all(|c| c.is_ascii_alphabetic());
        if !is_word || typed.is_empty() && kind == Kind::Field {
            return None;
        }
        let typed = typed.to_ascii_lowercase();
        let found = names
            .into_iter()
            .filter(|(name, _)| name.starts_with(&typed));
        let items: Vec<_> = found
            .map(|(name, detail)| Item {
                text: name.into(),
                detail,
                sign: None,
            })
            .collect();
        (!items.is_empty()).then(|| Self {
            start: b.cursor - typed.len(),
            end: b.cursor,
            kind,
            items,
            index: 0,
        })
    }

    /// `@key`, the files between quotes and the functions of Typst.
    fn markup(b: &DocumentBuffer, line: &str, names: &Names, format: Format) -> Option<Self> {
        let is_name = |c: char| c.is_alphanumeric() || "_-:.".contains(c);
        let before = line.trim_end_matches(is_name);
        let typed = &line[before.len()..];
        let is_word = |text: &str| text.ends_with(char::is_alphanumeric);
        if let Some(before) = before.strip_suffix('@')
            && !is_word(before)
        {
            let labels = names.labels.iter().filter(|_| format == Format::Typst);
            return Self::among(b, typed, labels.chain(&names.citations).collect());
        }
        let opening = match format {
            Format::Markdown => line.rfind("](").map(|at| at + 2),
            _ => [
                "image(\"",
                "include \"",
                "import \"",
                "bibliography(\"",
                "read(\"",
            ]
            .iter()
            .find_map(|call| Some(line.rfind(call)? + call.len())),
        };
        if let Some(typed) = opening.map(|at| &line[at..])
            && !typed.contains(['"', ')'])
        {
            return Self::among(b, typed, names.files.iter().collect());
        }
        if format == Format::Typst && before.ends_with('#') && !typed.is_empty() {
            let known: Vec<Name> = TYPST
                .split_whitespace()
                .filter(|name| name.starts_with(typed))
                .map(|name| Name {
                    text: name.into(),
                    detail: String::new(),
                })
                .collect();
            return Self::among(b, typed, known.iter().collect());
        }
        None
    }

    fn among(b: &DocumentBuffer, typed: &str, list: Vec<&Name>) -> Option<Self> {
        let wanted = symbols::fold(typed);
        let is_match = |name: &&Name| {
            symbols::fold(&name.text).contains(&wanted)
                || symbols::fold(&name.detail).contains(&wanted)
        };
        let mut found: Vec<&Name> = list.into_iter().filter(is_match).collect();
        found.sort_by_key(|name| !symbols::fold(&name.text).starts_with(&wanted));
        if found.is_empty() || found.len() == 1 && found[0].text == typed {
            return None;
        }
        Some(Self {
            start: b.cursor - typed.chars().count(),
            end: b.cursor,
            items: found
                .into_iter()
                .take(200)
                .map(|name| Item {
                    text: name.text.clone(),
                    detail: name.detail.clone(),
                    sign: None,
                })
                .collect(),
            kind: Kind::Name,
            index: 0,
        })
    }

    /// Whether the cursor is where the names of the project are needed.
    pub fn wants_names(b: &DocumentBuffer) -> bool {
        let line = b
            .rope()
            .slice(b.line_range(b.line()).start..b.cursor)
            .to_string();
        if !b.is_latex() && line.contains(['@', '(', '"']) {
            return true;
        }
        line.rsplit_once('\\').is_some_and(|(_, suffix)| {
            let command = suffix.split(['{', '[']).next().unwrap_or_default();
            command.contains("cite")
                || REFERENCES.contains(&command)
                || FILES.contains(&command)
                || command == "begin"
        })
    }
    pub fn after_accept(b: &DocumentBuffer, event: &Event) -> Option<Self> {
        if matches!(
            event,
            Event::Key {
                key: Key::Escape,
                ..
            }
        ) {
            return None;
        }
        Self::environment(b)
    }
    pub fn environment(b: &DocumentBuffer) -> Option<Self> {
        Self::detect(b, &Names::default()).filter(|c| c.kind == Kind::Environment)
    }
    pub fn handle(
        &mut self,
        event: &Event,
        b: &mut DocumentBuffer,
        width: usize,
        stops: &mut Option<Tabstops>,
    ) -> Option<bool> {
        let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if modifiers.alt || b.cursor != self.end || !b.selected().is_empty() {
            return None;
        }
        let count = self.items.len();
        match (*key, modifiers.ctrl, modifiers.shift) {
            (Key::ArrowDown, false, false) | (Key::N, true, false) => {
                self.index = (self.index + 1) % count
            }
            (Key::ArrowUp, false, false) | (Key::P, true, false) => {
                self.index = (self.index + count - 1) % count
            }
            (Key::Escape, _, _) => return Some(true),
            (Key::Tab | Key::Enter, false, false) => {
                self.accept(b, width, self.index, stops);
                return Some(true);
            }
            _ => return None,
        }
        Some(false)
    }
    pub fn accept(
        &self,
        b: &mut DocumentBuffer,
        width: usize,
        index: usize,
        stops: &mut Option<Tabstops>,
    ) {
        let item = self.items[index].text.as_str();
        let env = self.kind == Kind::Environment;
        if env
            && let Some(fields) = stops
                .as_mut()
                .filter(|s| s.mirrors_active(self.start..self.end))
        {
            // The snippet of the environment already owns the body and the \end.
            b.replace(self.start..self.end, item);
            if !fields.advance(b) || fields.finished() {
                *stops = None;
            }
            return;
        } else if self.kind == Kind::Name {
            b.replace(self.start..self.end, item);
        } else if self.kind == Kind::Field {
            b.replace(self.start..self.end, &format!("{item} = {{}},"));
            b.move_to(self.start + item.len() + 4, false);
        } else if self.kind == Kind::Entry {
            let nl = b.newline();
            let fields = ENTRIES.iter().find(|(name, _)| *name == item);
            let fields = fields.map_or("", |(_, fields)| fields).split(' ');
            let widest = fields.clone().map(str::len).max().unwrap_or(0);
            let lines: String = fields
                .filter(|field| !field.is_empty())
                .map(|field| format!(",{nl}  {field:widest$} = {{}}"))
                .collect();
            let end = if lines.is_empty() { "" } else { nl };
            // The brace that closed itself when the person typed one is already there.
            b.replace(self.start..self.end, &format!("{item}{{{lines}{end}}}"));
            b.move_to(self.start + item.len() + 1, false);
        } else if env {
            let indent: String = b
                .rope()
                .line(b.line())
                .chars()
                .take_while(|c| matches!(c, ' ' | '\t'))
                .collect();
            let nl = b.newline();
            let body = if item == "document" {
                "".into()
            } else {
                " ".repeat(width)
            };
            let first = format!("{item}}}{nl}{indent}{body}");
            let paired = b.rope().get_char(self.end - 1) != Some('}')
                && b.rope().get_char(self.end) == Some('}');
            let end = self.end + usize::from(paired);
            b.replace(
                self.start..end,
                &format!("{first}{nl}{indent}\\end{{{item}}}"),
            );
            b.move_to(self.start + first.chars().count(), false);
        } else {
            if let Some(i) = item.find(['{', '[']) {
                let existing = matches!(b.rope().get_char(self.end), Some('{' | '['));
                b.replace(
                    self.start..self.end,
                    if existing { &item[..i] } else { item },
                );
                b.move_to(self.start + i + 1, false);
            } else {
                b.replace(self.start..self.end, item);
            }
        }
        if stops.as_mut().is_some_and(|s| !s.sync(b)) {
            *stops = None;
        }
    }
    pub fn layer() -> egui::LayerId {
        egui::LayerId::new(egui::Order::Foreground, "completion".into())
    }
    /// `draw_sign` paints a mathematical character inside a rectangle.
    pub fn show(
        &self,
        ctx: &egui::Context,
        pos: egui::Pos2,
        p: crate::theme::Palette,
        mut draw_sign: impl FnMut(&egui::Ui, egui::Rect, char),
    ) -> Option<usize> {
        const SHOWN: usize = 8;
        let mut chosen = None;
        egui::Area::new(Self::layer().id)
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .fade_in(false)
            .movable(false)
            .constrain(true)
            .show(ctx, |ui| {
                let frame = egui::Frame::new().fill(p.surface).stroke((1., p.border));
                frame.inner_margin(4).show(ui, |ui| {
                    let start = self.index.saturating_sub(SHOWN - 1);
                    let size = egui::TextStyle::Body.resolve(ui.style()).size;
                    let font = egui::FontId::monospace(size);
                    let layout = |text: String, color| {
                        ui.painter().layout_no_wrap(text, font.clone(), color)
                    };
                    let lines: Vec<_> = self.items[start..]
                        .iter()
                        .take(SHOWN)
                        .map(|item| {
                            let mark = if self.kind == Kind::Command { "\\" } else { "" };
                            let mut detail: String = item.detail.chars().take(56).collect();
                            if detail.len() < item.detail.len() {
                                detail.push('…');
                            }
                            (
                                layout(format!("{mark}{}", item.text), p.fg),
                                layout(detail, p.muted),
                                item.sign,
                            )
                        })
                        .collect();
                    let widest = |f: &dyn Fn(&_) -> f32| lines.iter().map(f).fold(0., f32::max);
                    type Line = (
                        std::sync::Arc<egui::Galley>,
                        std::sync::Arc<egui::Galley>,
                        Option<char>,
                    );
                    let name = widest(&|l: &Line| l.0.size().x);
                    let detail = widest(&|l: &Line| l.1.size().x);
                    let sign = if lines.iter().any(|l| l.2.is_some()) {
                        size * 2.
                    } else {
                        0.
                    };
                    let gap = if detail > 0. { size } else { 0. };
                    let width = 12. + sign + name + gap + detail;
                    ui.spacing_mut().item_spacing.y = 0.;
                    for (offset, (label, detail, character)) in lines.into_iter().enumerate() {
                        let i = start + offset;
                        let height = label.size().y + if sign > 0. { size * 0.5 } else { 3. };
                        let (rect, response) =
                            ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
                        if i == self.index || response.hovered() {
                            let strength = if i == self.index { 0.32 } else { 0.14 };
                            ui.painter()
                                .rect_filled(rect, 0., p.accent.gamma_multiply(strength));
                        }
                        let middle = rect.center().y - label.size().y * 0.5;
                        let mut x = rect.left() + 6.;
                        if let Some(character) = character {
                            let area = egui::Rect::from_min_max(
                                egui::pos2(x, rect.top()),
                                egui::pos2(x + sign, rect.bottom()),
                            );
                            draw_sign(ui, area, character);
                        }
                        x += sign;
                        ui.painter().galley(egui::pos2(x, middle), label, p.fg);
                        ui.painter()
                            .galley(egui::pos2(x + name + gap, middle), detail, p.muted);
                        if response.clicked() {
                            chosen = Some(i);
                        }
                    }
                });
            });
        chosen
    }
}

#[test]
fn command_templates_leave_the_cursor_in_the_first_argument() {
    for (input, expected, column) in [
        (r"\beg", r"\begin{}", 7),
        (r"\textc", r"\textcolor{}{}", 11),
        (r"\includegr", r"\includegraphics[]{}", 17),
    ] {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, input);
        b.move_to(b.len(), false);
        let changes = b.trace_mutations();
        Completion::detect(&b, &Names::default())
            .unwrap()
            .accept(&mut b, 4, 0, &mut None);
        assert_eq!(
            changes.try_recv().unwrap().0,
            super::buffer::MutationOrigin::LocalUser
        );
        assert_eq!(b.rope().to_string(), expected);
        assert_eq!(b.cursor, column);
        assert_eq!(Completion::environment(&b).is_some(), input == r"\beg");
    }
}

#[test]
fn names_and_synonyms_are_completed() {
    let name = |text: &str, detail: &str| Name {
        text: text.into(),
        detail: detail.into(),
    };
    let names = Names {
        citations: vec![
            name("knuth1984", "Knuth (1984) The TeXbook"),
            name("souza", "Souza (2024) Marés"),
        ],
        labels: vec![name("fig:maré", "Introdução")],
        commands: vec![name("vetor{}{}", "main.tex")],
        ..Default::default()
    };
    for (typed, first, result) in [
        ("ç \\cite{a, mares", "souza", "ç \\cite{a, souza"),
        ("\\citep[p. 2]{tex", "knuth1984", "\\citep[p. 2]{knuth1984"),
        ("\\ref{mar", "fig:maré", "\\ref{fig:maré"),
        ("\\somat", "sum", "\\sum"),
        ("\\vet", "vetor{}{}", "\\vetor{}{}"),
    ] {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, typed);
        b.move_to(b.len(), false);
        let menu = Completion::detect(&b, &names).unwrap();
        assert_eq!(menu.items[0].text, first);
        menu.accept(&mut b, 4, 0, &mut None);
        assert_eq!(b.rope().to_string(), result);
    }
    let mut b = DocumentBuffer::new(None, BufferKind::Document, "\\cite{souza");
    b.move_to(b.len(), false);
    assert!(Completion::wants_names(&b) && Completion::detect(&b, &names).is_none());
}

#[test]
fn names_and_files_of_markdown_and_typst() {
    let mut names = Names::default();
    names.read("r.bib".as_ref(), "@book{silva2020, title={Ação}}");
    names.read("a.typ".as_ref(), "= Método <sec:metodo>");
    names.add_file("img/maré 🙂.png");
    let ask = |name: &str, text: &str| {
        let mut b = DocumentBuffer::new(Some(name.into()), BufferKind::Document, text);
        b.cursor = b.len();
        let found = Completion::detect(&b, &names)?;
        let mut stops = None;
        found.accept(&mut b, 4, 0, &mut stops);
        Some(b.rope().to_string())
    };
    let own = |text: &str| Some(text.to_owned());
    assert_eq!(ask("a.md", "ç [@sil"), own("ç [@silva2020"));
    assert_eq!(ask("a.md", "e-mail a@sil"), None);
    assert_eq!(ask("a.md", "![x](img"), own("![x](img/maré 🙂.png"));
    assert_eq!(ask("a.md", "texto \\sec"), None);
    assert_eq!(ask("a.md", "$\\alph"), own("$\\alpha"));
    assert_eq!(ask("a.typ", "ver @metodo"), own("ver @sec:metodo"));
    assert_eq!(
        ask("a.typ", "#image(\"img"),
        own("#image(\"img/maré 🙂.png")
    );
    assert_eq!(ask("a.typ", "#pageb"), own("#pagebreak"));
    assert_eq!(ask("a.txt", "\\sec"), None);
}

#[test]
fn a_bibliography_offers_entries_and_fields() {
    let open = |text: &str| {
        let mut b = DocumentBuffer::new(Some("ç.bib".into()), BufferKind::Document, text);
        b.move_to(b.len(), false);
        b
    };
    let mut b = open("@misc{a}\r\n@Inpro");
    let menu = Completion::detect(&b, &Names::default()).unwrap();
    assert_eq!(menu.items[0].text, "inproceedings");
    menu.accept(&mut b, 4, 0, &mut None);
    let text = b.rope().to_string();
    assert!(
        text.starts_with("@misc{a}\r\n@inproceedings{,\r\n  author    = {},\r\n"),
        "{text}"
    );
    assert!(text.ends_with("  doi       = {}\r\n}"), "{text}");
    assert_eq!(text.chars().nth(b.cursor - 1), Some('{'));
    let mut b = open("@book{ação,\n  publ");
    let menu = Completion::detect(&b, &Names::default()).unwrap();
    menu.accept(&mut b, 4, 0, &mut None);
    assert_eq!(b.rope().to_string(), "@book{ação,\n  publisher = {},");
    assert_eq!(b.rope().char(b.cursor), '}');
    for text in ["@book{key", "  author = {Ana", "texto livre"] {
        assert!(
            Completion::detect(&open(text), &Names::default()).is_none(),
            "{text}"
        );
    }
}
#[test]
fn clicking_a_citation_completion_selects_the_row() {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    let names = Names {
        citations: vec![
            Name {
                text: "knuth1984".into(),
                detail: "Knuth".into(),
            },
            Name {
                text: "knuth2020".into(),
                detail: "Second".into(),
            },
        ],
        ..Default::default()
    };
    let mut b = DocumentBuffer::new(None, BufferKind::Document, r"\cite{kn");
    b.move_to(b.len(), false);
    let menu = Completion::detect(&b, &names).unwrap();
    let ctx = egui::Context::default();
    let pos = Pos2::new(100., 100.);
    let frame = |events| {
        let mut chosen = None;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(800., 600.),
                )),
                events,
                ..Default::default()
            },
            |_ui| {
                chosen = menu.show(
                    &ctx,
                    pos,
                    crate::theme::find("Default")
                        .unwrap_or_else(|| crate::theme::palette(&Default::default())),
                    |_, _, _| {},
                );
            },
        );
        output.textures_delta.clear();
        chosen
    };
    frame(vec![]);
    frame(vec![]);
    let p = pos + egui::vec2(20., 8.);
    let button = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(vec![Event::PointerMoved(p), button(true)]);
    assert_eq!(frame(vec![button(false)]), Some(0));
}
