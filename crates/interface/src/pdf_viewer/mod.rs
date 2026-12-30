//! The PDF reader.
//!
//! The idea: drawing the page is slow and the screen does not wait. One thread owns
//! PDFium (which does not accept two) and receives requests; the screen shows what
//! already arrived, stretched if needed, and changes to the sharp version when it comes.
//! The page in sight goes first, and its neighbors are prepared ahead.
//!
//! In: a file and what the person does in it. Out: `ViewerEvent`, such as the jump to the
//! code. On compiling again, the page and the scrolling stay where they were.
use crate::{
    config::Config,
    i18n::{Strings, message},
    keybinds::{Bindings, PdfAction},
};
use egui::{Color32, Context, Id, Rect, Sense, Ui, Vec2, pos2, vec2};
use pdfium_render::prelude::*;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

fn pdfium_paths(
    override_path: Option<PathBuf>,
    executable: Option<&Path>,
) -> impl Iterator<Item = PathBuf> {
    let configured = override_path
        .filter(|path| !path.as_os_str().is_empty())
        .map(|path| {
            if path.is_dir() {
                Pdfium::pdfium_platform_library_name_at_path(&path)
            } else {
                path
            }
        });
    let bundled = executable
        .and_then(Path::parent)
        .map(Pdfium::pdfium_platform_library_name_at_path);
    configured.into_iter().chain(bundled)
}

#[test]
fn pdfium_search_prefers_override_then_native_sibling() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("ç ã é 🦀");
    let exe = Path::new("bin/texterm");
    let name = Pdfium::pdfium_platform_library_name();
    let sibling = Path::new("bin").join(&name);
    assert_eq!(
        pdfium_paths(Some(file.clone()), Some(exe)).collect::<Vec<_>>(),
        [file, sibling.clone()]
    );
    assert_eq!(
        pdfium_paths(Some(directory.path().into()), None).next(),
        Some(directory.path().join(name))
    );
    assert_eq!(
        pdfium_paths(Some(PathBuf::new()), Some(exe)).next(),
        Some(sibling)
    );
    assert_eq!(pdfium_paths(None, None).next(), None);
}

fn pdfium() -> Result<&'static Pdfium, String> {
    static PDFIUM: std::sync::OnceLock<Result<Pdfium, String>> = std::sync::OnceLock::new();
    PDFIUM
        .get_or_init(|| {
            let configured = std::env::var_os("TEXTERM_PDFIUM_PATH").map(PathBuf::from);
            let executable = std::env::current_exe().ok();
            for path in pdfium_paths(configured, executable.as_deref()) {
                if let Ok(bindings) = Pdfium::bind_to_library(path) {
                    return Ok(Pdfium::new(bindings));
                }
            }
            Pdfium::bind_to_system_library().map(Pdfium::new).map_err(|e| {
                let name = Pdfium::pdfium_platform_library_name();
                format!("Could not load PDFium ({}). Set TEXTERM_PDFIUM_PATH to a compatible library, place it beside the executable, or install it system-wide. Restart texterm after installing. System loader: {e}", name.to_string_lossy())
            })
        })
        .as_ref()
        .map_err(Clone::clone)
}

use crate::workspace::{Fit, Position};

use crate::compiler::{alignment::PrintedWord, synctex::Destination};
use crate::files::watch::FileWatch;
use crate::format::Format;
use crate::i18n::tr;
use std::{sync::Arc, time::Duration};
pub enum ViewerEvent {
    Action(PdfAction),
    Reload,
    External,
    Inverse(Destination),
    /// To a window of its own, or back beside the text.
    Window,
}
type FileVersion = (std::time::SystemTime, u64);

fn file_version(path: &Path) -> Option<FileVersion> {
    let file = path.metadata().ok()?;
    Some((file.modified().ok()?, file.len()))
}

#[derive(Default)]
pub struct PdfView {
    press: Option<selection::Press>,
    menu: Option<egui::Pos2>,
    image: Option<egui::TextureHandle>,
    next_check: Option<std::time::Instant>,
    /// Who tells that the file changed, of which file and for which window.
    watch: Option<(PathBuf, egui::ViewportId, FileWatch)>,
    missing: bool,
    /// The version of the file on the screen, and the one of a newer one still being
    /// written.
    shown: Option<FileVersion>,
    writing: Option<FileVersion>,
    inverse: Option<Destination>,
    jump: Option<Destination>,
    pub sync_message: Option<String>,
    pulse: Option<(usize, Rect, f64)>,
    source: Option<PathBuf>,
    document: Option<RasterWorker>,
    sizes: Vec<Vec2>,
    offsets: Vec<f32>,
    page_extent: Vec2,
    pub position: Position,
    textures: HashMap<usize, (i32, egui::TextureHandle)>,
    // Keeps the last painted frame, without depending on what leaves the cache or is read
    // again.
    displayed: Vec<(Rect, egui::TextureHandle, usize)>,
    text: HashMap<usize, Vec<Glyph>>,
    /// The words of the pages already read, kept for the jumps until the next
    /// compilation.
    printed: HashMap<usize, Arc<[PrintedWord]>>,
    awaited: std::collections::HashSet<usize>,
    links: HashMap<usize, Vec<selection::Link>>,
    /// The clicked link and when to follow it.
    pressed_link: Option<(selection::LinkTarget, f64)>,
    /// Where the internal links were followed from.
    left: Vec<Position>,
    selection: Option<(TextPoint, TextPoint)>,
    colors: Colors,
    invert: bool,
    error: Option<String>,
    pub host_status: Option<String>,
    /// What the PDF is called in the project, for the line of the terminal style.
    pub name: String,
    motion: f32,
    /// The space of the scroll bar, and where its handle was grabbed.
    bar: Option<Rect>,
    grab: f32,
    /// The space around the sheets.
    air: f32,
    /// The number typed in the place of the page counter.
    page_field: Option<String>,
    raster_due: Option<std::time::Instant>,
    pub sequence: Option<f64>,
    /// Something outside `show` gave it something new to draw.
    pub changed: bool,
}

type Colors = Option<([u8; 4], [u8; 4])>;
const MAX_EDGE: i32 = 8192;
const MIPIXELS: usize = 1024 * 1024;
const VISIBLE_PIXELS: usize = 24 * MIPIXELS;

// Fit both texture axes and the RGBA budget, including a rounded-up final scanline.
fn raster_width(size: Vec2, requested: i32, edge: i32, pixels: usize) -> i32 {
    let aspect = f64::from(size.x) / f64::from(size.y);
    let limit = (pixels as f64 * aspect).sqrt().min(edge as f64 * aspect) as i32;
    let width = requested.clamp(1, limit.clamp(1, edge));
    let height = (width as f64 / aspect).ceil();
    width.min((pixels as f64 / height) as i32).max(1)
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RasterRequest {
    index: usize,
    width: i32,
    colors: Colors,
    invert: bool,
}
#[cfg(test)]
mod accuracy;
mod paper;
mod selection;
#[cfg(any(test, feature = "testing"))]
pub use selection::read_words;
use selection::{Glyph, TextPoint};

fn window_id() -> egui::Id {
    egui::Id::new("pdf window")
}
/// The window of the viewer, when it is not beside the text.
pub fn set_apart(ctx: &Context, window: Option<egui::ViewportId>) {
    ctx.data_mut(|data| data.insert_temp(window_id(), window));
}
/// Asks for a new frame of the window that shows the PDF, from any thread.
fn repaint(ctx: &Context) {
    let window: Option<egui::ViewportId> = ctx.data(|data| data.get_temp(window_id())).flatten();
    ctx.request_repaint_of(window.unwrap_or(egui::ViewportId::ROOT));
}

enum Request {
    /// The image of a page, with its text when `true`.
    Page(RasterRequest, bool),
    Text(usize),
}
/// What was read from a page: the letters, to select and follow links, or only the words,
/// for the jumps.
enum Extracted {
    Text(usize, selection::PageText),
    Words(usize, Arc<[PrintedWord]>),
}
struct RasterWorker {
    send: std::sync::mpsc::Sender<Request>,
    text: std::sync::mpsc::Receiver<Extracted>,
    receive: std::sync::mpsc::Receiver<(RasterRequest, Result<egui::ColorImage, String>)>,
    busy: bool,
    failed: HashMap<RasterRequest, String>,
}
impl RasterWorker {
    /// `reads_ahead`: a document without a map looks for the word on any page, so the
    /// words of all of them are read while nothing is asked.
    fn new(doc: PdfDocument<'static>, ctx: Context, reads_ahead: bool) -> Self {
        let (send, requests) = std::sync::mpsc::channel::<Request>();
        let (extracted, text) = std::sync::mpsc::channel();
        let (results, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let send_text = |index| {
                let text = selection::extract(&doc, index).unwrap_or_default();
                let is_sent = extracted.send(Extracted::Text(index, text)).is_ok();
                // A jump of the editor may be waiting for it.
                ctx.request_repaint();
                repaint(&ctx);
                is_sent
            };
            let mut ahead = 0..if reads_ahead {
                doc.pages().len() as usize
            } else {
                0
            };
            loop {
                use std::sync::mpsc::TryRecvError::{Disconnected, Empty};
                let request = match requests.try_recv() {
                    Ok(request) => request,
                    Err(Disconnected) => break,
                    Err(Empty) => match ahead.next() {
                        Some(page) => {
                            let words = selection::read_words(&doc, page);
                            let _ = extracted.send(Extracted::Words(page, words));
                            continue;
                        }
                        None => match requests.recv() {
                            Ok(request) => request,
                            Err(_) => break,
                        },
                    },
                };
                let (request, need_text) = match request {
                    Request::Page(request, need_text) => (request, need_text),
                    Request::Text(index) => {
                        send_text(index);
                        continue;
                    }
                };
                let image = render(&doc, request.index, request.width, request.colors)
                    .map(|mut image| {
                        if request.invert {
                            for pixel in &mut image.pixels {
                                *pixel = inverted(*pixel);
                            }
                        }
                        image
                    })
                    .map_err(|e| e.to_string());
                if results.send((request, image)).is_err() {
                    break;
                }
                repaint(&ctx);
                if need_text && !send_text(request.index) {
                    break;
                }
            }
        });
        Self {
            text,
            send,
            receive,
            busy: false,
            failed: HashMap::new(),
        }
    }
}
fn page_paper(c: &Config, theme: Color32) -> [u8; 4] {
    if !c.pdf_recolor_enabled {
        [255; 4]
    } else if c.pdf_bg_match_theme {
        theme.to_srgba_unmultiplied()
    } else {
        c.pdf_bg_color
    }
}
#[test]
fn original_page_ignores_theme() {
    let c = Config {
        pdf_recolor_enabled: false,
        pdf_fg_match_theme: true,
        pdf_bg_match_theme: true,
        ..Default::default()
    };
    assert_eq!(page_paper(&c, Color32::BLACK), [255; 4]);
}
/// PDFium already starts transparent. Only the paper and the desk receive the opacity of
/// the window.
fn surface(c: &Config, color: Color32) -> Color32 {
    if !c.pdf_transparency {
        color.to_opaque()
    } else if !c.pdf_match_interface_opacity {
        color.gamma_multiply(c.pdf_opacity)
    } else {
        color.gamma_multiply(c.window_opacity)
    }
}
const INK_TINT: Color32 = Color32::WHITE;

