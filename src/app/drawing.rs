//! A drawing of the document in another program, and back.
//!
//! texterm has no canvas of its own: there are good programs for TikZ (TikZiT, KTikZ,
//! TikzEdt), which the person installs and `programs::drawing` finds. The idea: the drawing at the cursor goes to a file apart and the program opens
//! it; each time it is saved there, it takes the place of the drawing here, as an edit that
//! can be undone. If the drawing changed here meanwhile, nobody loses: the text stays and a
//! notice says so. In: the cursor inside a `tikzpicture`, or a `canvas` of CeTZ. Out: edits.
use super::*;
use crate::{files::watch::FileWatch, i18n::tr, integrations::ai::Excerpt};

const ENVIRONMENTS: [&str; 3] = ["tikzpicture", "tikzcd", "circuitikz"];

pub(super) struct Drawing {
    _folder: tempfile::TempDir,
    file: PathBuf,
    /// What comes before the drawing in the file, so that the program understands it.
    head: String,
    /// The drawing as it is in the document.
    now: Excerpt,
    watch: FileWatch,
}

#[cfg(test)]
impl Drawing {
    pub(super) fn file(&self) -> PathBuf {
        self.file.clone()
    }
}

/// The drawing around a position, in characters.
fn drawing_at(text: &str, at: usize, format: Format) -> Option<std::ops::Range<usize>> {
    let byte = |at: usize| {
        text.char_indices()
            .nth(at)
            .map_or(text.len(), |(byte, _)| byte)
    };
    let at = byte(at);
    let range = match format {
        Format::Latex => crate::latex::enclosing(text, at, &ENVIRONMENTS)?,
        Format::Typst => canvas_at(text, at)?,
        _ => return None,
    };
    let count = |end: usize| text[..end].chars().count();
    Some(count(range.start)..count(range.end))
}

/// `canvas(…)` or `cetz.canvas(…)`, up to the parenthesis that closes it.
fn canvas_at(text: &str, at: usize) -> Option<std::ops::Range<usize>> {
    text.match_indices("canvas(")
        .map(|(open, _)| open)
        .filter(|open| *open <= at)
        .filter_map(|open| {
            let mut depth = 0;
            let end = text[open..].char_indices().find_map(|(i, c)| {
                depth += match c {
                    '(' => 1,
                    ')' => -1,
                    _ => return None,
                };
                (depth == 0).then_some(open + i + 1)
            })?;
            let start = open
                - if text[..open].ends_with("cetz.") {
                    "cetz.".len()
                } else {
                    0
                };
            (at <= end).then_some(start..end)
        })
        .last()
}

impl Texterm {
    pub(super) fn draw_outside(&mut self, ctx: &Context) {
        let buffer = self.active();
        let text = buffer.rope().to_string();
        let format = buffer.format();
        let Some(range) = drawing_at(&text, buffer.cursor, format) else {
            let text = "Place the cursor inside a drawing: a tikzpicture in LaTeX, or a canvas of CeTZ in Typst.";
            self.notices = Some(tr(text).into());
            return;
        };
        let now = Excerpt {
            path: buffer.path.clone().unwrap_or_default(),
            line: buffer.rope().char_to_line(range.start) + 1,
            text: buffer.rope().slice(range).to_string(),
        };
        let (name, head) = match format {
            Format::Typst => {
                let is_import = |line: &&str| line.starts_with("#import") && line.contains("cetz");
                let imports = text.split_inclusive('\n').filter(is_import);
                ("drawing.typ", imports.collect::<String>() + "#")
            }
            _ => ("drawing.tikz", String::new()),
        };
        let program = crate::programs::drawing(&self.config.drawing_program);
        // No editor of TikZ reads CeTZ: without a choice, it is the program of the system.
        let is_system = format == Format::Typst && self.config.drawing_program.trim().is_empty();
        if program.is_none() && !is_system {
            let text = "Drawings open in another program, which does not come with texterm. Install TikZiT, KTikZ or TikzEdt, or paste the path of a program in Settings > LaTeX > Drawings.";
            self.notices = Some(tr(text).into());
            return;
        }
        let open = || -> io::Result<Drawing> {
            let folder = tempfile::Builder::new()
                .prefix("texterm-drawing-")
                .tempdir()?;
            let file = folder.path().join(name);
            fs::write(&file, format!("{head}{}\n", now.text))?;
            let watch = FileWatch::file(&file, ctx.clone()).map_err(io::Error::other)?;
            match program.filter(|_| !is_system) {
                Some(program) if !cfg!(test) => {
                    std::process::Command::new(program).arg(&file).spawn()?;
                }
                Some(_) => {}
                None => crate::desktop::open(&file)?,
            }
            Ok(Drawing {
                _folder: folder,
                file,
                head,
                now,
                watch,
            })
        };
        match open() {
            Ok(drawing) => self.drawing = Some(drawing),
            Err(error) => {
                let text = "No program opened the drawing. Choose one in Settings > LaTeX. {error}";
                self.notices = Some(message(tr(text), "error", &error.to_string()));
            }
        }
    }

    /// Brings what the other program saved.
    pub(super) fn follow_drawing(&mut self) {
        let Some(drawing) = &mut self.drawing else {
            return;
        };
        if !drawing.watch.changed() {
            return;
        }
        let Ok(text) = fs::read_to_string(&drawing.file) else {
            return;
        };
        let text = text.strip_prefix(&drawing.head).unwrap_or(&text);
        // A program may empty the file before it writes.
        if text.trim().is_empty() {
            return;
        }
        let new = drawing.now.corrected(text.trim());
        if new == drawing.now.text {
            return;
        }
        let path = &drawing.now.path;
        let index = self.buffers.iter().position(|b| {
            b.kind == BufferKind::Document && b.path.as_deref().unwrap_or(Path::new("")) == path
        });
        let place = index.and_then(|i| Some((i, drawing.now.find(self.buffers[i].rope())?)));
        let Some((index, range)) = place else {
            let text = "The drawing changed in the document too, so the version of the other program did not enter. Open it again from the document.";
            self.notices = Some(tr(text).into());
            self.drawing = None;
            return;
        };
        self.buffers[index].replace(range, &new);
        drawing.now.text = new;
        self.completion = None;
        self.tabstops = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawing_around_the_cursor() {
        let text = "ação \\begin{tikzpicture}\\draw (0,0);\\end{tikzpicture} fim";
        let find = |text: &str, at: &str, format| {
            let at = text[..text.find(at).unwrap()].chars().count();
            let range = drawing_at(text, at, format)?;
            Some(
                text.chars()
                    .skip(range.start)
                    .take(range.len())
                    .collect::<String>(),
            )
        };
        let found = find(text, "draw", Format::Latex).unwrap();
        assert!(
            found.starts_with("\\begin{tikz") && found.ends_with("picture}"),
            "{found}"
        );
        assert_eq!(find(text, "ação", Format::Latex), None);
        let typst = "Olá 🙂 #cetz.canvas({ circle((0, 0)) }) e #canvas(1) fim";
        assert_eq!(
            find(typst, "circle", Format::Typst).unwrap(),
            "cetz.canvas({ circle((0, 0)) })"
        );
        assert_eq!(find(typst, "1) fim", Format::Typst).unwrap(), "canvas(1)");
        assert_eq!(find(typst, "fim", Format::Typst), None);
        assert_eq!(find("#canvas(", "(", Format::Typst), None);
    }
}
