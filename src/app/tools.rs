//! The Insert menu, and the names completion offers.
//!
//! The idea: the window gives back the code and here it enters the text, with the
//! indentation of the line and the `\usepackage` it needs. The names of the project are
//! read off the screen, with what was not saved yet. In: `Answer`. Out: the text and the
//! `.bib` changed.
use super::*;
use crate::{
    bibtex,
    editor::keymap::Tool,
    integrations::{background, brief::Brief, mendeley, references::add_to, zotero},
    latex::{has_package, package_position},
    names::Names,
    preview::math::MathCache,
    survey::{Survey, survey},
    ui::tools::{
        Answer, Desk, Insertion, Panel,
        reopen::{Found, reopen},
    },
};
use std::{sync::mpsc::Receiver, time::Instant};

/// What a reading of the project finds.
type Reading = (Names, Vec<bibtex::Entry>, Survey, Brief);

pub(super) struct Tools {
    pub panel: Option<Box<dyn Panel>>,
    pub helper: ui::tools::helper::Helper,
    pub last_format: Option<Format>,
    pub math: MathCache,
    pub names: Names,
    pub references: Vec<bibtex::Entry>,
    pub survey: Survey,
    /// What the suggestion of the AI knows about the whole document.
    pub brief: Brief,
    reading: Option<Receiver<Reading>>,
    read_at: Option<Instant>,
    /// The open text and the state of the project that the last answer is about.
    pub read_of: Option<(ropey::Rope, u64)>,
    /// The same, for what is on the screen, and since when it does not change.
    pub seen: Option<(ropey::Rope, u64)>,
    pub seen_at: Instant,
    /// A folder just made from a template, waiting to be opened.
    pub new_project: Option<PathBuf>,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            panel: None,
            helper: ui::tools::helper::Helper::new(Format::Latex),
            last_format: None,
            math: Default::default(),
            names: Default::default(),
            references: vec![],
            survey: Default::default(),
            brief: Default::default(),
            reading: None,
            read_at: None,
            read_of: None,
            seen: None,
            seen_at: Instant::now(),
            new_project: None,
        }
    }
}

#[cfg(test)]
impl Tools {
    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }
}

/// The names are read again, when needed, after this time.
const FRESH: std::time::Duration = std::time::Duration::from_secs(2);

impl Texterm {
    /// The format for the helper, including when a plain file is open.
    pub(super) fn helper_format(&self) -> Format {
        match self.active().format() {
            Format::Plain => self
                .tools
                .last_format
                .unwrap_or_else(|| match Format::untitled() {
                    Format::Plain => Format::Latex,
                    format => format,
                }),
            format => format,
        }
    }
    /// Reads the names of the project for completion, unless they are fresh.
    pub(super) fn read_names(&mut self, ctx: &Context) {
        if self.tools.read_at.is_none_or(|at| at.elapsed() >= FRESH) {
            self.read_project(ctx);
        }
    }

    /// Whether the inline suggestion takes what the whole document is about.
    pub(super) fn sends_brief(&self) -> bool {
        let c = &self.config;
        c.has(Module::Ai) && c.ghost_text_enabled && c.ai_include_active_context
    }