fn paper_surface(c: &Config, page: Color32) -> Color32 {
    if c.pdf_recolor_enabled || c.pdf_invert_colors {
        surface(c, page)
    } else {
        Color32::WHITE
    }
}

#[test]
fn original_paper_is_opaque_only_when_both_transforms_are_off() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        for (recolor, invert, expected) in [
            (false, false, Color32::WHITE),
            (false, true, Color32::BLACK),
            (true, false, Color32::from_rgb(20, 40, 60)),
            (true, true, Color32::from_rgb(235, 215, 195)),
        ] {
            let c = Config {
                ui_style: style.into(),
                pdf_transparency: true,
                pdf_recolor_enabled: recolor,
                pdf_invert_colors: invert,
                pdf_bg_match_theme: true,
                pdf_match_interface_opacity: true,
                window_opacity: 0.4,
                ..Default::default()
            };
            let [r, g, b, _] = page_paper(&c, Color32::from_rgb(20, 40, 60));
            let page = Color32::from_rgb(r, g, b);
            let page = if invert { inverted(page) } else { page };
            assert_eq!(
                paper_surface(&c, page),
                expected.gamma_multiply(if recolor || invert { 0.4 } else { 1. })
            );
        }
    }
}
#[test]
fn matched_pane_layers_preserve_ink() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let c = Config {
            ui_style: style.into(),
            pdf_match_interface_opacity: true,
            window_opacity: 0.42,
            ..Default::default()
        };
        let p = crate::theme::palette(&c);
        assert_eq!(surface(&c, p.bg), p.bg.gamma_multiply(c.window_opacity));
        assert_eq!(INK_TINT.a(), 255);
        let mut custom = c.clone();
        custom.pdf_match_interface_opacity = false;
        custom.pdf_opacity = 0.2;
        assert_eq!(surface(&custom, Color32::WHITE).a(), 51);
        custom.pdf_transparency = false;
        assert_eq!(surface(&custom, Color32::WHITE).a(), 255);
        assert_eq!(
            duotone(&[0, 0, 0, 255, 0, 0, 0, 127], [12, 45, 60, 255], [255; 4])
                .iter()
                .map(|p| p.a())
                .collect::<Vec<_>>(),
            [255, 127]
        );
    }
}
fn inverted(color: Color32) -> Color32 {
    let [r, g, b, a] = color.to_array();
    Color32::from_rgba_premultiplied(
        a.saturating_sub(r),
        a.saturating_sub(g),
        a.saturating_sub(b),
        a,
    )
}

fn duotone(pixels: &[u8], fg: [u8; 4], bg: [u8; 4]) -> Vec<Color32> {
    // Computes the color ramp and multiplies by the transparency only once for each tone.
    let ramp: [Color32; 256] = std::array::from_fn(|light| {
        let [r, g, b, a] = std::array::from_fn(|i| {
            ((fg[i] as usize * (255 - light) + bg[i] as usize * light + 127) / 255) as u8
        });
        Color32::from_rgba_unmultiplied(r, g, b, a)
    });
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let light = (54 * p[0] as usize + 183 * p[1] as usize + 19 * p[2] as usize + 128) >> 8;
            ramp[light].gamma_multiply(p[3] as f32 / 255.)
        })
        .collect()
}

pub fn render(
    document: &PdfDocument<'_>,
    index: usize,
    width: i32,
    colors: Colors,
) -> Result<egui::ColorImage, PdfiumError> {
    let page = document.pages().get(index as PdfPageIndex)?;
    let size = vec2(page.width().value, page.height().value);
    let width = raster_width(size, width, MAX_EDGE, VISIBLE_PIXELS);
    let bitmap = page.render_with_config(
        &PdfRenderConfig::new()
            .set_clear_color(PdfColor::new(0, 0, 0, 0))
            .use_lcd_text_rendering(true)
            .render_annotations(true)
            .set_target_width(width)
            .set_maximum_width(MAX_EDGE)
            .set_maximum_height(MAX_EDGE),
    )?;
    let size = [bitmap.width() as usize, bitmap.height() as usize];
    let pixels = bitmap.as_rgba_bytes();
    Ok(match colors {
        Some((fg, bg)) => egui::ColorImage::new(size, duotone(&pixels, fg, bg)),
        None => egui::ColorImage::from_rgba_unmultiplied(size, &pixels),
    })
}

pub fn load(path: &Path) -> Result<PdfDocument<'static>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    pdfium()?
        .load_pdf_from_byte_vec(bytes, None)
        .map_err(|e| e.to_string())
}

const GAP: f32 = 12.;
fn status_notice<'a>(
    sync_message: Option<&'a str>,
    error: Option<&'a str>,
    host: Option<&'a str>,
) -> Option<&'a str> {
    if let Some(message) = sync_message {
        Some(if message.contains("match") && message.starts_with("No ") {
            tr("no match")
        } else if message.contains("stale") {
            tr("stale")
        } else {
            tr(message)
        })
    } else {
        error.or(host).map(|text| {
            if text.contains("stale") {
                tr("stale")
            } else if text.contains("Host-compiled") {
                tr("host compiled")
            } else {
                tr(text)
            }
        })
    }
}

#[test]
fn layout_regression_stale_in_bar() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: "studio".into(),
        pdf_bar: "bottom".into(),
        ..Default::default()
    };
    crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Proportional);
    let keys = Bindings::parse(crate::keybinds::template()).unwrap();
    let mut pdf = PdfView {
        sync_message: Some("stale".into()),
        ..Default::default()
    };
    let mut edge = 0.;
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(480., 320.))),
            ..Default::default()
        },
        |ui| {
            edge = ui.available_rect_before_wrap().bottom()
                - crate::ui::styles::active(&c).tab_height(&c);
            pdf.show(ui, None, None, 24., &c, &Strings::default(), &keys, false);
        },
    );
    out.textures_delta.clear();
    assert!(out.shapes.iter().any(|item| matches!(&item.shape,egui::Shape::Text(t) if t.galley.text()=="stale" && t.pos.y>=edge)));
}

#[test]
fn narrow_status_keeps_error_ahead_of_host() {
    let host = Some("PDF: Host-compiled");
    assert_eq!(
        status_notice(Some("No match in the source"), None, host),
        Some("no match")
    );
    assert_eq!(status_notice(None, Some("Page 3"), host), Some("Page 3"));
    assert_eq!(
        status_notice(None, None, Some("Host-compiled · stale PDF")),
        Some("stale")
    );
    assert_eq!(status_notice(None, None, host), Some("host compiled"));
}
const ZOOM_DELAY: std::time::Duration = std::time::Duration::from_millis(80);
fn window_tip(c: &Config) -> &'static str {
    if c.pdf_window {
        "Return the PDF to the main window"
    } else {
        "Open the PDF in a separate window"
    }
}

