//! Starts a project from a template. Those in `data/templates` ship with the
//! app; a document or a folder in the user's `templates` folder adds one.
//! The cover of a folder is its `cover.png` or the first page of its PDF.
use super::{Answer, Desk, Panel};
use crate::{
    config::Config,
    files::folders::config_dir,
    format::Format,
    i18n::tr,
    theme,
    ui::{dialogs::*, widgets},
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

#[derive(Clone, Debug)]
pub struct Template {
    pub name: String,
    pub about: String,
    pub format: Format,
    source: Source,
}
#[derive(Clone, Debug)]
enum Source {
    /// The text and the picture of its first page.
    Shipped(&'static str, &'static [u8]),
    File(PathBuf),
    Folder(PathBuf),
}

macro_rules! shipped {
    ($($format:ident $extension:literal: $($file:literal),*;)*) => {
        &[$($((
            Format::$format,
            include_str!(concat!("../../../data/templates/", $file, ".", $extension)),
            include_bytes!(concat!("../../../data/templates/covers/", $file, ".png")),
        ),)*)*]
    };
}
/// The first lines are comments with `name: …` and `about: …`.
const SHIPPED: &[(Format, &str, &[u8])] = shipped![
    Latex "tex": "article", "report", "abnt", "ieee", "beamer", "book", "letter", "resume",
        "exam", "poster", "notes";
    Typst "typ": "typst_article", "typst_thesis", "typst_slides", "typst_notes";
    Markdown "md": "markdown_article", "markdown_report", "markdown_notes";
];
const REFERENCES: &str = "@book{knuth1984texbook,\n  author    = {Knuth, Donald E.},\n  title     = {The {\\TeX}book},\n  publisher = {Addison-Wesley},\n  address   = {Reading},\n  year      = {1984},\n}\n";

/// The value of `% name: value`, in the comments of any format.
fn described<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let line = line.trim_start_matches(['%', '/', '<', '!', '-', ' ']);
    let value = line.strip_prefix(name)?.strip_prefix(':')?;
    Some(value.trim_end_matches("-->").trim())
}

impl Template {
    fn describe(format: Format, text: &str, file_name: &str, source: Source) -> Self {
        let line = |name: &str| text.lines().take(4).find_map(|line| described(line, name));
        Self {
            name: line("name").unwrap_or(file_name).to_owned(),
            about: line("about").unwrap_or_default().to_owned(),
            format,
            source,
        }
    }

    pub fn all() -> Vec<Self> {
        let shipped = SHIPPED.iter().map(|(format, text, cover)| {
            Self::describe(*format, text, "", Source::Shipped(text, cover))
        });
        let mut all: Vec<_> = shipped.filter(|t| t.main_name().is_some()).collect();
        let entries = std::fs::read_dir(folder());
        for path in entries.into_iter().flatten().flatten().map(|e| e.path()) {
            let name = path.file_stem().unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            let main = if path.is_dir() {
                crate::project::source_of(&path.join("main.pdf"))
            } else {
                path.clone()
            };
            if crate::project::compiles(&main)
                && let Ok(text) = std::fs::read_to_string(&main)
            {
                let source = if path.is_dir() {
                    Source::Folder(path)
                } else {
                    Source::File(path)
                };
                all.push(Self::describe(Format::of(&main), &text, &name, source));
            }
        }
        all
    }

    /// `main.tex`, or `None` when the module of the format is off.
    fn main_name(&self) -> Option<PathBuf> {
        let name = Path::new("main").with_extension(self.format.extension());
        (Format::of(&name) == self.format).then_some(name)
    }

    /// The picture of the first page. Reading a PDF takes a moment.
    fn cover(&self) -> Option<egui::ColorImage> {
        let picture = |image: image::DynamicImage| {
            let height = COVER * image.height() / image.width().max(1);
            let image = match image.width() > COVER {
                true => image.thumbnail(COVER, height.max(1)),
                false => image,
            };
            let pixels = image.to_rgba8();
            let size = [pixels.width() as usize, pixels.height() as usize];
            egui::ColorImage::from_rgba_unmultiplied(size, &pixels)
        };
        let (folder, name) = match &self.source {
            Source::Shipped(_, cover) => {
                return image::load_from_memory(cover).ok().map(picture);
            }
            Source::Folder(folder) => (folder.as_path(), "main".into()),
            Source::File(file) => (file.parent()?, file.file_stem()?.to_owned()),
        };
        for cover in [Path::new("cover"), Path::new(&name)] {
            for extension in ["png", "jpg", "jpeg"] {
                let file = folder.join(cover).with_extension(extension);
                if let Ok(image) = image::open(file) {
                    return Some(picture(image));
                }
            }
        }
        let pdf = crate::pdf_viewer::load(&folder.join(name).with_extension("pdf")).ok()?;
        let mut page = crate::pdf_viewer::render(&pdf, 0, COVER as i32, None).ok()?;
        for pixel in &mut page.pixels {
            *pixel = egui::Color32::WHITE.blend(*pixel);
        }
        Some(page)
    }