    /// Reads in the background the whole project: labels, citations and commands, the
    /// outline and what does not match between files. Text not saved yet counts.
    pub(super) fn read_project(&mut self, ctx: &Context) {
        if self.tools.reading.is_some() {
            return;
        }
        self.tools.read_at = Some(Instant::now());
        self.tools.read_of = Some((self.active().rope().clone(), self.project.revision));
        let main = self.build_path();
        let open: Vec<_> = self
            .buffers
            .iter()
            .enumerate()
            .filter(|(i, b)| b.path.is_some() || *i == self.active)
            .map(|(_, b)| (b.path.clone().unwrap_or_default(), b.rope().clone()))
            .collect();
        let root = self.project.project_root.clone();
        let base = self
            .build_path()
            .and_then(|main| Some(main.parent()?.to_owned()));
        let entries = self.project.entries.clone();
        let has_brief = self.sends_brief();
        self.tools.reading = Some(background(ctx, move || {
            let mut names = Names::default();
            let mut references = Vec::new();
            let mut read = |names: &mut Names, path: &Path, text: &str| {
                names.read(path, text);
                if bibliography(path) {
                    references.extend(bibtex::parse(text));
                }
            };
            for (path, rope) in &open {
                read(&mut names, path, &rope.to_string());
            }
            for path in &entries {
                let is_open = open.iter().any(|(p, _)| p == path);
                let has_names = crate::project::compiles(path) || bibliography(path);
                if has_names
                    && !is_open
                    && let Ok(text) = fs::read_to_string(path)
                {
                    read(&mut names, path, &text);
                }
                let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
                let is_picture = ["png", "jpg", "jpeg", "pdf", "eps", "svg"]
                    .iter()
                    .any(|e| extension == *e);
                let base = base.as_deref().or(root.as_deref());
                if (is_picture || has_names)
                    && let Some(short) = base.and_then(|base| path.strip_prefix(base).ok())
                {
                    let short = short.to_string_lossy().replace('\\', "/");
                    names.add_file(short.strip_suffix(".tex").unwrap_or(&short));
                }
            }
            names.finish();
            let read = |path: &Path| {
                let same = |(own, _): &&(PathBuf, _)| crate::files::paths::same_source(own, path);
                match open.iter().find(same) {
                    Some((_, rope)) => Some(rope.to_string()),
                    None => fs::read_to_string(path).ok(),
                }
            };
            let survey = main.map(|main| survey(&main, &read)).unwrap_or_default();
            let brief = match has_brief {
                true => Brief::of(&survey, &read),
                false => Brief::default(),
            };
            (names, references, survey, brief)
        }));
    }

    pub(super) fn poll_names(&mut self) {
        let done = self
            .tools
            .reading
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        if let Some((names, references, survey, brief)) = done {
            self.tools.reading = None;
            self.tools.survey = survey;
            self.tools.brief = brief;
            // The problems panel looks again.
            self.issues_revision = Default::default();
            self.tools.names = names;
            self.tools.references = references;
            let buffer = &self.buffers[self.active];
            if self.config.has(Module::Autocomplete)
                && self.completion.is_none()
                && crate::editor::autocomplete::Completion::wants_names(buffer)
            {
                self.completion =
                    crate::editor::autocomplete::Completion::detect(buffer, &self.tools.names);
            }
        }
    }

    /// Opens the file or the folder given on the command line.
    pub fn open_argument(&mut self, path: PathBuf) {
        self.home = None;
        self.focus_editor = true;
        if path.is_dir() {
            self.open_folder(path, false);
        } else {
            self.open_project_file(path);
        }
    }

    pub(super) fn open_tool(&mut self, tool: Tool, ctx: &Context) {
        self.completion = None;
        let buffer = &mut self.buffers[self.active];
        let format = match buffer.kind {
            BufferKind::Document => buffer.format(),
            _ => Format::Latex,
        };
        // The table, the matrix or the formula that is already there opens again.
        let mut tool = tool;
        if matches!(tool, Tool::Table | Tool::Equation) {
            let text = buffer.rope().to_string();
            let to_byte = |at| buffer.rope().char_to_byte(at);
            let selected = buffer.selected();
            let selected = to_byte(selected.start)..to_byte(selected.end);
            let has_grid = self.config.has(Module::Tables);
            match reopen(tool, &text, selected, format, has_grid) {
                Found::Nothing => {}
                Found::Unreadable => {
                    let why = tr(
                        "The window cannot show this code without losing part of it. Edit it in the text.",
                    );
                    self.notices = Some(why.into());
                    return;
                }
                Found::Piece(found, range) => {
                    let to_char = |byte| buffer.rope().byte_to_char(byte);
                    let range = to_char(range.start)..to_char(range.end);
                    buffer.move_to(range.start, false);
                    buffer.move_to(range.end, true);
                    tool = found;
                }
            }
        }
        let selection = match tool {
            Tool::Table | Tool::Equation => buffer.rope().slice(buffer.selected()).to_string(),
            _ => String::new(),
        };
        self.tools.read_at = None;
        self.read_names(ctx);
        self.tools.panel = Some(ui::tools::open(tool, &selection, format));
    }