/// The background behind the sheets: a gray that gets lighter in the middle, like a desk
/// under a lamp. A fan of triangles from the center to the edge; the graphics card makes
/// the transition.
fn desk(area: Rect, p: crate::theme::Palette) -> egui::Shape {
    let (middle, edge) = if p.is_dark() {
        (
            p.bg.lerp_to_gamma(p.fg, 0.14),
            p.bg.lerp_to_gamma(Color32::BLACK, 0.06),
        )
    } else {
        (Color32::WHITE, p.frame.lerp_to_gamma(Color32::BLACK, 0.07))
    };
    let mut mesh = egui::Mesh::default();
    let center = pos2(area.center().x, area.top() + area.height() * 0.44);
    mesh.colored_vertex(center, middle.to_opaque());
    // From the center outwards in rings: the color falls with the square of the distance.
    const RINGS: u32 = 6;
    const SIDES: u32 = 48;
    let reach = area.size() * 0.75;
    for ring in 1..=RINGS {
        let far = ring as f32 / RINGS as f32;
        let color = middle
            .lerp_to_gamma(edge, 1. - (1. - far).powi(2))
            .to_opaque();
        for side in 0..SIDES {
            let angle = std::f32::consts::TAU * side as f32 / SIDES as f32;
            let at = center + far * vec2(angle.cos() * reach.x, angle.sin() * reach.y);
            mesh.colored_vertex(at, color);
        }
    }
    let index = |ring: u32, side: u32| 1 + (ring - 1) * SIDES + side % SIDES;
    for side in 0..SIDES {
        mesh.add_triangle(0, index(1, side), index(1, side + 1));
        for ring in 1..RINGS {
            let (a, b) = (index(ring, side), index(ring, side + 1));
            let (c, d) = (index(ring + 1, side), index(ring + 1, side + 1));
            mesh.add_triangle(a, c, b);
            mesh.add_triangle(b, c, d);
        }
    }
    // What the rings do not reach in the corners has the color of the edge.
    let ground = egui::Shape::rect_filled(area, 0., edge.to_opaque());
    egui::Shape::Vec(vec![ground, mesh.into()])
}

/// A short notice over the sheets, below and in the middle.
fn floating_notice(ui: &Ui, painter: &egui::Painter, area: Rect, text: &str) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = Color32::from_gray(228);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((area.width() - 60.).max(40.));
    let text = painter.layout_job(job);
    let size = text.size() + vec2(24., 14.);
    let place = Rect::from_center_size(area.center_bottom() - vec2(0., 16. + size.y / 2.), size);
    painter.rect_filled(place, 8., Color32::from_rgb(16, 16, 16));
    painter.galley(place.center() - text.size() / 2., text, color);
}

