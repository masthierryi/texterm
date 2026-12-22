//! Starts a project from a template. Those in `data/templates` ship with the
//! app; a `.tex` file or a folder in the user's `templates` folder adds one.
//! The cover of a folder is its `cover.png` or the first page of its PDF.
use super::{Answer, Desk, Panel};
use crate::{
    files::folders::config_dir,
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
    ($($file:literal),* $(,)?) => {
        &[$((
            include_str!(concat!("../../../data/templates/", $file, ".tex")),
            include_bytes!(concat!("../../../data/templates/covers/", $file, ".png")),
        ),)*]
    };
}
/// The first lines are `% name: …` and `% about: …`.
const SHIPPED: &[(&str, &[u8])] = shipped![
    "article", "report", "abnt", "ieee", "beamer", "book", "letter", "resume", "exam", "poster",
    "notes",
];
const REFERENCES: &str = "@book{knuth1984texbook,\n  author    = {Knuth, Donald E.},\n  title     = {The {\\TeX}book},\n  publisher = {Addison-Wesley},\n  address   = {Reading},\n  year      = {1984},\n}\n";

impl Template {
    fn describe(text: &str, file_name: &str, source: Source) -> Self {
        let line = |mark: &str| {
            let found = text.lines().take(4).find_map(|l| l.strip_prefix(mark));
            found.map(|value| value.trim().to_owned())
        };
        Self {
            name: line("% name:").unwrap_or_else(|| file_name.to_owned()),
            about: line("% about:").unwrap_or_default(),
            source,
        }
    }

    pub fn all() -> Vec<Self> {
        let shipped = SHIPPED
            .iter()
            .map(|(text, cover)| Self::describe(text, "", Source::Shipped(text, cover)));
        let mut all: Vec<_> = shipped.collect();
        let entries = std::fs::read_dir(folder());
        for path in entries.into_iter().flatten().flatten().map(|e| e.path()) {
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let main = if path.is_dir() {
                path.join("main.tex")
            } else {
                path.clone()
            };
            let is_tex = main.extension().is_some_and(|e| e == "tex");
            if is_tex && let Ok(text) = std::fs::read_to_string(&main) {
                let source = if path.is_dir() {
                    Source::Folder(path)
                } else {
                    Source::File(path)
                };
                all.push(Self::describe(&text, &name, source));
            }
        }
        all
    }

