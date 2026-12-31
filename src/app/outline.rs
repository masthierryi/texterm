//! The document as a whole: its outline, the checks that need more than one file, and a
//! selection that becomes a file of its own.
//!
//! The idea: when the text rests for a moment, one background job reads the project from
//! the main file on (`survey`) and gathers the names that completion offers. The answer
//! is for the text that asked; until the next one, a problem of the open file is shown
//! only where its words still are. In: the open documents. Out: headings, problems and
//! names.
use super::*;
use crate::{
    files::paths::{confined_path, relative_to},
    i18n::tr,
    survey::Heading,
};
use std::time::{Duration, Instant};

/// How long the text has to rest.
const REST: Duration = Duration::from_millis(500);

/// A selection on its way to a file.
pub(super) struct Extraction {
    range: std::ops::Range<usize>,
    pub name: String,
    error: String,
}

impl Texterm {
    fn has_outline(&self) -> bool {
        self.config.show_outline && self.config.has(Module::Outline)
    }

    /// Reads the project again after a pause, if something on the screen needs it.
    pub(super) fn follow_project(&mut self, ctx: &Context) {
        let is_wanted = self.has_outline() || self.config.has(Module::Linter) || self.sends_brief();
        if !is_wanted || self.active().kind != BufferKind::Document {
            return;
        }
        let now = (self.active().rope().clone(), self.project.revision);
        let is_same = |old: &Option<(ropey::Rope, u64)>| {
            let known = old.as_ref();
            known.is_some_and(|old| old.0.is_instance(&now.0) && old.1 == now.1)
        };
        if is_same(&self.tools.read_of) {
            return;
        }
        if !is_same(&self.tools.seen) {
            self.tools.seen = Some(now);
            self.tools.seen_at = Instant::now();
        }
        let rested = self.tools.seen_at.elapsed();
        if rested < REST && self.tools.read_of.is_some() {
            ctx.request_repaint_after(REST - rested);
        } else {
            self.read_project(ctx);
        }
    }

    /// The problems found between files, where the text still says the same.
    pub(super) fn project_problems(&self) -> Vec<Diagnostic> {
        if !self.config.has(Module::Linter) {
            return vec![];
        }
        let here = self.active().path.as_deref();
        let rope = self.active().rope();
        let then = self.tools.read_of.as_ref().map(|(rope, _)| rope);
        let moved = then.map_or(0, |then| {
            rope.len_lines() as isize - then.len_lines() as isize
        });
        // The words of the problem, in the text it was found in and in the one of now.
        let words = |rope: &ropey::Rope, line: usize, problem: &crate::survey::Problem| {
            let start = rope.try_line_to_char(line).ok()? + problem.column;
            Some(rope.get_slice(start..start + problem.length)?.to_string())
        };
        let found = self.tools.survey.problems.iter();
        found
            .filter_map(|problem| {
                let is_here = |here| crate::files::paths::same_source(here, &problem.path);
                let mut line = problem.line;
                if let Some(then) = then.filter(|then| !then.is_instance(rope))
                    && here.is_some_and(is_here)
                {
                    let old = words(then, line, problem)?;
                    let places = [Some(line), line.checked_add_signed(moved)];
                    let is_same = |at: &usize| words(rope, *at, problem).as_ref() == Some(&old);
                    line = places.into_iter().flatten().find(is_same)?;
                }
                Some(Diagnostic {
                    path: Some(problem.path.clone()),
                    line: line + 1,
                    column: problem.column + 1,
                    warning: true,
                    message: problem.message.clone(),
                    compiler: false,
                    length: problem.length,
                    package: problem.package,
                })
            })
            .collect()
    }