    /// Writes the project into an empty or new folder and returns its main file.
    pub fn create(&self, folder: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(folder)?;
        let main = folder.join("main").with_extension(self.format.extension());
        if main.exists() {
            let name = main.file_name().unwrap_or_default().to_string_lossy();
            let text = tr("This folder already has a {file}.");
            return Err(std::io::Error::other(crate::i18n::message(
                text, "file", &name,
            )));
        }
        match &self.source {
            // The cover and the compiled document belong to the template.
            Source::Folder(from) => copy_folder(from, folder, &["cover.png", "main.pdf"])?,
            Source::File(from) => {
                std::fs::copy(from, &main)?;
            }
            Source::Shipped(text, _) => {
                let body = text
                    .lines()
                    .skip_while(|l| ["name", "about"].iter().any(|n| described(l, n).is_some()));
                let body: String = body.map(|l| format!("{l}\n")).collect();
                if body.contains("references") && !folder.join("references.bib").exists() {
                    std::fs::write(folder.join("references.bib"), REFERENCES)?;
                }
                std::fs::write(&main, body)?;
            }
        }
        Ok(main)
    }
}

fn copy_folder(from: &Path, to: &Path, skipped: &[&str]) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if skipped.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir_all(&target)?;
            copy_folder(&entry.path(), &target, &[])?;
        } else if !target.exists() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Width of a cover, in pixels.
const COVER: u32 = 560;

fn folder() -> PathBuf {
    config_dir().join("templates")
}

pub struct Templates {
    all: Vec<Template>,
    /// Only the templates of this format.
    shown: Option<Format>,
    selected: usize,
    /// One for each template; `None` has no picture.
    covers: Vec<Option<egui::TextureHandle>>,
    /// Covers still being read, in order.
    reading: Option<mpsc::Receiver<Option<egui::ColorImage>>>,
    is_folder_open: bool,
}

/// Tiles in each row of the gallery, and the space between them.
const COLUMNS: usize = 3;
const GAP: f32 = 12.;

impl Templates {
    /// Begins with the templates of the open document's format.
    pub fn new(format: Format) -> Self {
        let mut templates = Self {
            all: Template::all(),
            shown: None,
            selected: 0,
            covers: vec![],
            reading: None,
            is_folder_open: false,
        };
        if matches!(format, Format::Typst | Format::Markdown) {
            templates.filter(Some(format));
        }
        templates
    }

    fn is_shown(&self, i: usize) -> bool {
        self.shown.is_none_or(|format| self.all[i].format == format)
    }

    fn filter(&mut self, shown: Option<Format>) {
        self.shown = shown;
        if !self.is_shown(self.selected) {
            let first = (0..self.all.len()).find(|i| self.is_shown(*i));
            self.selected = first.unwrap_or(0);
        }
    }