    /// The picture of the first page. Reading a PDF takes a moment.
    fn cover(&self) -> Option<egui::ColorImage> {
        let picture = |image: image::DynamicImage| {
            let pixels = image.thumbnail(COVER, COVER).to_rgba8();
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
        let main = folder.join("main.tex");
        if main.exists() {
            return Err(std::io::Error::other(tr(
                "This folder already has a main.tex.",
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
                    .skip_while(|l| l.starts_with("% name:") || l.starts_with("% about:"));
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

/// Longest side of a cover, in pixels.
const COVER: u32 = 380;

fn folder() -> PathBuf {
    config_dir().join("templates")
}

pub struct Templates {
    all: Vec<Template>,
    selected: usize,
    /// One for each template; `None` has no picture.
    covers: Vec<Option<egui::TextureHandle>>,
    /// Covers still being read, in order.
    reading: Option<mpsc::Receiver<Option<egui::ColorImage>>>,
    is_folder_open: bool,
}
impl Default for Templates {
    fn default() -> Self {
        Self {
            all: Template::all(),
            selected: 0,
            covers: vec![],
            reading: None,
            is_folder_open: false,
        }
    }
}

impl Templates {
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

    /// A cover and its name. Returns whether it was opened.
    fn tile(&mut self, ui: &mut egui::Ui, config: &crate::config::Config, i: usize) -> bool {
        let p = theme::palette(config);
        let name_height = ui.text_style_height(&egui::TextStyle::Body) + 10.;
        let paper = egui::vec2(132., 172.);
        let size = egui::vec2(paper.x + 16., paper.y + 16. + name_height);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let is_selected = i == self.selected;
        let fill = if is_selected {
            p.accent.gamma_multiply(0.2)
        } else if response.hovered() {
            p.surface
        } else {
            egui::Color32::TRANSPARENT
        };
        let line = if is_selected { p.accent } else { p.border };
        let radius = crate::ui::styles::active(config).button_radius(config);
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect(rect, radius, fill, (1., line), inside);
        let space = egui::Rect::from_min_size(rect.min + egui::vec2(8., 8.), paper);
        match self.covers.get(i) {
            Some(Some(cover)) => {
                let size = cover.size_vec2();
                let size = size * (paper / size).min_elem();
                let page = egui::Rect::from_center_size(space.center(), size);
                let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
                ui.painter()
                    .image(cover.id(), page, whole, egui::Color32::WHITE);
                let outside = egui::StrokeKind::Outside;
                ui.painter().rect_stroke(page, 0., (1., p.border), outside);
            }
            cover => {
                ui.painter().rect(space, 0., p.bg, (1., p.border), inside);
                let text = if cover.is_some() {
                    tr("No preview")
                } else {
                    "…"
                };
                let font = egui::TextStyle::Body.resolve(ui.style());
                let middle = egui::Align2::CENTER_CENTER;
                ui.painter()
                    .text(space.center(), middle, text, font, p.soft);
            }
        }
        let name = tr(&self.all[i].name);
        let mut job = egui::text::LayoutJob::simple_singleline(
            name.into(),
            egui::TextStyle::Body.resolve(ui.style()),
            p.fg,
        );
        job.wrap.max_width = size.x - 8.;
        job.wrap.max_rows = 1;
        let text = ui.painter().layout_job(job);
        let place = egui::pos2(
            rect.center().x - text.size().x * 0.5,
            space.bottom() + 4. + (name_height - text.size().y) * 0.5,
        );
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
            *self = Self {
                is_folder_open: true,
                ..Default::default()
            };
        }
        self.read_covers(ctx);
        let mut create = false;
        let screen = ctx.content_rect().size();
        let width = (screen.x - 60.).min(800.);
        let title = tr("New from template");
        let modal = sized_modal(ctx, &config, "templates", title, width, |ui| {
            egui::ScrollArea::vertical()
                .max_height((screen.y - 230.).clamp(210., 460.))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                        for i in 0..self.all.len() {
                            create |= self.tile(ui, &config, i);
                        }
                    });
                });
            ui.label(tr(&self.all[self.selected].about));
            ui.weak(tr(
                "Yours go in the templates folder: a .tex file, or a folder with main.tex. The cover is cover.png or the first page of main.pdf.",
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
            assert!(text.contains("\\begin{document}") && !text.contains("% name:"));
            assert!(template.create(main.parent().unwrap()).is_err());
        }
    }

    #[test]
    fn every_shipped_template_has_a_cover() {
        for (text, cover) in SHIPPED {
            let template = Template::describe(text, "", Source::Shipped(text, cover));
            let cover = template.cover().unwrap();
            assert!(cover.size.iter().all(|side| *side > 100), "{template:?}");
        }
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().join("ação 🙂");
        std::fs::create_dir(&folder).unwrap();
        let mine = Template::describe("", "Meu", Source::Folder(folder.clone()));
        assert!(mine.cover().is_none());
        image::RgbImage::new(900, 1200)
            .save(folder.join("cover.png"))
            .unwrap();
        assert_eq!(mine.cover().unwrap().size, [285, 380]);
    }

    #[test]
    #[ignore = "Requires LuaLaTeX, abntex2, IEEEtran and beamer"]
    fn shipped_templates_compile() {
        for template in Template::all() {
            let folder = tempfile::tempdir().unwrap();
            template.create(folder.path()).unwrap();
            let done = std::process::Command::new("lualatex")
                .args(["-interaction=nonstopmode", "-halt-on-error", "main.tex"])
                .current_dir(folder.path())
                .output()
                .unwrap();
            let log = String::from_utf8_lossy(&done.stdout);
            let error = log
                .lines()
                .skip_while(|l| !l.starts_with('!'))
                .take(6)
                .collect::<Vec<_>>();
            assert!(done.status.success(), "{}: {error:#?}", template.name);
        }
    }
}
