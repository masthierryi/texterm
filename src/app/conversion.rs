//! The commands that bring a document from another program and take it to one.
//!
//! The work is of `services::convert`, in the background; here are the windows that choose
//! the file, and the report of what did not cross. In: a command. Out: a file, opened when
//! it is of this program, and the report.
use super::*;
use crate::{i18n::tr, integrations::convert};
use std::sync::mpsc::Receiver;

type Done = Result<(PathBuf, Vec<String>), String>;

/// A conversion that has not ended.
pub(super) struct Conversion {
    is_import: bool,
    done: Receiver<Done>,
}

impl Texterm {
    pub(super) fn import_document(&mut self, ctx: &Context) {
        let Some(pandoc) = self.pandoc() else { return };
        let kinds: Vec<_> = convert::SOURCES.iter().map(|(kind, _)| *kind).collect();
        let Some(dialog) = crate::desktop::file_dialog() else {
            return;
        };
        let dialog = dialog.set_title(tr("Import document"));
        let Some(file) = dialog.add_filter(tr("Documents"), &kinds).pick_file() else {
            return;
        };
        // Into the project; without one, beside the original.
        let near = || file.parent().unwrap_or(Path::new(".")).to_owned();
        let folder = self.project.project_root.clone().unwrap_or_else(near);
        let format = match self.active().format() {
            Format::Plain => Format::untitled(),
            format => format,
        };
        let work = move || convert::import(&pandoc, &file, &folder, format);
        self.convert(ctx, true, work);
    }

    pub(super) fn export_document(&mut self, ctx: &Context) {
        let Some(pandoc) = self.pandoc() else { return };
        let main = self.build_path().or_else(|| self.active().path.clone());
        let Some(main) = main.filter(|_| self.save_all()) else {
            self.notices = Some(self.strings.need_path.clone());
            return;
        };
        let name = main.file_stem().unwrap_or_default().to_string_lossy();
        let Some(dialog) = crate::desktop::file_dialog() else {
            return;
        };
        let dialog = dialog
            .set_title(tr("Export document"))
            .set_file_name(format!("{name}.docx"));
        let names = [
            "Word",
            "OpenDocument",
            "HTML",
            "EPUB",
            "PowerPoint",
            "RTF",
            "LaTeX",
            "Typst",
            "Markdown",
            "Text",
        ];
        let kinds = convert::TARGETS.iter().zip(names);
        let dialog = kinds.fold(dialog, |dialog, ((kind, _), name)| {
            dialog.add_filter(tr(name), &[kind])
        });
        let Some(mut out) = dialog.save_file() else {
            return;
        };
        if out.extension().is_none() {
            out.set_extension("docx");
        }
        if out == main {
            self.notices = Some(tr("The document cannot be exported over itself.").into());
            return;
        }
        let near = || main.parent().unwrap_or(Path::new(".")).to_owned();
        let root = self.project.project_root.clone().unwrap_or_else(near);
        let work = move || {
            let losses = convert::export(&pandoc, &main, &root, &out, draw_figure)?;
            Ok((out, losses))
        };
        self.convert(ctx, false, work);
    }

    fn pandoc(&mut self) -> Option<PathBuf> {
        if self.conversion.is_some() {
            return None;
        }
        let pandoc = crate::programs::find("pandoc", &self.config.pandoc_program);
        if pandoc.is_none() {
            let text = "Pandoc converts documents and was not found. Install it from pandoc.org, or set its place in Settings.";
            self.notices = Some(tr(text).into());
        }
        pandoc
    }

    pub(super) fn convert(
        &mut self,
        ctx: &Context,
        is_import: bool,
        work: impl FnOnce() -> Done + Send + 'static,
    ) {
        self.build_status = Some(tr("Converting the document…").into());
        let done = crate::integrations::background(ctx, work);
        self.conversion = Some(Conversion { is_import, done });
    }

    /// Shows the report when a conversion ends.
    pub(super) fn poll_conversion(&mut self) {
        let answer = self
            .conversion
            .as_ref()
            .map(|c| (c.is_import, c.done.try_recv()));
        let Some((is_import, Ok(done))) = answer else {
            return;
        };
        self.conversion = None;
        self.build_status = None;
        let (file, losses) = match done {
            Ok(done) => done,
            Err(reason) => {
                self.notices = Some(crate::i18n::tr_message(&reason));
                return;
            }
        };
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let mut report = message(tr("{file} is ready."), "file", &name);
        if !losses.is_empty() {
            report += &format!(
                "\n\n{}",
                tr("Check these parts, which did not cross whole:")
            );
            for loss in &losses {
                report += &format!("\n• {}", crate::i18n::tr_message(loss));
            }
        }
        if is_import {
            let _ = self.project.refresh();
            self.open_project_file(file);
        }
        self.notices = Some(report);
    }
}

/// The first page of a PDF figure as a picture that Word shows, 1600 pixels wide.
fn draw_figure(pdf: &Path, png: &Path) -> bool {
    let draw = || {
        let document = crate::pdf_viewer::load(pdf).ok()?;
        let page = crate::pdf_viewer::render(&document, 0, 1600, None).ok()?;
        let [width, height] = page.size.map(|side| side as u32);
        let pixels = page
            .pixels
            .iter()
            .flat_map(|pixel| pixel.to_srgba_unmultiplied());
        image::RgbaImage::from_raw(width, height, pixels.collect())?
            .save(png)
            .ok()
    };
    draw().is_some()
}