    fn read_covers(&mut self, ctx: &egui::Context) {
        if self.reading.is_none() {
            let (send, reading) = mpsc::channel();
            let (all, ctx) = (self.all.clone(), ctx.clone());
            std::thread::spawn(move || {
                for template in all {
                    if send.send(template.cover()).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
            self.reading = Some(reading);
        }
        let ready = self.reading.iter().flat_map(|reading| reading.try_iter());
        for cover in ready.collect::<Vec<_>>() {
            let name = format!("template {}", self.covers.len());
            let options = egui::TextureOptions::LINEAR.with_mipmap_mode(None);
            self.covers
                .push(cover.map(|cover| ctx.load_texture(name, cover, options)));
        }
    }

    /// The top of the first page, large enough to read, with the name and the
    /// format under it. Returns whether it was opened.
    fn tile(&mut self, ui: &mut egui::Ui, config: &Config, i: usize, width: f32) -> bool {
        let p = theme::palette(config);
        let line_height = ui.text_style_height(&egui::TextStyle::Body);
        let name_height = line_height + 14.;
        let paper = egui::vec2(width, (width * 0.82).round());
        let size = egui::vec2(width, paper.y + name_height);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let is_selected = i == self.selected;
        let is_hot = response.hovered() || response.has_focus();
        let radius = crate::ui::styles::active(config).button_radius(config);
        let fill = if is_selected || is_hot {
            p.surface
        } else {
            p.panel
        };
        ui.painter().rect_filled(rect, radius, fill);
        let space = egui::Rect::from_min_size(rect.min, paper);
        let painter = ui.painter().with_clip_rect(space.intersect(ui.clip_rect()));
        match self.covers.get(i) {
            Some(Some(cover)) => {
                painter.rect_filled(space, 0., p.bg.to_opaque().lerp_to_gamma(p.fg, 0.12));
                // A page goes to the edge of the tile. A slide shows whole.
                let size = cover.size_vec2();
                let page = size * ((space.width() - 28.) / size.x);
                let top = ((space.height() - page.y) * 0.5).max(14.);
                let corner = egui::pos2(space.left() + 14., space.top() + top);
                let page = egui::Rect::from_min_size(corner, page);
                let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
                painter.image(cover.id(), page, whole, egui::Color32::WHITE);
            }
            cover => {
                painter.rect_filled(space, 0., p.bg);
                let text = if cover.is_some() {
                    tr("No preview")
                } else {
                    "…"
                };
                let font = egui::TextStyle::Body.resolve(ui.style());
                let middle = egui::Align2::CENTER_CENTER;
                painter.text(space.center(), middle, text, font, p.soft);
            }
        }
        let line = if is_selected {
            (2., p.accent)
        } else if is_hot {
            (1., p.soft)
        } else {
            (1., p.border)
        };
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(rect, radius, line, inside);
        let small = egui::TextStyle::Small.resolve(ui.style());
        let middle = rect.bottom() - name_height * 0.5;
        let format = ui.painter().text(
            egui::pos2(rect.right() - 10., middle),
            egui::Align2::RIGHT_CENTER,
            self.all[i].format.name(),
            small,
            p.soft,
        );
        let name = tr(&self.all[i].name);
        let font = egui::TextStyle::Body.resolve(ui.style());
        let mut job = egui::text::LayoutJob::simple_singleline(name.into(), font, p.fg);
        job.wrap.max_width = format.left() - rect.left() - 18.;
        job.wrap.max_rows = 1;
        let text = ui.painter().layout_job(job);
        let place = egui::pos2(rect.left() + 10., middle - text.size().y * 0.5);
        ui.painter().galley(place, text, p.fg);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
        if response.clicked() {
            self.selected = i;
        }
        response.double_clicked()
    }
}

impl Panel for Templates {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        let config = desk.config.clone();
        // Back from the folder: there may be new ones.
        let is_back = ctx.input(|i| i.events.contains(&egui::Event::WindowFocused(true)));
        if self.is_folder_open && is_back {
            let shown = self.shown;
            *self = Self::new(Format::Latex);
            self.is_folder_open = true;
            self.filter(shown);
        }
        self.read_covers(ctx);
        let mut create = false;
        let screen = ctx.content_rect().size();
        let width = (screen.x - 60.).min(1080.);
        let title = tr("New from template");
        let modal = sized_modal(ctx, &config, "templates", title, width, |ui| {
            ui.horizontal_wrapped(|ui| {
                let formats = [Format::Latex, Format::Typst, Format::Markdown];
                let has_any = |format| self.all.iter().any(|t| t.format == format);
                let known = formats
                    .into_iter()
                    .filter(|format| has_any(*format))
                    .map(Some);
                for shown in std::iter::once(None).chain(known.collect::<Vec<_>>()) {
                    let name = shown.map_or(tr("All"), Format::name);
                    if widgets::choice_button(ui, &config, name, self.shown == shown).clicked() {
                        self.filter(shown);
                    }
                }
            });
            egui::ScrollArea::vertical()
                .id_salt(("templates", self.shown))
                .max_height((screen.y - 250.).max(210.))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                    // Room for the scroll bar.
                    let free = ui.available_width() - 14.;
                    let columns = if free < 480. { 2 } else { COLUMNS };
                    let width = (free - GAP * (columns - 1) as f32) / columns as f32;
                    let shown: Vec<_> = (0..self.all.len()).filter(|i| self.is_shown(*i)).collect();
                    for row in shown.chunks(columns) {
                        ui.horizontal(|ui| {
                            for &i in row {
                                create |= self.tile(ui, &config, i, width.floor());
                            }
                        });
                    }
                });
            ui.label(tr(&self.all[self.selected].about));
            ui.weak(tr(
                "Yours go in the templates folder: a .tex, .typ or .md file, or a folder with a main file. The cover is cover.png or the first page of main.pdf.",
            ));
            if widgets::tool_text(ui, &config, "Open the templates folder").clicked() {
                let folder = folder();
                self.is_folder_open = std::fs::create_dir_all(&folder).is_ok()
                    && crate::desktop::open(&folder).is_ok();
            }
            Footer {
                primary: "Choose a folder…",
                cancel: &desk.strings.cancel,
                ..Default::default()
            }
            .modal_footer(ui, &config)
        });
        match modal.inner {
            Some(Choice::Primary) => create = true,
            Some(_) => return Some(Answer::Close),
            None => {}
        }
        if create {
            return Some(Answer::Create(self.all[self.selected].clone()));
        }
        modal.should_close().then_some(Answer::Close)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_templates_are_described_and_written_once() {
        for template in Template::all() {
            assert!(
                !template.name.is_empty() && !template.about.is_empty(),
                "{template:?}"
            );
            let folder = tempfile::tempdir().unwrap();
            let main = template.create(&folder.path().join("ação 😀")).unwrap();
            let text = std::fs::read_to_string(&main).unwrap();
            let start = match template.format {
                Format::Latex => "\\documentclass",
                Format::Typst => "#",
                _ if template.name == "Notes" => "# ",
                _ => "---\n",
            };
            assert!(
                text.trim_start_matches("%!TeX program = lualatex\n")
                    .starts_with(start),
                "{text}"
            );
            assert_eq!(Format::of(&main), template.format);
            assert_eq!(
                text.contains("knuth1984"),
                main.with_file_name("references.bib").is_file()
            );
            assert!(template.create(main.parent().unwrap()).is_err());
        }
    }

    #[test]
    fn every_shipped_template_has_a_cover() {
        for (format, text, cover) in SHIPPED {
            let template = Template::describe(*format, text, "", Source::Shipped(text, cover));
            let cover = template.cover().unwrap();
            assert_eq!(cover.size[0], COVER as usize, "{template:?}");
        }
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().join("ação 🙂");
        std::fs::create_dir(&folder).unwrap();
        let source = Source::Folder(folder.clone());
        let mine = Template::describe(Format::Typst, "// name: Meu -> 1", "", source);
        assert_eq!(mine.name, "Meu -> 1");
        assert!(mine.cover().is_none());
        image::RgbImage::new(1120, 1500)
            .save(folder.join("cover.png"))
            .unwrap();
        assert_eq!(mine.cover().unwrap().size, [560, 750]);
    }

    /// With TEXTERM_COVERS, writes the pictures of `data/templates/covers`.
    #[test]
    #[ignore = "Requires LuaLaTeX, abntex2, IEEEtran, beamer, Typst and Pandoc"]
    fn shipped_templates_compile() {
        for (i, template) in Template::all().iter().enumerate() {
            let folder = tempfile::tempdir().unwrap();
            let main = template.create(folder.path()).unwrap();
            let program = match template.format {
                Format::Latex => "lualatex",
                Format::Typst => "typst",
                _ => "pandoc",
            };
            let arguments: &[&str] = match template.format {
                Format::Latex => &["-interaction=nonstopmode", "-halt-on-error"],
                Format::Typst => &["compile"],
                _ => &[
                    "--standalone",
                    "--citeproc",
                    "--pdf-engine=lualatex",
                    "-o",
                    "main.pdf",
                ],
            };
            let done = std::process::Command::new(program)
                .args(arguments)
                .arg(main.file_name().unwrap())
                .current_dir(folder.path())
                .output()
                .unwrap();
            let log = String::from_utf8_lossy(&done.stdout) + String::from_utf8_lossy(&done.stderr);
            let lines = log
                .lines()
                .skip_while(|l| program == "lualatex" && !l.starts_with('!'));
            let error: Vec<_> = lines.take(6).collect();
            assert!(done.status.success(), "{}: {error:#?}", template.name);
            if program != "lualatex" {
                assert!(error.is_empty(), "{}: {error:#?}", template.name);
            }
            if let Some(covers) = std::env::var_os("TEXTERM_COVERS") {
                let pdf = Path::new(&covers).join(format!("{i:02}.pdf"));
                std::fs::copy(main.with_extension("pdf"), pdf).unwrap();
            }
        }
    }
}