    pub(super) fn outline_panel(
        &mut self,
        ui: &mut Ui,
        ctx: &Context,
        panes: &mut super::layout::Panes,
        split: ui::split::Divider,
    ) {
        let here = self.active().path.clone();
        let line = self.active().line();
        let chosen = panes.dock(ui, split, Margin::ZERO, |ui| {
            ui::outline::panel(
                ui,
                &self.config,
                &self.tools.survey.outline,
                here.as_deref(),
                line,
            )
        });
        match chosen {
            Some(ui::outline::Pick::Close) => self.action(Action::Outline, ctx),
            Some(ui::outline::Pick::Go(index)) => {
                let Heading { path, line, .. } = self.tools.survey.outline[index].clone();
                if self.active().path.as_ref() == Some(&path) || self.open_project_file(path) {
                    let rope = self.active().rope();
                    let position = rope.line_to_char(line.min(rope.len_lines() - 1));
                    self.jump_to(position, ctx);
                }
            }
            None => {}
        }
    }

    /// Asks for the name of the file that will take the selection.
    pub(super) fn ask_extraction(&mut self) {
        let buffer = self.active();
        let range = buffer.selected();
        let Some(folder) = self.extraction_base() else {
            self.notices = Some(self.strings.need_path.clone());
            return;
        };
        if range.is_empty() {
            self.notices = Some(tr("Select the text to move to another file.").into());
            return;
        }
        if self.collaboration.guest() {
            self.notices = Some(tr("Only the host of the session can create files.").into());
            return;
        }
        let format = buffer.format();
        let text = buffer.rope().slice(range.clone()).to_string();
        let titles = crate::format::landmarks(format, &text);
        let title = titles
            .iter()
            .find(|(_, kind, _)| *kind == crate::latex::Landmark::Section);
        let slug: String = title
            .map(|(_, _, title)| crate::symbols::fold(&crate::survey::readable(title)))
            .unwrap_or_default()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .take(5)
            .collect::<Vec<_>>()
            .join("-");
        let slug = if slug.is_empty() { "section" } else { &slug };
        // Beside the others, when there is a folder for them.
        let known = [
            "chapters",
            "sections",
            "capitulos",
            "secoes",
            "tex",
            "parts",
        ];
        let folder = known.iter().find(|name| folder.join(name).is_dir());
        let name = match folder {
            Some(folder) => format!("{folder}/{slug}.{}", format.extension()),
            None => format!("{slug}.{}", format.extension()),
        };
        self.extraction = Some(Extraction {
            range,
            name,
            error: String::new(),
        });
    }

    /// The folder that the name of a new file starts from: that of the main file, as
    /// `\input` does, or that of the open one, as `#include`.
    fn extraction_base(&self) -> Option<PathBuf> {
        let of = match self.active().format() {
            Format::Latex => self.build_path(),
            _ => self.active().path.clone(),
        };
        Some(of?.parent()?.to_owned())
    }