    pub(super) fn tool_dialog(&mut self, ctx: &Context) {
        let Some(panel) = &mut self.tools.panel else {
            return;
        };
        let mut config = self.config.clone();
        let answer = panel.show(
            ctx,
            &mut Desk {
                config: &mut config,
                strings: &self.strings,
                math: &mut self.tools.math,
                references: &self.tools.references,
                root: self.project.project_root.as_deref(),
            },
        );
        if (&config.zotero_user, &config.mendeley_app)
            != (&self.config.zotero_user, &self.config.mendeley_app)
        {
            self.persist(config, ctx);
        }
        let Some(answer) = answer else { return };
        let stays = matches!(
            answer,
            Answer::InsertAnother(_) | Answer::Failed(_) | Answer::Reread
        );
        if !stays {
            self.tools.panel = None;
            self.focus_editor = true;
        }
        match answer {
            Answer::Close => {}
            Answer::Failed(reason) => self.notices = Some(reason),
            Answer::Insert(insertion) | Answer::InsertAnother(insertion) => self.insert(insertion),
            Answer::Cite(entry) => self.cite(entry),
            Answer::Reread => {
                if let Err(error) = self.project.refresh() {
                    self.notices = Some(error.to_string());
                }
                self.tools.read_at = None;
                self.read_names(ctx);
            }
        }
    }

    /// Puts the code over the selection, with the packages it needs. The writing helper
    /// writes them as notes above its code.
    pub(super) fn insert(&mut self, insertion: Insertion) {
        self.completion = None;
        let buffer = &mut self.buffers[self.active];
        let mut notes = insertion.dependency_notes();
        let mut range = buffer.selected();
        let is_math =
            crate::editor::syntax::place(buffer, range.start) == crate::editor::syntax::Place::Math;
        // A formula that is already there has its renderer, and the note would split it.
        if is_math && insertion.format == Some(Format::Markdown) {
            notes.clear();
        }
        let is_template = insertion.template.is_some();
        let mut text = insertion.template.unwrap_or(insertion.text);
        let mut cursor = insertion.cursor;
        if insertion.is_math && !is_math {
            text = format!("${}$", text.trim_end());
            cursor = Some(cursor.map_or_else(|| text.chars().count(), |at| at + 1));
        }
        cursor = cursor.map(|at| notes.chars().count() + at);
        text = notes + &text;
        let line = buffer.rope().char_to_line(range.start);
        let start = buffer.rope().line_to_char(line);
        let before = buffer.rope().slice(start..range.start).to_string();
        if text.contains('\n') {
            let indent: String = before
                .chars()
                .take_while(|c| matches!(c, ' ' | '\t'))
                .collect();
            let newline = buffer.newline();
            if let Some(at) = &mut cursor {
                let lines = text.chars().take(*at).filter(|c| *c == '\n').count();
                *at += lines * (newline.chars().count() + indent.chars().count() - 1);
            }
            text = text.replace('\n', &format!("{newline}{indent}"));
            // A block has lines of its own. A matrix that changes stays in its formula.
            let is_replaced = insertion.is_math && is_math && !range.is_empty();
            if !before.trim().is_empty() && !is_replaced {
                if let Some(at) = &mut cursor {
                    *at += newline.chars().count() + indent.chars().count();
                }
                text = format!("{newline}{indent}{text}");
            }
        }
        range.end = range.end.max(range.start);
        let rest = buffer.rope().slice(range.end..).chars();
        let has_rest = rest.take_while(|c| *c != '\n').any(|c| !c.is_whitespace());
        if has_rest && !is_math && text.contains('\n') && !text.ends_with('\n') {
            text += buffer.newline();
        }
        self.tabstops = None;
        if is_template {
            let expanded = crate::snippets::parser::render_template(&text, range.start);
            buffer.replace(range.clone(), &expanded.text);
            if !expanded.fields.is_empty() {
                let stops = crate::snippets::engine::Tabstops::new(buffer, expanded.fields);
                if !stops.finished() {
                    self.tabstops = Some(stops);
                }
            }
        } else {
            let end = cursor.unwrap_or_else(|| text.chars().count());
            buffer.replace(range.clone(), &text);
            buffer.move_to(range.start + end, false);
        }
        self.reveal_cursor = true;
        if insertion.format.is_none() {
            for package in insertion.packages {
                self.require_package(package);
            }
        }
    }