impl PdfView {
    pub fn id() -> Id {
        Id::new("pdf_viewer")
    }
    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }
    /// Keeps what the reader already read. A jump asks this from the editor, without
    /// waiting for the PDF window to be drawn.
    fn receive_text(&mut self) {
        let Some(worker) = &self.document else { return };
        for found in worker.text.try_iter() {
            match found {
                Extracted::Words(index, words) => _ = self.printed.insert(index, words),
                Extracted::Text(index, (glyphs, links)) => {
                    self.links.insert(index, links);
                    if self.awaited.remove(&index)
                        && let Some(size) = self.sizes.get(index)
                    {
                        let words = selection::printed_words(&glyphs, *size);
                        self.printed.insert(index, words.into());
                    }
                    self.text.insert(index, glyphs);
                }
            }
        }
    }
    /// The words printed on a page. `None` while they are read.
    pub fn words_on(&mut self, page: usize) -> Option<Arc<[PrintedWord]>> {
        self.receive_text();
        if let Some(words) = self.printed.get(&page) {
            return Some(words.clone());
        }
        if let (Some(glyphs), Some(size)) = (self.text.get(&page), self.sizes.get(page)) {
            let words: Arc<[_]> = selection::printed_words(glyphs, *size).into();
            self.printed.insert(page, words.clone());
            return Some(words);
        }
        if let Some(worker) = &self.document
            && self.awaited.insert(page)
        {
            let _ = worker.send.send(Request::Text(page));
        }
        None
    }
    #[cfg(any(test, feature = "testing"))]
    pub fn set_words(&mut self, page: usize, words: Vec<PrintedWord>) {
        self.printed.insert(page, words.into());
    }
    pub fn focused(ctx: &Context) -> bool {
        ctx.memory(|m| m.has_focus(Self::id()))
    }
    pub fn reload(&mut self) {
        self.changed = true;
        self.motion = 0.;
        self.document = None;
        self.image = None;
        self.next_check = None;
        self.missing = false;
        self.text.clear();
        self.printed.clear();
        self.links.clear();
        self.pressed_link = None;
        self.awaited.clear();
        self.press = None;
        self.menu = None;
        self.inverse = None;
        self.jump = None;
        self.sync_message = None;
        self.pulse = None;
        self.selection = None;
        self.error = None;
        self.textures.clear();
        self.raster_due = None;
    }
    /// Another program may have made the file again. Waits until it stops changing and
    /// can be read; until then the old pages stay on the screen.
    fn reload_rebuilt(&mut self, path: &Path) {
        let current = file_version(path);
        if self.shown.is_none() || current.is_none() || current == self.shown {
            return;
        }
        if self.writing != current {
            self.writing = current;
        } else if self.image.is_some() || load(path).is_ok() {
            self.reload();
        }
    }
    fn open(&mut self, path: &Path, ctx: &Context) -> Result<(), String> {
        self.shown = file_version(path);
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            let image = image::open(path).map_err(|e| e.to_string())?;
            let size = vec2(image.width() as f32, image.height() as f32);
            let limit = ctx.input(|i| i.max_texture_side).min(4096) as u32;
            let rgba = if image.width().max(image.height()) > limit {
                image.thumbnail(limit, limit)
            } else {
                image
            }
            .into_rgba8();
            self.image = Some(ctx.load_texture(
                "viewer_image",
                egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                ),
                egui::TextureOptions::LINEAR,
            ));
            self.sizes = vec![size];
            self.page_extent = size;
            self.offsets = vec![0.];
            self.position.page = 0;
            return Ok(());
        }
        let doc = load(path)?;
        let pages = doc.pages().page_sizes().map_err(|e| e.to_string())?;
        if pages.is_empty() {
            return Err(PdfiumError::NoPagesInDocument.to_string());
        }
        self.sizes = pages
            .iter()
            .map(|r| vec2(r.width().value, r.height().value).max(Vec2::splat(1.)))
            .collect();
        self.offsets.clear();
        self.page_extent = Vec2::splat(1.);
        let mut top = 0.;
        for size in &self.sizes {
            self.offsets.push(top);
            top += size.y;
            self.page_extent = self.page_extent.max(*size);
        }
        self.position.page = self.position.page.min(self.sizes.len().saturating_sub(1));
        self.document = Some(RasterWorker::new(
            doc,
            ctx.clone(),
            self.source
                .as_deref()
                .is_some_and(|path| Format::of(path) != Format::Latex),
        ));
        Ok(())
    }
    /// Shows a page from the top, or in the middle when it is short.
    pub fn go_to(&mut self, page: usize) {
        self.motion = 0.;
        self.jump = None;
        self.position.page = page.min(self.sizes.len().saturating_sub(1));
        self.position.ratio = 0.;
        self.position.free = false;
        self.raster_due = None;
    }
    pub fn action(&mut self, a: PdfAction, c: &mut Config) {
        use PdfAction::*;
        self.changed = true;
        let p = &mut self.position;
        let last = self.sizes.len().saturating_sub(1);
        match a {
            ScrollUp | ScrollDown if c.pdf_view_mode == "continuous" => {
                self.motion += if a == ScrollUp { -120. } else { 120. };
            }
            Previous | Next | First | Last | ScrollUp | ScrollDown => {
                self.motion = 0.;
                let page = match a {
                    First => 0,
                    Last => last,
                    Previous | ScrollUp => p.page.saturating_sub(1),
                    _ => p.page + 1,
                };
                self.go_to(page);
            }
            Width | Page | Reset => {
                self.motion = 0.;
                p.fit = match a {
                    Width => Fit::Width,
                    Page => Fit::Page,
                    _ => Fit::Manual,
                };
                p.zoom = 1.;
                p.pan = 0.;
                p.ratio = 0.;
                p.free = false;
                self.raster_due = None;
            }
            ZoomIn | ZoomOut => {
                self.raster_due = Some(std::time::Instant::now() + ZOOM_DELAY);
                p.fit = Fit::Manual;
                p.zoom = (p.zoom * if a == ZoomIn { 1.15 } else { 1. / 1.15 }).clamp(0.05, 10.);
            }
            Invert => c.pdf_invert_colors = !c.pdf_invert_colors,
            Shader => c.pdf_aged_paper = !c.pdf_aged_paper,
            Recolor => c.pdf_recolor_enabled = !c.pdf_recolor_enabled,
            Mode => {
                self.motion = 0.;
                c.pdf_view_mode = if c.pdf_view_mode == "continuous" {
                    "single"
                } else {
                    "continuous"
                }
                .into();
                p.ratio = p.ratio.max(0.);
                p.free &= p.ratio > 0.;
                self.raster_due = None;
            }
            Help | Wheel => {}
        }
    }

    /// Where a page starts on the desk. A single page starts at zero.
    fn page_top(&self, index: usize, zoom: f32, continuous: bool) -> f32 {
        if continuous {
            self.offsets[index] * zoom + index as f32 * GAP
        } else {
            0.
        }
    }

    /// The space above a page shorter than the panel.
    fn margin(&self, index: usize, zoom: f32, height: f32) -> f32 {
        ((height - self.sizes[index].y * zoom) * 0.5).max(self.air)
    }

    /// The first and the last position of the panel on the desk. The pages of both ends
    /// still reach the middle.
    fn scroll_range(&self, index: usize, zoom: f32, height: f32, continuous: bool) -> (f32, f32) {
        let (first, last) = if continuous {
            (0, self.sizes.len() - 1)
        } else {
            (index, index)
        };
        let low = self.page_top(first, zoom, continuous) - self.margin(first, zoom, height);
        let high = self.page_top(last, zoom, continuous) + self.sizes[last].y * zoom - height
            + self.margin(last, zoom, height);
        (low, high.max(low))
    }

    fn layout(
        &mut self,
        r: Rect,
        continuous: bool,
        scroll: Vec2,
        zoom_delta: f32,
        anchor: egui::Pos2,
    ) -> Vec<(usize, Rect)> {
        let index = self.position.page.min(self.sizes.len() - 1);
        let size = self.sizes[index];
        let extent = if continuous { self.page_extent } else { size };
        let width = extent.x;
        let room = r.size() - Vec2::splat(2. * self.air);
        let fit_width = room.x / width;
        let old = match self.position.fit {
            Fit::Width => fit_width,
            Fit::Page => fit_width.min(room.y / extent.y),
            Fit::Manual => self.position.zoom,
        }
        .max(0.001);
        let zoom = if zoom_delta != 0. {
            self.raster_due = Some(std::time::Instant::now() + ZOOM_DELAY);
            self.position.fit = Fit::Manual;
            (old * zoom_delta.exp()).clamp(0.05, 10.)
        } else {
            old
        };
        let scale = zoom / old;
        self.position.zoom = zoom;
        self.position.free |= scroll != Vec2::ZERO || zoom_delta != 0.;
        let max_pan = ((width * zoom - r.width()) * 0.5).max(0.);
        let pan = (self.position.pan * scale + (anchor.x - r.center().x) * (scale - 1.) + scroll.x)
            .clamp(-max_pan, max_pan);
        self.position.pan = pan;
        let height = r.height();
        let (low, high) = self.scroll_range(index, zoom, height, continuous);
        let top = self.page_top(index, zoom, continuous);
        let y = if self.position.free {
            top + self.position.ratio * size.y * zoom
                + scroll.y
                + (anchor.y - r.top()) * (scale - 1.)
        } else {
            top - self.margin(index, zoom, height)
        }
        .clamp(low, high);
        let last = if continuous {
            self.sizes.len() - 1
        } else {
            index
        };
        let end = |i: usize| self.page_top(i, zoom, continuous) + self.sizes[i].y * zoom;
        let mut first = index;
        if continuous {
            while first > 0 && self.page_top(first, zoom, continuous) > y {
                first -= 1;
            }
            while first < last && end(first) <= y {
                first += 1;
            }
        }
        let mut visible = Vec::new();
        for (i, page) in self.sizes.iter().enumerate().take(last + 1).skip(first) {
            let size = *page * zoom;
            let top = r.top() + self.page_top(i, zoom, continuous) - y;
            if top >= r.bottom() {
                break;
            }
            visible.push((
                i,
                Rect::from_min_size(pos2(r.center().x - pan - size.x / 2., top), size),
            ));
        }
        // The current page is the one in the middle of the panel.
        let mut current = first;
        while current < last && end(current) + GAP * 0.5 <= y + height * 0.5 {
            current += 1;
        }
        self.position.ratio =
            (y - self.page_top(current, zoom, continuous)) / (self.sizes[current].y * zoom);
        self.position.page = current;
        visible
    }

    /// The bar on the right edge, dragged or clicked to go elsewhere. With one page at a
    /// time, it measures pages instead of points. Gives back the handle and how visible
    /// it is.
    fn scrollbar(
        &mut self,
        ui: &Ui,
        area: Rect,
        continuous: bool,
        c: &Config,
    ) -> Option<(Rect, f32)> {
        self.bar = None;
        let Position { page, zoom, .. } = self.position;
        if c.pdf_scrollbar == "hidden" || page >= self.sizes.len() || zoom <= 0. {
            return None;
        }
        let paper = self.sizes[page].y * zoom;
        let (low, high, view, now) = if continuous {
            let (low, high) = self.scroll_range(page, zoom, area.height(), true);
            let now = self.page_top(page, zoom, true) + self.position.ratio * paper;
            (low, high, area.height(), now)
        } else {
            let view = (area.height() / paper).min(1.);
            let now = page as f32 + self.position.ratio.max(0.);
            (0., self.sizes.len() as f32 - view, view, now)
        };
        if high - low < view * 0.01 {
            return None;
        }
        let width = c.scrollbar_width.max(4.);
        let track = Rect::from_min_max(pos2(area.right() - width - 4., area.top()), area.max);
        self.bar = Some(track);
        let length = (track.height() * view / (high - low + view)).max(28.);
        let travel = (track.height() - length).max(1.);
        let handle = |value: f32| {
            let top = track.top() + travel * ((value - low) / (high - low)).clamp(0., 1.);
            Rect::from_min_size(pos2(track.left() + 2., top), vec2(width, length))
        };
        let response = ui.interact(track, Self::id().with("bar"), Sense::click_and_drag());
        let mut shown = handle(now);
        if let Some(pointer) = response.interact_pointer_pos()
            && response.is_pointer_button_down_on()
        {
            if ui.input(|i| i.pointer.any_pressed()) {
                self.grab = if shown.contains(pos2(shown.center().x, pointer.y)) {
                    pointer.y - shown.top()
                } else {
                    length * 0.5
                };
            }
            let place = (pointer.y - self.grab - track.top()) / travel;
            let value = low + place.clamp(0., 1.) * (high - low);
            self.motion = 0.;
            self.jump = None;
            if continuous {
                self.position.ratio = (value - self.page_top(page, zoom, true)) / paper;
                self.position.free = true;
            } else {
                let page = (value as usize).min(self.sizes.len() - 1);
                self.position.page = page;
                self.position.ratio = (value - page as f32).min(1. - view);
                self.position.free = view < 1.;
            }
            shown = handle(value);
        }
        let strength = if response.is_pointer_button_down_on() || response.hovered() {
            0.75
        } else if c.pdf_scrollbar == "always" || ui.rect_contains_pointer(area) {
            0.4
        } else {
            0.
        };
        Some((shown, strength))
    }

    // Reserve 96 MiB of RGBA for visible pages together, 32 MiB for each immediate
    // neighbor and 4 MiB for each distant preview. The worker refines one page at a time.
    fn requests(
        &self,
        visible: &[(usize, Rect)],
        area: Rect,
        continuous: bool,
        scale: f32,
        limit: i32,
    ) -> Vec<RasterRequest> {
        let Some(&(first, _)) = visible.first() else {
            return vec![];
        };
        let last = visible.last().unwrap().0;
        let room = area.size() - Vec2::splat(2. * self.air);
        let request = |index: usize, budget| {
            let size = self.sizes[index];
            let zoom = match self.position.fit {
                Fit::Width if !continuous => room.x / size.x,
                Fit::Page if !continuous => (room.x / size.x).min(room.y / size.y),
                _ => self.position.zoom,
            };
            let pixels = (size.x * zoom * scale * 2.).round() as i32;
            let width = raster_width(size, pixels, limit, budget);
            RasterRequest {
                index,
                width,
                colors: self.colors,
                invert: self.invert,
            }
        };
        let budget = VISIBLE_PIXELS / visible.len();
        let mut requests: Vec<_> = visible.iter().map(|&(i, _)| request(i, budget)).collect();
        for distance in 1..=2 {
            for index in [Some(last + distance), first.checked_sub(distance)]
                .into_iter()
                .flatten()
            {
                if index < self.sizes.len() {
                    let mut next = request(
                        index,
                        if distance == 1 {
                            8 * MIPIXELS
                        } else {
                            MIPIXELS
                        },
                    );
                    if distance == 2 {
                        next.width = next.width.min(512);
                    }
                    requests.push(next);
                }
            }
        }
        requests
    }

    pub fn set_source(&mut self, source: Option<PathBuf>) {
        if self.source != source {
            *self = Self {
                source,
                ..Default::default()
            };
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Keep the existing viewer UI interface"
    )]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        source: Option<PathBuf>,
        path: Option<&Path>,
        status_height: f32,
        c: &Config,
        s: &Strings,
        keys: &Bindings,
        resizing: bool,
    ) -> (Rect, Option<ViewerEvent>) {
        self.set_source(source);
        if !resizing && let Some(path) = path {
            let now = std::time::Instant::now();
            let window = ui.ctx().viewport_id();
            let is_watched = |watch: &(PathBuf, _, _)| watch.0 == path && watch.1 == window;
            if !self.watch.as_ref().is_some_and(is_watched) {
                let watch = FileWatch::file(path, ui.ctx().clone()).ok();
                self.watch = watch.map(|watch| (path.to_owned(), window, watch));
                self.next_check = None;
            }
            if self
                .watch
                .as_ref()
                .is_some_and(|(.., watch)| watch.changed())
                && self.writing.is_none()
            {
                self.next_check = None;
            }
            if self.next_check.is_none_or(|next| next <= now) {
                self.reload_rebuilt(path);
                if !path.is_file() {
                    if !self.missing {
                        self.reload();
                        self.displayed.clear();
                        self.sizes.clear();
                        self.missing = true;
                        self.error = Some(s.pdf_missing.clone());
                    }
                } else if self.missing
                    || (self.document.is_none() && self.image.is_none() && self.error.is_none())
                {
                    self.missing = false;
                    self.error = self.open(path, ui.ctx()).err().map(|e| {
                        self.displayed.clear();
                        if path.is_file() {
                            message(&s.pdf_error, "error", &e)
                        } else {
                            self.missing = true;
                            s.pdf_missing.clone()
                        }
                    });
                }
                // Asking every second redrew the whole window for nothing: without a
                // notice, it only looks again while the file is still being written.
                let is_settled = self.missing || file_version(path) == self.shown;
                if is_settled {
                    self.writing = None;
                }
                let is_quiet = is_settled && self.watch.is_some();
                self.next_check = Some(now + Duration::from_secs(if is_quiet { 3600 } else { 1 }));
            }
            ui.ctx()
                .request_repaint_after(self.next_check.unwrap().saturating_duration_since(now));
        }
        let theme = crate::theme::palette(c);
        let fg = if c.pdf_recolor_enabled && c.pdf_fg_match_theme {
            theme.fg.to_srgba_unmultiplied()
        } else {
            c.pdf_fg_color
        };
        let paper = page_paper(c, theme.bg);
        // The transparency belongs to the background of the paper, never to the ink.
        let colors = (c.pdf_recolor_enabled && self.image.is_none()).then(|| {
            let mut opaque = paper;
            opaque[3] = 255;
            (fg, opaque)
        });
        let invert = c.pdf_invert_colors && self.image.is_none();
        if (colors != self.colors || invert != self.invert) && !resizing {
            self.invert = invert;
            self.textures.clear();
            self.displayed.clear();
            self.colors = colors;
            if let Some(worker) = &mut self.document {
                worker.failed.clear();
            }
        }
        let color = |[r, g, b, a]: [u8; 4]| Color32::from_rgba_unmultiplied(r, g, b, a);
        let page_bg = if colors.is_some() {
            color(paper)
        } else {
            Color32::WHITE
        };
        let page_bg = if invert { inverted(page_bg) } else { page_bg };
        let bg = if c.pdf_canvas_match_theme {
            theme.bg
        } else if c.pdf_canvas_match_bg {
            page_bg
        } else {
            color(c.pdf_canvas_color)
        };
        let ink = if bg.intensity() > 0.5 {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        let bounds = ui.available_rect_before_wrap();
        let style = crate::ui::styles::active(c);
        // The graphical interface has the controls on top, at the height of the tabs of
        // the editor; the terminal has a status line below.
        let has_header = style.has_shell();
        // The page with the colours it was made with. In Blocks, on aged paper, it becomes a
        // book: the table around it is its binding.
        let is_natural = !invert && colors.is_none();
        let is_aged = c.pdf_aged_paper && self.image.is_none();
        let book = style.blocks() && is_aged && is_natural && c.pdf_canvas_match_theme;
        self.air = if book {
            9.
        } else if has_header {
            16.
        } else {
            0.
        };
        let has_strip = c.show_status_bar && !has_header;
        let below_tabs = bounds.top() > ui.max_rect().top() + 0.5;
        ui.advance_cursor_after_rect(bounds);
        let mut area = bounds;
        let is_on_top = has_header && c.pdf_bar == "top";
        if is_on_top {
            area.min.y = (area.min.y + style.tab_height(c)).min(area.max.y);
        } else if has_header {
            area.max.y = (area.max.y - style.tab_height(c)).max(area.min.y);
        }
        if has_strip {
            area.max.y = (area.max.y - status_height).max(area.min.y);
        }
        let header = if is_on_top {
            bounds.with_max_y(area.min.y)
        } else {
            bounds.with_min_y(area.max.y)
        };
        let response = ui.interact(area, Self::id(), Sense::click_and_drag());
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    Self::id(),
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
        }
        let continuous = self.image.is_none() && c.pdf_view_mode == "continuous";
        let bar = self.scrollbar(ui, area, continuous, c);
        let painter = ui.painter_at(area);
        let (mut scroll, panning) = if resizing {
            self.press = None;
            (Vec2::ZERO, false)
        } else {
            self.gesture(ui, &response)
        };
        self.links(ui, &response);
        if !resizing
            && (self.document.is_some() || self.image.is_some())
            && !self.sizes.is_empty()
            && area.is_positive()
        {
            let mut zoom_delta = 0.;
            let anchor = response.hover_pos().unwrap_or(area.center());
            if !resizing && response.hovered() {
                ui.input(|input| {
                    for event in &input.events {
                        if let egui::Event::MouseWheel {
                            unit,
                            delta,
                            modifiers,
                            ..
                        } = event
                        {
                            let factor = match unit {
                                egui::MouseWheelUnit::Point => 1.,
                                egui::MouseWheelUnit::Line => 36.,
                                egui::MouseWheelUnit::Page => area.height(),
                            };
                            if keys.zoom_wheel(*modifiers) {
                                zoom_delta += delta.y * factor / 420.;
                            } else if !modifiers.ctrl {
                                scroll -= *delta * factor;
                            }
                        }
                    }
                });
            }
            if !continuous && scroll.y != 0. && !response.dragged() && !panning {
                let p = &mut self.position;
                let height = self.sizes[p.page].y * p.zoom;
                if scroll.y > 0.
                    && height * (1. - p.ratio) <= area.height() + 0.5
                    && p.page + 1 < self.sizes.len()
                {
                    p.page += 1;
                    p.ratio = 0.;
                    scroll.y = 0.;
                } else if scroll.y < 0. && p.ratio <= 0. && p.page > 0 {
                    p.page -= 1;
                    p.ratio = 0.;
                    scroll.y = 0.;
                }
            }
            if continuous && !resizing && self.motion != 0. {
                let step = self.motion * (1. - (-16. * ui.input(|i| i.stable_dt)).exp());
                self.motion -= step;
                scroll.y += step;
                if self.motion.abs() < 0.5 {
                    scroll.y += self.motion;
                    self.motion = 0.;
                }
                ui.ctx().request_repaint();
            }
            if scroll != Vec2::ZERO || zoom_delta != 0. {
                self.jump = None;
            }
            if !resizing {
                scroll += self.center_word(ui, area, continuous);
            }
            let visible = self.layout(area, continuous, scroll, zoom_delta, anchor);
            if let Some(image) = &self.image {
                self.displayed = visible
                    .into_iter()
                    .map(|(i, rect)| (rect, image.clone(), i))
                    .collect();
            } else {
                let deferred = if let Some(wait) = self
                    .raster_due
                    .and_then(|t| t.checked_duration_since(std::time::Instant::now()))
                {
                    ui.ctx().request_repaint_after(wait);
                    true
                } else {
                    self.raster_due = None;
                    false
                };
                let ppp = ui.ctx().pixels_per_point();
                let limit = ui.input(|i| i.max_texture_side.min(MAX_EDGE as usize).max(1)) as i32;
                let requests = self.requests(&visible, area, continuous, ppp, limit);
                self.receive_text();
                let worker = self.document.as_mut().unwrap();
                let wanted = |index| requests.iter().any(|r| r.index == index);
                if !deferred {
                    self.textures.retain(|&index, (width, _)| {
                        requests.iter().enumerate().any(|(slot, r)| {
                            r.index == index && (slot < visible.len() || *width <= r.width)
                        })
                    });
                    worker.failed.retain(|r, _| wanted(r.index));
                    self.text.retain(|&index, _| {
                        wanted(index)
                            || self
                                .selection
                                .is_some_and(|(a, b)| (a.min(b).0..=a.max(b).0).contains(&index))
                    });
                }
                if let Ok((request, result)) = worker.receive.try_recv() {
                    worker.busy = false;
                    if request.colors == colors
                        && request.invert == invert
                        && requests
                            .iter()
                            .any(|r| r.index == request.index && request.width <= r.width)
                    {
                        match result {
                            Ok(image) => {
                                self.textures.insert(
                                    request.index,
                                    (
                                        request.width,
                                        ui.ctx().load_texture(
                                            "pdf_page",
                                            image,
                                            egui::TextureOptions::LINEAR,
                                        ),
                                    ),
                                );
                            }
                            Err(error) => {
                                worker.failed.insert(request, error);
                            }
                        }
                    }
                }
                self.error = requests[..visible.len()]
                    .iter()
                    .find_map(|request| worker.failed.get(request))
                    .map(|error| message(&s.pdf_error, "error", error));
                // One request at a time. The priorities are made again after each answer,
                // and quick jumps never fill a queue.
                if !deferred && !worker.busy {
                    let mut best = None;
                    for (slot, &target) in requests.iter().enumerate() {
                        let current = self.textures.get(&target.index).map_or(0, |t| t.0);
                        if current == target.width
                            || (slot >= visible.len() && current > target.width)
                        {
                            continue;
                        }
                        let mut next = target;
                        if current == 0 && target.width > 1024 {
                            next.width = 512;
                            if worker.failed.contains_key(&next) {
                                next = target;
                            }
                        }
                        // At each level, fills the missing pages first, and both
                        // directions have a preview before any of them is refined.
                        let priority = (
                            slot >= visible.len(),
                            target.index.abs_diff(self.position.page) > 1,
                            current != 0,
                        );
                        if !worker.failed.contains_key(&next)
                            && best.is_none_or(|(old, _)| priority < old)
                        {
                            best = Some((priority, next));
                        }
                    }
                    if let Some((_, next)) = best {
                        worker.busy = worker
                            .send
                            .send(Request::Page(next, !self.text.contains_key(&next.index)))
                            .is_ok();
                    }
                }
                // The previous page stays in its place until the target one is ready. The
                // content of one is never painted in the rectangle of another.
                if visible
                    .first()
                    .is_some_and(|(i, _)| self.textures.contains_key(i))
                {
                    self.displayed.clear();
                    self.displayed
                        .extend(visible.into_iter().filter_map(|(index, rect)| {
                            self.textures.get(&index).map(|(_, texture)| {
                                let rect = Rect::from_min_size(
                                    (rect.min * ppp).round() / ppp,
                                    rect.size(),
                                );
                                (rect, texture.clone(), index)
                            })
                        }));
                }
            }
        }
        let canvas_fill = surface(c, bg);
        let tint = if is_aged && is_natural {
            Color32::from_rgb(255, 248, 227)
        } else {
            INK_TINT
        };
        let paper_fill = if tint != INK_TINT {
            tint
        } else {
            paper_surface(c, page_bg)
        };
        let base = crate::ui::styles::backdrop::pane_base(c);
        let frame = style.pane_frame(c, theme);
        let radius = frame.map_or(0, |f| f.radius as u8);
        let top = if below_tabs || is_on_top { 0 } else { radius };
        let bottom = if has_header && !is_on_top { 0 } else { radius };
        let corners = egui::CornerRadius {
            nw: top,
            ne: top,
            sw: bottom,
            se: bottom,
        };
        if radius > 0 {
            // The background excludes this whole rectangle. Gives back only the four
            // corner pieces, behind the rounded surface, once.
            painter.add(crate::ui::widgets::corner_masks(
                area,
                radius.into(),
                base,
                [top > 0, top > 0, bottom > 0, bottom > 0],
            ));
        }
        let paint_region = |rect: Rect, color: Color32| {
            if radius == 0 {
                painter.rect_filled(rect, 0., color);
            } else {
                painter
                    .with_clip_rect(rect)
                    .rect_filled(area, corners, color);
            }
        };
        let pages = self
            .displayed
            .iter()
            .filter(|_| self.image.is_none())
            .map(|(rect, _, _)| *rect);
        // A gray desk, lighter in the middle, with the sheets resting on it. Only when
        // the color is the one of the theme and nothing shows through.
        let is_desk = has_header && c.pdf_canvas_match_theme && canvas_fill.a() == 255;
        let bound =
            book && is_desk && !continuous && matches!(self.position.fit, Fit::Width | Fit::Page);
        if bound {
            painter.rect_filled(area, 0., tint);
            crate::ui::styles::blocks::binding(&painter, area);
        } else if is_desk {
            painter.add(desk(area, theme));
            if self.image.is_none() {
                let shadow = egui::Shadow {
                    offset: [0, 6],
                    blur: 26,
                    spread: 0,
                    color: Color32::from_black_alpha(if theme.is_dark() { 130 } else { 55 }),
                };
                for (rect, ..) in &self.displayed {
                    painter.add(shadow.as_shape(*rect, 0.));
                }
            }
        } else {
            crate::ui::widgets::background_regions(area, pages, |r| paint_region(r, canvas_fill));
        }
        let original = self.image.is_none() && colors.is_none() && !invert;
        if self.image.is_none() && !original {
            for (rect, _, _) in &self.displayed {
                paint_region(*rect, paper_fill);
            }
        }
        if canvas_fill.a() < 255 {
            painter.add(crate::ui::styles::backdrop::grain(ui.ctx(), area, c));
        }
        for (rect, texture, _) in &self.displayed {
            // An opaque paper has to cover the color and the grain of the panel
            // completely.
            if original {
                paint_region(*rect, paper_fill);
            }
            painter.image(
                texture.id(),
                *rect,
                Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.)),
                tint,
            );
            if is_aged && !bound {
                paper::edges(&painter, *rect, paper_fill.a());
            }
            if c.pdf_show_border {
                painter.rect_stroke(
                    *rect,
                    0.,
                    (1. / ui.ctx().pixels_per_point(), ink.gamma_multiply(0.33)),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if bound {
            paper::edges(&painter, area.shrink(7.), paper_fill.a());
        }
        if !resizing && self.document.is_some() {
            self.select_text(ui, &response, &painter, c);
            self.paint_pulse(ui, &painter, c.synctex_color);
        }
        if let Some((handle, strength)) = bar
            && strength > 0.
        {
            let round = (handle.width() * 0.5).min(f32::from(c.corner_radius));
            painter.rect_filled(handle, round, theme.soft.gamma_multiply(strength));
        }
        let font = egui::TextStyle::Button.resolve(ui.style());
        let mut reload = false;
        if let Some(error) = self
            .error
            .as_ref()
            .or_else(|| path.is_none().then_some(&s.pdf_missing))
        {
            let text = painter.layout(
                error.clone(),
                font.clone(),
                ink,
                (area.width() - 24.).max(1.),
            );
            let mut origin = area.center() - text.size() * 0.5;
            if self.missing {
                let height = c.ui_font_size * 1.4;
                origin.y -= (height + 8.) * 0.5;
                let button = Rect::from_center_size(
                    pos2(
                        area.center().x,
                        origin.y + text.size().y + 8. + height * 0.5,
                    ),
                    vec2(210_f32.min(area.width()), height),
                );
                reload = ui
                    .put(button, |ui: &mut egui::Ui| {
                        crate::ui::widgets::tool_text(ui, c, &s.reload_viewer)
                    })
                    .clicked();
            }
            painter.galley(origin, text, ink);
        }
        let count = if self.document.is_some() || self.image.is_some() {
            self.sizes.len()
        } else {
            0
        };
        let page = if count == 0 {
            0
        } else {
            self.position.page.saturating_add(1).clamp(1, count)
        };
        let label = message(
            &message(&s.pdf_page, "page", &page.to_string()),
            "pages",
            &count.to_string(),
        );
        let notice = status_notice(
            self.sync_message.as_deref(),
            // Without any page on the screen, the error already takes its middle.
            self.error.as_deref().filter(|_| !self.displayed.is_empty()),
            self.host_status.as_deref(),
        )
        .map(str::to_owned);
        let mut asked = None;
        if has_header {
            let stale = notice.as_deref() == Some(tr("stale"));
            asked = self.header(ui, header, c, s, &label, below_tabs, &response, stale);
            if !stale && let Some(notice) = &notice {
                floating_notice(ui, &painter, area, notice);
            }
        }
        let mut is_window_asked = false;
        if has_strip {
            let strip = Rect::from_min_max(area.left_bottom(), bounds.max);
            let painter = ui.painter_at(strip);
            let background = match c.pdf_status_mode.as_str() {
                "canvas" => canvas_fill,
                "page" => paper_fill,
                _ => crate::ui::styles::backdrop::pane_base(c),
            };
            let ink = if c.pdf_status_mode == "theme" {
                theme.fg
            } else if background.intensity() > 0.5 {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            painter.rect_filled(strip, 0., background);
            if background.a() < 255 {
                painter.add(crate::ui::styles::backdrop::grain(ui.ctx(), strip, c));
            }
            let mut right = strip.right() - 8.;
            if self.document.is_some() {
                let name = tr(if c.pdf_window { "dock" } else { "window" });
                let text = painter.layout_no_wrap(name.into(), font.clone(), Color32::PLACEHOLDER);
                let corner = pos2(right - text.size().x, strip.top());
                let place = Rect::from_min_size(corner, vec2(text.size().x, strip.height()));
                let button = ui
                    .interact(place, Self::id().with("window"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr(window_tip(c)));
                let color = ink.gamma_multiply(if button.hovered() { 1. } else { 0.7 });
                let at = place.center() - text.size() * 0.5;
                painter.galley(at, text, color);
                is_window_asked = button.clicked();
                right = place.left() - 14.;
            }
            // `3/12`, as a PDF reader of a terminal writes it.
            let label = format!("[{page}/{count}]");
            let counter = self.page_counter(ui, &painter, strip, right, &label, ink, &response);
            let zoom = format!("{:.0}%", self.position.zoom.max(0.05) * 100.);
            let zoom_rect = painter.text(
                counter.left_center() - vec2(10., 0.),
                egui::Align2::RIGHT_CENTER,
                zoom,
                font.clone(),
                ink,
            );
            let mut left = strip.shrink2(vec2(8., 0.));
            left.max.x = zoom_rect.left() - 8.;
            let message = notice.unwrap_or_else(|| self.name.clone());
            if left.is_positive() {
                let mut job = egui::text::LayoutJob::simple_singleline(message, font, ink);
                job.wrap.max_width = left.width();
                job.wrap.max_rows = 1;
                let text = painter.layout_job(job);
                painter.with_clip_rect(left).galley(
                    left.left_center() - vec2(0., text.size().y / 2.),
                    text,
                    ink,
                );
            }
        }
        let event = if reload {
            Some(ViewerEvent::Reload)
        } else if is_window_asked {
            Some(ViewerEvent::Window)
        } else if asked.is_some() && !resizing {
            asked
        } else if resizing {
            None
        } else {
            self.popup(&response, s, c)
        };
        // The strip also paints its own background. Excludes both from the filling of the
        // window.
        (bounds, event)
    }

    /// The controls under the sheets, or over them: the pages on the left, zoom and
    /// colour on the right. What has no room goes away, first what the menu also has.
    #[expect(clippy::too_many_arguments, reason = "One row of the viewer")]
    fn header(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        c: &Config,
        s: &Strings,
        label: &str,
        below_tabs: bool,
        viewer: &egui::Response,
        stale: bool,
    ) -> Option<ViewerEvent> {
        use crate::ui::shell::title_button;
        let theme = crate::theme::palette(c);
        let style = crate::ui::styles::active(c);
        let radius = style.pane_frame(c, theme).map_or(0, |f| f.radius as u8);
        let painter = ui.painter_at(rect);
        let is_on_top = c.pdf_bar == "top";
        let mut corners = egui::CornerRadius::ZERO;
        if radius > 0 && !(is_on_top && below_tabs) {
            let cut = [is_on_top, is_on_top, !is_on_top, !is_on_top];
            let [nw, ne, sw, se] = cut.map(|is_cut| if is_cut { radius } else { 0 });
            corners = egui::CornerRadius { nw, ne, sw, se };
            let base = crate::ui::styles::backdrop::pane_base(c);
            painter.add(crate::ui::widgets::corner_masks(
                rect,
                radius.into(),
                base,
                cut,
            ));
        }
        if style.blocks() {
            let plank = crate::ui::styles::blocks::wood(ui.ctx(), rect, theme.is_dark());
            painter.add(plank);
        } else {
            painter.rect_filled(rect, corners, surface(c, theme.panel));
        }
        let edge = if is_on_top {
            rect.bottom() - 0.5
        } else {
            rect.top() + 0.5
        };
        painter.hline(rect.x_range(), edge, (1., theme.border));
        let mut asked = None;
        let has_pages = self.document.is_some();
        let mut inside = rect.shrink2(vec2(8., 0.));
        // With the main bar hidden, the buttons of the window are on this corner.
        inside.max.x -= crate::ui::window_controls::overlap(ui.ctx(), rect, c);
        if stale {
            let font = egui::TextStyle::Small.resolve(ui.style());
            let text = painter.text(
                inside.left_center(),
                egui::Align2::LEFT_CENTER,
                tr("stale"),
                font,
                theme.fg,
            );
            inside.min.x = (text.right() + 8.).min(inside.right());
        }
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inside)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        row.set_clip_rect(inside.intersect(ui.clip_rect()));
        row.spacing_mut().item_spacing.x = 2.;
        let mut button = |ui: &mut Ui, icon, tip: &str, lit, event| {
            if title_button(ui, c, icon, tip, lit).clicked() {
                asked = Some(event);
            }
        };
        let action = ViewerEvent::Action;
        let icon = if c.pdf_window { "dock" } else { "external" };
        if has_pages {
            button(
                &mut row,
                icon,
                tr(window_tip(c)),
                false,
                ViewerEvent::Window,
            );
        }
        if has_pages && inside.width() > 420. {
            if inside.width() > 460. {
                let tip = format!("{} · {}", tr("Shader"), tr("Aged paper"));
                button(
                    &mut row,
                    "book",
                    &tip,
                    c.pdf_aged_paper,
                    action(PdfAction::Shader),
                );
            }
            let is_recolored = c.pdf_recolor_enabled;
            button(
                &mut row,
                "palette",
                &s.recolor,
                is_recolored,
                action(PdfAction::Recolor),
            );
            let is_continuous = c.pdf_view_mode == "continuous";
            let tip = &s.pdf_continuous;
            button(
                &mut row,
                "pages",
                tip,
                is_continuous,
                action(PdfAction::Mode),
            );
        }
        if self.document.is_some() || self.image.is_some() {
            if inside.width() > 300. {
                let fit = self.position.fit;
                let tip = &s.pdf_fit_page;
                button(
                    &mut row,
                    "fit",
                    tip,
                    fit == Fit::Page,
                    action(PdfAction::Page),
                );
                let tip = &s.pdf_fit_width;
                button(
                    &mut row,
                    "width",
                    tip,
                    fit == Fit::Width,
                    action(PdfAction::Width),
                );
                row.add_space(6.);
            }
            button(
                &mut row,
                "plus",
                &s.zoom_in,
                false,
                action(PdfAction::ZoomIn),
            );
            let zoom = format!("{:.0}%", self.position.zoom.max(0.05) * 100.);
            let font = egui::TextStyle::Small.resolve(ui.style());
            let size = vec2(crate::ui::styles::graphic::unit(c, 40.), rect.height());
            let (place, text) = row.allocate_exact_size(size, Sense::click());
            let ink = if text.hovered() { theme.fg } else { theme.soft };
            let middle = egui::Align2::CENTER_CENTER;
            painter.text(place.center(), middle, zoom, font, ink);
            if text.on_hover_text(&s.pdf_reset_zoom).clicked() {
                asked = Some(action(PdfAction::Reset));
            }
            let mut button = |ui: &mut Ui, icon, tip: &str, event| {
                if title_button(ui, c, icon, tip, false).clicked() {
                    asked = Some(event);
                }
            };
            button(&mut row, "minus", &s.zoom_out, action(PdfAction::ZoomOut));
            let left = row.max_rect().with_max_x(row.min_rect().left() - 8.);
            if has_pages && left.width() > 70. {
                let builder = egui::UiBuilder::new()
                    .max_rect(left)
                    .layout(egui::Layout::left_to_right(egui::Align::Center));
                let mut pages = ui.new_child(builder);
                pages.spacing_mut().item_spacing.x = 2.;
                if left.width() > 150. {
                    let previous = action(PdfAction::Previous);
                    button(&mut pages, "up", &s.pdf_previous, previous);
                    button(&mut pages, "down", &s.pdf_next, action(PdfAction::Next));
                    pages.add_space(6.);
                }
                let at = pages.cursor().left();
                let strip = rect.with_min_x(at);
                let font = egui::TextStyle::Body.resolve(ui.style());
                let width = painter
                    .layout_no_wrap(label.to_owned(), font, theme.soft)
                    .size()
                    .x;
                let right = at + width;
                self.page_counter(ui, &painter, strip, right, label, theme.soft, viewer);
            }
        }
        asked
    }

    /// `3 / 12` in the status line. A click turns it into a field to type the page.
    #[expect(clippy::too_many_arguments, reason = "One row of the viewer")]
    fn page_counter(
        &mut self,
        ui: &mut Ui,
        painter: &egui::Painter,
        strip: Rect,
        right: f32,
        label: &str,
        ink: Color32,
        viewer: &egui::Response,
    ) -> Rect {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let text = painter.layout_no_wrap(label.to_owned(), font.clone(), ink);
        let place = Rect::from_min_size(
            pos2(right - text.size().x, strip.center().y - text.size().y / 2.),
            text.size(),
        );
        let Some(typed) = &mut self.page_field else {
            painter.galley(place.min, text, ink);
            if self.sizes.len() > 1 {
                let counter = ui
                    .interact(place.expand(3.), Self::id().with("page"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::Text)
                    .on_hover_text(tr("Type a page number"));
                if counter.clicked() {
                    self.page_field = Some(String::new());
                }
            }
            return place;
        };
        let place = Rect::from_min_max(
            pos2(
                place.left(),
                strip.center().y - (strip.height() / 2. - 2.).min(font.size),
            ),
            pos2(
                right.max(place.left() + font.size * 4.),
                strip.center().y + (strip.height() / 2. - 2.).min(font.size),
            ),
        );
        let id = Self::id().with("page_field");
        let is_new = ui.ctx().read_response(id).is_none();
        let field = egui::TextEdit::singleline(typed)
            .id(id)
            .font(font)
            .hint_text((self.position.page + 1).to_string())
            .horizontal_align(egui::Align::Center)
            .margin(egui::Margin::symmetric(4, 0));
        let field = ui.put(place, field);
        if is_new {
            field.request_focus();
        }
        typed.retain(|digit| digit.is_ascii_digit());
        if field.lost_focus() {
            let page = typed.parse::<usize>().unwrap_or(0);
            self.page_field = None;
            if page > 0 && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.go_to(page - 1);
                viewer.request_focus();
            }
        }
        place
    }
}

#[test]
fn inversion_preserves_alpha_and_recolor_setting() {
    let mut view = PdfView::default();
    let mut config = Config::default();
    view.action(PdfAction::Shader, &mut config);
    assert!(config.pdf_aged_paper);
    view.action(PdfAction::Shader, &mut config);
    assert!(!config.pdf_aged_paper);
    view.action(PdfAction::Recolor, &mut config);
    view.action(PdfAction::Invert, &mut config);
    assert!(config.pdf_recolor_enabled && config.pdf_invert_colors);
    view.action(PdfAction::Recolor, &mut config);
    assert!(!config.pdf_recolor_enabled && config.pdf_invert_colors);
    let color = Color32::from_rgb(20, 110, 90);
    assert_eq!(inverted(color), Color32::from_rgb(235, 145, 165));
    assert_eq!(inverted(Color32::TRANSPARENT), Color32::TRANSPARENT);
}

#[test]
fn recoloring_maps_luminance_and_alpha() {
    let pixels = [0, 0, 0, 255, 255, 255, 255, 255, 128, 128, 128, 255];
    let output = duotone(&pixels, [255, 0, 0, 128], [0, 255, 0, 255]);
    assert_eq!(
        output,
        [
            Color32::from_rgba_unmultiplied(255, 0, 0, 128),
            Color32::GREEN,
            Color32::from_rgba_unmultiplied(127, 128, 0, 192),
        ]
    );
}

#[test]
fn zoomed_neighbors_are_ready_in_both_directions() {
    for mode in ["continuous", "single"] {
        let mut config = Config {
            ui_style: "tui".into(),
            pdf_view_mode: mode.into(),
            ..Default::default()
        };
        let (send, requests) = std::sync::mpsc::channel();
        let (results, receive) = std::sync::mpsc::channel();
        let mut view = PdfView {
            sizes: vec![vec2(600., 800.); 9],
            offsets: (0..9).map(|i| 800. * i as f32).collect(),
            page_extent: vec2(600., 800.),
            position: Position {
                page: 4,
                fit: Fit::Manual,
                zoom: 2.,
                ..Default::default()
            },
            document: Some(RasterWorker {
                text: std::sync::mpsc::channel().1,
                send,
                receive,
                busy: false,
                failed: HashMap::new(),
            }),
            ..Default::default()
        };
        let ctx = Context::default();
        let keys = Bindings::parse(crate::keybinds::template()).unwrap();
        let draw = |view: &mut PdfView, config: &Config, resizing| {
            ctx.run_ui(
                egui::RawInput {
                    max_texture_side: Some(4096),
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(500., 640.))),
                    ..Default::default()
                },
                |ui| {
                    view.show(
                        ui,
                        None,
                        None,
                        26.,
                        config,
                        &Strings::default(),
                        &keys,
                        resizing,
                    );
                },
            )
            .textures_delta
            .clear();
        };
        draw(&mut view, &config, true);
        assert!(requests.try_recv().is_err());
        for _ in 0..12 {
            draw(&mut view, &config, false);
            let Ok(Request::Page(request, _)) = requests.try_recv() else {
                break;
            };
            results
                .send((
                    request,
                    Ok(egui::ColorImage::filled([1, 1], Color32::WHITE)),
                ))
                .unwrap();
        }
        assert_eq!(view.textures.len(), 5);
        for i in 3..=5 {
            assert_eq!(view.textures[&i].0, 2400);
        }
        let original = view.textures[&4].1.id();
        view.action(PdfAction::Next, &mut config);
        draw(&mut view, &config, false);
        assert_eq!(view.position.page, 5);
        assert_eq!(view.textures[&5].0, 2400);
        assert_eq!(view.displayed[0].1.id(), view.textures[&5].1.id());
        let Request::Page(request, _) = requests.try_recv().unwrap() else {
            panic!("only pages were asked for");
        };
        assert_ne!(request.index, 5);
        view.action(PdfAction::Previous, &mut config);
        draw(&mut view, &config, false);
        assert_eq!(view.textures[&4].1.id(), original);
        assert_eq!(view.displayed[0].1.id(), original);
        view.action(PdfAction::Last, &mut config);
        draw(&mut view, &config, false);
        assert!(!view.textures.contains_key(&4));
        assert_eq!(view.displayed[0].1.id(), original);
        view.reload();
        assert!(view.textures.is_empty());
        assert_eq!(view.displayed[0].1.id(), original);
    }
}