    pub(super) fn extraction_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(extraction) = &mut self.extraction else {
            return;
        };
        let title = "Move selection to a new file";
        let modal = modal_shell(ctx, &self.config, "extract", title, |ui| {
            let help =
                "The selection moves to the file, and a command that includes it takes its place.";
            ui.weak(tr(help));
            ui.add_space(8.);
            let field = ui.add(ui::widgets::field(ui, &mut extraction.name));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if !enter && ctx.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            if !extraction.error.is_empty() {
                let color = crate::theme::palette(&self.config).error;
                ui.colored_label(color, crate::privacy::message(&extraction.error));
            }
            Footer {
                cancel: &self.strings.cancel,
                primary: "Create file",
                ..Default::default()
            }
            .modal_footer(ui, &self.config)
            .map(|choice| choice == Choice::Primary)
            .or(enter.then_some(true))
        });
        match modal
            .inner
            .or_else(|| modal.should_close().then_some(false))
        {
            Some(true) => {
                if let Err(error) = self.extract() {
                    if let Some(extraction) = &mut self.extraction {
                        extraction.error = error;
                    }
                    return;
                }
            }
            Some(false) => {}
            None => return,
        }
        self.extraction = None;
        self.focus_editor = true;
    }

    /// Writes the file first: if that fails, the text stays where it was.
    pub(super) fn extract(&mut self) -> Result<(), String> {
        let (Some(extraction), Some(base)) = (&self.extraction, self.extraction_base()) else {
            return Err(self.strings.need_path.clone());
        };
        let format = self.active().format();
        let extension = format.extension();
        let mut name = extraction.name.trim().replace('\\', "/");
        if Path::new(&name)
            .extension()
            .is_none_or(|own| own != extension)
        {
            name = format!("{name}.{extension}");
        }
        let root = self.project.project_root.clone();
        let root = root
            .filter(|root| base.starts_with(root))
            .unwrap_or(base.clone());
        let inside = relative_to(&base, &root).join(&name);
        let mut parts = Path::new(&name).components();
        if !parts.all(|part| matches!(part, std::path::Component::Normal(_))) {
            return Err(tr("The file has to be inside the project.").into());
        }
        // One folder at a time: a link in the middle must not lead out of the project.
        let mut folder = PathBuf::new();
        for part in inside.parent().into_iter().flat_map(Path::components) {
            folder.push(part);
            let next = confined_path(&root, &folder).map_err(|e| e.to_string())?;
            if !next.is_dir() {
                fs::create_dir(next).map_err(|e| e.to_string())?;
            }
        }
        let path = confined_path(&root, &inside).map_err(|e| e.to_string())?;
        if path.exists() {
            return Err(tr("A file with this name already exists.").into());
        }
        let range = extraction.range.clone();
        let buffer = &mut self.buffers[self.active];
        let newline = buffer.newline();
        let range = range.start.min(buffer.len())..range.end.min(buffer.len());
        let mut text = buffer.rope().slice(range.clone()).to_string();
        if !text.ends_with('\n') {
            text += newline;
        }
        let command = match format {
            Format::Typst => {
                // An included file does not see what this one imported.
                let whole = buffer.rope().to_string();
                let folder = path.parent().unwrap_or(&base);
                text = format!("{}{text}", imports(&whole, &base, folder, newline));
                format!("#include \"{name}\"")
            }
            _ => format!("\\input{{{}}}", name.trim_end_matches(".tex")),
        };
        crate::files::write_data_file(&path, |file| {
            std::io::Write::write_all(file, text.as_bytes())
        })
        .map_err(|e| e.to_string())?;
        let ends_line = buffer.rope().slice(range.clone()).chars().last() == Some('\n');
        let command = if ends_line {
            format!("{command}{newline}")
        } else {
            command
        };
        buffer.replace(range, &command);
        self.reveal_cursor = true;
        if let Err(error) = self.project.refresh() {
            return Err(error.to_string());
        }
        Ok(())
    }
}

/// The `#import` lines of a Typst file, for another file in `to`.
fn imports(text: &str, from: &Path, to: &Path, newline: &str) -> String {
    let lines = text.lines().filter(|line| line.starts_with("#import "));
    let mut out = String::new();
    for line in lines {
        let quoted = line.split('"').nth(1).unwrap_or_default();
        let is_fixed = quoted.is_empty() || quoted.starts_with(['@', '/']);
        let line = if is_fixed {
            line.to_owned()
        } else {
            let moved = relative_to(&from.join(quoted), to);
            line.replace(quoted, &moved.to_string_lossy().replace('\\', "/"))
        };
        out += &format!("{line}{newline}");
    }
    if !out.is_empty() {
        out += newline;
    }
    out
}

#[test]
fn imports_follow_the_text_to_another_folder() {
    let text = "#import \"@preview/cetz:0.3.1\"\n#import \"lib/a.typ\": f\n#let x = 1\n= Ação";
    let moved = imports(text, Path::new("/p"), Path::new("/p/parts"), "\n");
    assert_eq!(
        moved,
        "#import \"@preview/cetz:0.3.1\"\n#import \"../lib/a.typ\": f\n\n"
    );
}