    /// Adds a `\\usepackage` to the document that has the preamble.
    pub(super) fn require_package(&mut self, package: &str) {
        let has_preamble = |b: &DocumentBuffer| b.rope().to_string().contains("\\documentclass");
        let main = self.build_path();
        let index = if has_preamble(&self.buffers[self.active]) {
            Some(self.active)
        } else {
            self.buffers
                .iter()
                .position(|b| b.path.is_some() && b.path == main)
        };
        let line = format!("\\usepackage{{{package}}}");
        let Some(index) = index else {
            let text = main.and_then(|main| fs::read_to_string(main).ok());
            if text.is_none_or(|text| !has_package(&text, package)) {
                self.notices = Some(message(tr("Add {line} to the preamble."), "line", &line));
            }
            return;
        };
        let buffer = &mut self.buffers[index];
        let text = buffer.rope().to_string();
        if has_package(&text, package) {
            return;
        }
        let Some(at) = package_position(&text) else {
            self.notices = Some(message(tr("Add {line} to the preamble."), "line", &line));
            return;
        };
        let at = buffer.rope().byte_to_char(at);
        let line = format!("{line}{}", buffer.newline());
        let cursor = buffer.cursor
            + if at <= buffer.cursor {
                line.chars().count()
            } else {
                0
            };
        buffer.replace(at..at, &line);
        buffer.move_to(cursor, false);
        if index == self.active
            && let Some(stops) = &mut self.tabstops
        {
            stops.inserted(at, line.chars().count());
        }
    }

    /// Writes a reference in the bibliography of the project and cites it here.
    pub(super) fn cite(&mut self, entry: bibtex::Entry) {
        let folder = self
            .build_path()
            .and_then(|main| Some(main.parent()?.to_owned()));
        let known = self
            .project
            .entries
            .iter()
            .find(|p| takes_references(p))
            .cloned();
        let open = self
            .buffers
            .iter()
            .position(|b| b.path.as_deref().is_some_and(takes_references));
        let path = open.and_then(|i| self.buffers[i].path.clone()).or(known);
        let Some(path) = path.or_else(|| Some(folder?.join("references.bib"))) else {
            self.notices = Some(self.strings.need_path.clone());
            return;
        };
        let text = match open {
            Some(i) => self.buffers[i].rope().to_string(),
            None => fs::read_to_string(&path).unwrap_or_default(),
        };
        // Already in the project, in any file: it is only left to cite.
        let known = self.tools.references.iter();
        let known = known.clone().find(|e| e.is_same_work(&entry));
        let (changed, key) = match known {
            Some(same) => (None, same.key.clone()),
            None => add_to(&text, entry),
        };
        if let Some(text) = changed {
            let written = match open {
                Some(i) => {
                    let end = self.buffers[i].len();
                    self.buffers[i].replace(0..end, &text);
                    Ok(())
                }
                None => crate::files::write_data_file(&path, |file| {
                    std::io::Write::write_all(file, text.as_bytes())
                }),
            };
            if let Err(error) = written {
                self.report(&self.strings.save_error.clone(), &error.to_string());
                return;
            }
        }
        self.tools.read_at = None;
        let buffer = &self.buffers[self.active];
        let start = buffer.line_range(buffer.line()).start;
        let before = buffer.rope().slice(start..buffer.cursor).to_string();
        let format = buffer.format();
        let text = crate::editor::pieces::citation(format, &key, &before);
        self.insert(Insertion {
            text,
            ..Default::default()
        });
    }

    /// Draws the character of a symbol in the completion list.
    pub(super) fn draw_sign(math: &mut MathCache, ui: &egui::Ui, area: Rect, character: char) {
        let text = character.to_string();
        let size = ui.text_style_height(&egui::TextStyle::Body);
        ui::tools::paint_formula(ui, math, area.shrink(2.), &text, size, false);
    }
}

/// Whether a new reference may enter this file: the copy of a library is made again whole
/// on each sync and would lose it.
fn takes_references(path: &Path) -> bool {
    let is_copy = [zotero::MIRROR, mendeley::MIRROR]
        .iter()
        .any(|name| path.ends_with(name));
    bibliography(path) && !is_copy
}