#[test]
fn continuous_zoom_keeps_anchor_and_reload_preserves_position() {
    let mut view = PdfView {
        sizes: vec![vec2(600., 800.); 3],
        offsets: vec![0., 800., 1600.],
        page_extent: vec2(600., 800.),
        ..Default::default()
    };
    view.position.fit = Fit::Manual;
    view.position.zoom = 1.;
    let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 400.));
    let anchor = pos2(240., 120.);

    let old = view.layout(area, true, vec2(0., 900.), 0., anchor);
    assert_eq!(view.position.page, 1);
    let before = anchor - old[0].1.min;
    let new = view.layout(area, true, Vec2::ZERO, 2f32.ln(), anchor);
    assert!((anchor - new[0].1.min - before * 2.).length() < 0.01);
    let ratio = view.position.ratio;
    view.reload();
    assert_eq!(view.position.page, 1);
    assert_eq!(view.position.ratio, ratio);
    assert_eq!(view.position.zoom, 2.);
    view.action(PdfAction::Width, &mut Config::default());
    view.reload();
    assert!(view.position.fit == Fit::Width);
}

#[test]
fn pages_open_in_the_middle_and_clamp_at_both_ends() {
    for mode in ["continuous", "single"] {
        let mut c = Config {
            pdf_view_mode: mode.into(),
            ..Default::default()
        };
        let mut view = PdfView {
            sizes: vec![vec2(100., 100.); 3],
            offsets: vec![0., 100., 200.],
            page_extent: vec2(100., 100.),
            ..Default::default()
        };
        let area = Rect::from_min_size(pos2(10., 30.), vec2(200., 500.));
        for (action, index) in [
            (PdfAction::Previous, 0),
            (PdfAction::Next, 1),
            (PdfAction::Next, 2),
            (PdfAction::Next, 2),
            (PdfAction::Previous, 1),
        ] {
            view.position.ratio = 0.5;
            view.action(action, &mut c);
            let visible = view.layout(area, mode == "continuous", Vec2::ZERO, 0., area.center());
            assert_eq!(view.position.page, index);
            let page = visible.iter().find(|(i, _)| *i == index).unwrap().1;
            assert!((page.center() - area.center()).length() < 0.01, "{mode}");
        }
        // Still in the middle when the panel changes size.
        let taller = Rect::from_min_size(area.min, vec2(200., 640.));
        let visible = view.layout(taller, mode == "continuous", Vec2::ZERO, 0., area.center());
        let page = visible.iter().find(|(i, _)| *i == 1).unwrap().1;
        assert!((page.center() - taller.center()).length() < 0.01, "{mode}");
        let zoom = view.position.zoom;
        view.action(PdfAction::ZoomIn, &mut c);
        assert!(view.position.zoom > zoom && view.raster_due.is_some());
    }
}

#[test]
fn images_share_zoom_pan_and_missing_file_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let keys = Bindings::parse(crate::keybinds::template()).unwrap();
    // The terminal has no margin around the sheets: the numbers are exact.
    let mut config = Config {
        ui_style: "tui".into(),
        ..Config::default()
    };
    let mut view = PdfView::default();
    for ext in ["png", "jpg", "jpeg", "webp"] {
        let path = dir.path().join(format!("image.{ext}"));
        let image = image::RgbImage::new(240, 320);
        image.save(&path).unwrap();
        let draw = |view: &mut PdfView, config: &Config, resizing| {
            ctx.run_ui(Default::default(), |ui| {
                view.show(
                    ui,
                    Some(path.clone()),
                    Some(&path),
                    24.,
                    config,
                    &Strings::default(),
                    &keys,
                    resizing,
                );
            })
            .textures_delta
            .clear();
        };
        draw(&mut view, &config, false);
        assert_eq!(view.displayed.len(), 1);
        let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(120., 120.));
        for (action, width) in [
            (PdfAction::Width, 120.),
            (PdfAction::Page, 90.),
            (PdfAction::Reset, 240.),
        ] {
            view.action(action, &mut config);
            let rect = view.layout(area, false, Vec2::ZERO, 0., area.center())[0].1;
            assert_eq!(rect.width(), width);
        }
        view.layout(area, false, vec2(10., 20.), 0., area.center());
        assert_eq!(view.position.pan, 10.);
        assert!(view.position.ratio > 0.);
        std::fs::remove_file(&path).unwrap();
        view.next_check = None;
        draw(&mut view, &config, true);
        assert!(view.image.is_some());
        draw(&mut view, &config, false);
        assert!(view.missing && view.displayed.is_empty());
        image.save(&path).unwrap();
        view.next_check = None;
        draw(&mut view, &config, false);
        assert!(view.image.is_some() && view.error.is_none());
        // Made again by another program: it appears when the file stops changing.
        image::RgbImage::new(30, 60).save(&path).unwrap();
        let old = view.sizes.clone();
        view.next_check = None;
        draw(&mut view, &config, false);
        assert_eq!(view.sizes, old);
        view.next_check = None;
        draw(&mut view, &config, false);
        assert_eq!(view.sizes, [vec2(30., 60.)]);
    }
}

#[test]
fn rendering_high_zoom_refines_visible_pages_with_a_pixel_budget() {
    let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(900., 600.));
    for size in [vec2(600., 800.), vec2(800., 600.), Vec2::splat(800.)] {
        let mut view = PdfView {
            sizes: vec![size; 6],
            ..Default::default()
        };
        view.position.fit = Fit::Manual;
        view.position.zoom = 10.;
        let requests = view.requests(&[(2, area)], area, false, 1.5, MAX_EDGE);
        assert!(requests[0].width > 4096);
        let pixels = |r: &RasterRequest| {
            let h = (r.width as f32 * size.y / size.x).ceil() as usize;
            assert!(h <= 8192 && r.width <= 8192);
            h * r.width as usize
        };
        assert!(pixels(&requests[0]) <= 24 * 1024 * 1024);
        assert!(requests.iter().map(pixels).sum::<usize>() <= 42 * 1024 * 1024);
    }
}

#[test]
fn raster_requests_use_device_pixels_and_limit_both_axes() {
    let size = vec2(600., 800.);
    let view = PdfView {
        sizes: vec![size],
        ..Default::default()
    };
    let rect = Rect::from_min_size(egui::Pos2::ZERO, size);
    let width = |scale, limit| view.requests(&[(0, rect)], rect, false, scale, limit)[0].width;
    assert_eq!(width(1.5, 4096), 1800);
    assert_eq!(width(3., 1024), 768);
}

/// Slides are short, and several fit the panel. Centering one swung between two positions
/// forever.
#[test]
fn jumps_to_short_pages_arrive_and_stay() {
    let count = 24;
    let height = 90.;
    for (mode, pane) in [
        ("continuous", vec2(420., 900.)),
        ("continuous", vec2(900., 500.)),
        ("single", vec2(420., 900.)),
    ] {
        for page in [0, 1, 7, 22, 23] {
            let mut view = PdfView {
                sizes: vec![vec2(160., height); count],
                offsets: (0..count).map(|i| height * i as f32).collect(),
                page_extent: vec2(160., height),
                ..Default::default()
            };
            let continuous = mode == "continuous";
            let area = Rect::from_min_size(pos2(10., 30.), pane);
            let ctx = Context::default();
            let bounds = Rect::from_min_size(pos2(20., 60.), vec2(30., 8.));
            view.navigate(
                None,
                Destination {
                    page,
                    point: bounds.center(),
                    bounds: Some(bounds),
                },
            );
            let mut visible = Vec::new();
            let mut frames = 0;
            while view.jump.is_some() || frames < 2 {
                frames += 1;
                assert!(frames < 90, "{mode} {pane:?} page {page} never stops");
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    let scroll = view.center_word(ui, area, continuous);
                    visible = view.layout(area, continuous, scroll, 0., area.center());
                });
                output.textures_delta.clear();
            }
            let shown = visible.iter().find(|(i, _)| *i == page).unwrap().1;
            let word = shown.top() + bounds.center().y / height * shown.height();
            assert!(area.y_range().contains(word), "{mode} {pane:?} page {page}");
            assert_eq!(view.position.page, page, "{mode} {pane:?}");
        }
    }
}
