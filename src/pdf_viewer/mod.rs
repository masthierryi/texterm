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

fn pdfium() -> Result<&'static Pdfium, String> {
    static PDFIUM: std::sync::OnceLock<Result<Pdfium, String>> = std::sync::OnceLock::new();
    PDFIUM
        .get_or_init(|| {
            let beside_executable = std::env::current_exe().ok().and_then(|exe| {
                exe.parent()
                    .map(Pdfium::pdfium_platform_library_name_at_path)
            });
            let bindings = match beside_executable.filter(|dll| dll.is_file()) {
                Some(dll) => Pdfium::bind_to_library(dll),
                None => Pdfium::bind_to_system_library(),
            };
            bindings.map(Pdfium::new).map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Fit {
    Width,
    #[default]
    Page,
    Manual,
}

#[derive(Default)]
struct Position {
    page: usize,
    ratio: f32,
    pan: f32,
    zoom: f32,
    fit: Fit,
}

#[derive(Default)]
pub struct PdfView {
    source: Option<PathBuf>,
    document: Option<RasterWorker>,
    sizes: Vec<Vec2>,
    offsets: Vec<f32>,
    page_extent: Vec2,
    position: Position,
    textures: HashMap<usize, (i32, egui::TextureHandle)>,
    colors: Option<([u8; 4], [u8; 4])>,
    error: Option<String>,
    motion: f32,
    raster_due: Option<std::time::Instant>,
    pub sequence: Option<f64>,
}

type Colors = Option<([u8; 4], [u8; 4])>;
const MAX_EDGE: i32 = 2200;
#[derive(Clone, Copy, PartialEq)]
struct RasterRequest {
    index: usize,
    width: i32,
    colors: Colors,
}
struct RasterWorker {
    send: std::sync::mpsc::Sender<RasterRequest>,
    receive: std::sync::mpsc::Receiver<(RasterRequest, Result<egui::ColorImage, String>)>,
    busy: bool,
    failed: Option<RasterRequest>,
}
impl RasterWorker {
    fn new(doc: PdfDocument<'static>, ctx: Context) -> Self {
        let (send, requests) = std::sync::mpsc::channel::<RasterRequest>();
        let (results, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(request) = requests.recv() {
                let image = render(&doc, request.index, request.width, request.colors)
                    .map_err(|e| e.to_string());
                if results.send((request, image)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            send,
            receive,
            busy: false,
            failed: None,
        }
    }
}
fn duotone(pixels: &mut [u8], fg: [u8; 4], bg: [u8; 4]) {
    for pixel in pixels.chunks_exact_mut(4) {
        let light =
            (54 * pixel[0] as u32 + 183 * pixel[1] as u32 + 19 * pixel[2] as u32 + 128) >> 8;
        for i in 0..4 {
            pixel[i] = ((fg[i] as u32 * (255 - light) + bg[i] as u32 * light + 127) / 255) as u8;
        }
    }
}

pub(crate) fn render(
    document: &PdfDocument<'_>,
    index: usize,
    width: i32,
    colors: Colors,
) -> Result<egui::ColorImage, PdfiumError> {
    let page = document.pages().get(index as PdfPageIndex)?;
    let bitmap = page.render_with_config(
        &PdfRenderConfig::new()
            .set_target_width(width.clamp(1, MAX_EDGE))
            .set_maximum_width(MAX_EDGE)
            .set_maximum_height(MAX_EDGE),
    )?;
    let mut image = bitmap.as_image()?.into_rgba8();
    if let Some((fg, bg)) = colors {
        duotone(image.as_mut(), fg, bg);
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    ))
}

pub(crate) fn load(path: &Path) -> Result<PdfDocument<'static>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    pdfium()?
        .load_pdf_from_byte_vec(bytes, None)
        .map_err(|e| e.to_string())
}

const GAP: f32 = 12.;
const ZOOM_DELAY: std::time::Duration = std::time::Duration::from_millis(80);
impl PdfView {
    pub fn id() -> Id {
        Id::new("pdf_viewer")
    }
    pub fn focused(ctx: &Context) -> bool {
        ctx.memory(|m| m.has_focus(Self::id()))
    }
    // Position is relative to the source page, independent of the build output path.
    pub fn reload(&mut self) {
        self.motion = 0.;
        self.document = None;
        self.error = None;
        self.textures.clear();
        self.raster_due = None;
    }
    fn open(&mut self, path: &Path, ctx: &Context) -> Result<(), String> {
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
        self.document = Some(RasterWorker::new(doc, ctx.clone()));
        Ok(())
    }
    pub fn action(&mut self, a: PdfAction, c: &mut Config) {
        use PdfAction::*;
        let p = &mut self.position;
        let last = self.sizes.len().saturating_sub(1);
        match a {
            ScrollUp | ScrollDown if c.pdf_view_mode == "continuous" => {
                self.motion += if a == ScrollUp { -120. } else { 120. };
            }
            Previous | Next | First | Last | ScrollUp | ScrollDown => {
                self.motion = 0.;
                p.page = match a {
                    First => 0,
                    Last => last,
                    Previous | ScrollUp => p.page.saturating_sub(1),
                    _ => (p.page + 1).min(last),
                };
                p.ratio = 0.;
                self.raster_due = None;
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
                self.raster_due = None;
            }
            ZoomIn | ZoomOut => {
                self.raster_due = Some(std::time::Instant::now() + ZOOM_DELAY);
                p.fit = Fit::Manual;
                p.zoom = (p.zoom * if a == ZoomIn { 1.15 } else { 1. / 1.15 }).clamp(0.05, 10.);
            }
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
                self.raster_due = None;
            }
            Help | Wheel => {}
        }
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
        let fit_width = r.width() / width;
        let old = match self.position.fit {
            Fit::Width => fit_width,
            Fit::Page => fit_width.min(r.height() / extent.y),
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
        let max_pan = ((width * zoom - r.width()) * 0.5).max(0.);
        let pan = (self.position.pan * scale + (anchor.x - r.center().x) * (scale - 1.) + scroll.x)
            .clamp(-max_pan, max_pan);
        self.position.pan = pan;
        let last = if continuous {
            self.sizes.len() - 1
        } else {
            index
        };
        let offsets = &self.offsets;
        let start = |i: usize| {
            if continuous {
                offsets[i] * zoom + i as f32 * GAP
            } else {
                0.
            }
        };

        // Leave enough trailing canvas for even a short last page to align at the top.
        let limit = start(last) + (self.sizes[last].y * zoom - r.height()).max(0.);
        let inset = if continuous {
            0.
        } else {
            ((r.height() - size.y * zoom) * 0.5).max(0.)
        };
        let old_inset = if continuous {
            0.
        } else {
            ((r.height() - size.y * old) * 0.5).max(0.)
        };
        let y = (start(index)
            + self.position.ratio * size.y * zoom
            + scroll.y
            + (anchor.y - r.top()) * (scale - 1.)
            + inset
            - old_inset * scale)
            .clamp(0., limit);
        let first = if continuous {
            let mut first = index;
            while first > 0 && start(first) > y {
                first -= 1;
            }
            while first < last && start(first) + self.sizes[first].y * zoom <= y {
                first += 1;
            }
            first
        } else {
            index
        };
        let mut visible = Vec::new();
        for i in first..=last {
            let size = self.sizes[i] * zoom;
            let top = r.top() + inset + (start(i) - y);
            if top >= r.bottom() {
                break;
            }
            visible.push((
                i,
                Rect::from_min_size(pos2(r.center().x - pan - size.x / 2., top), size),
            ));
        }
        self.position.ratio = (y - start(first)) / (self.sizes[first].y * zoom);
        self.position.page = first;
        visible
    }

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
    ) -> (egui::Response, bool) {
        if self.source != source {
            *self = Self {
                source,
                ..Default::default()
            };
        }
        if !resizing && self.document.is_none() && self.error.is_none() {
            if let Some(path) = path.filter(|p| p.is_file()) {
                if let Err(e) = self.open(path, ui.ctx()) {
                    self.error = Some(message(&s.pdf_error, "error", &e));
                }
            } else {
                self.error = Some(s.pdf_missing.clone());
            }
        }
        let colors = c
            .pdf_recolor_enabled
            .then_some((c.pdf_fg_color, c.pdf_bg_color));
        if colors != self.colors {
            self.textures.clear();
            self.colors = colors;
        }
        let rgba = if c.pdf_canvas_match_bg {
            colors.map_or([255; 4], |(_, bg)| bg)
        } else {
            c.pdf_canvas_color
        };
        let bg = Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
        let ink = if bg.intensity() > 0.5 {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        let bounds = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(bounds);
        let mut area = bounds;
        area.max.y = (area.max.y - status_height).max(area.min.y);
        let response = ui.interact(area, Self::id(), Sense::click_and_drag());
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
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
        let continuous = c.pdf_view_mode == "continuous";
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0., bg);
        if self.document.is_some() && !self.sizes.is_empty() && area.is_positive() {
            let mut scroll = if resizing {
                Vec2::ZERO
            } else {
                -response.drag_delta()
            };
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
            if !continuous && scroll.y != 0. && !response.dragged() {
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
            let visible = self.layout(area, continuous, scroll, zoom_delta, anchor);
            let deferred = if resizing {
                true
            } else if let Some(wait) = self
                .raster_due
                .and_then(|t| t.checked_duration_since(std::time::Instant::now()))
            {
                ui.ctx().request_repaint_after(wait);
                true
            } else {
                self.raster_due = None;
                self.textures
                    .retain(|i, _| visible.iter().any(|(j, _)| i == j));
                false
            };
            // A single outstanding request keeps fast navigation from building a stale queue.
            let worker = self.document.as_mut().unwrap();
            if !resizing && let Ok((request, result)) = worker.receive.try_recv() {
                worker.busy = false;
                if request.colors == colors && visible.iter().any(|(i, _)| *i == request.index) {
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
                            worker.failed = None;
                            self.error = None;
                        }
                        Err(error) => {
                            worker.failed = Some(request);
                            self.error = Some(message(&s.pdf_error, "error", &error));
                        }
                    }
                }
            }
            for (index, rect) in visible {
                let pixels = (rect.width() * ui.ctx().pixels_per_point()).ceil() as i32;
                let cap = ((MAX_EDGE as f32 * rect.width() / rect.height()).floor() as i32)
                    .clamp(1, MAX_EDGE);
                let width = (((pixels.clamp(256, MAX_EDGE) + 255) / 256) * 256).min(cap);
                let request = RasterRequest {
                    index,
                    width,
                    colors,
                };
                if !deferred
                    && !worker.busy
                    && worker.failed != Some(request)
                    && self.textures.get(&index).is_none_or(|(w, _)| *w != width)
                {
                    worker.busy = worker.send.send(request).is_ok();
                }
                let Some((_, texture)) = self.textures.get(&index) else {
                    continue;
                };
                painter.image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(egui::Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                if c.pdf_show_border {
                    painter.rect_stroke(
                        rect,
                        0.,
                        (1. / ui.ctx().pixels_per_point(), ink.gamma_multiply(0.33)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        let font = egui::TextStyle::Button.resolve(ui.style());
        if let Some(error) = &self.error {
            let text = painter.layout(
                error.clone(),
                font.clone(),
                ink,
                (area.width() - 24.).max(1.),
            );
            painter.galley(area.center() - text.size() * 0.5, text, ink);
        }
        let count = if self.document.is_some() {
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
        let zoom = message(
            &s.pdf_zoom_label,
            "zoom",
            &format!("{:.0}", self.position.zoom * 100.),
        );
        let strip = Rect::from_min_max(area.left_bottom(), bounds.max);
        let text = if continuous {
            &s.pdf_continuous
        } else {
            &s.pdf_single
        };
        let badge = Rect::from_center_size(
            strip.center(),
            vec2(
                ui.painter()
                    .layout_no_wrap(text.clone(), font.clone(), ink)
                    .size()
                    .x
                    + 14.,
                status_height - 3.,
            ),
        );
        let mode = ui
            .interact(badge, Id::new("pdf_mode"), Sense::click())
            .on_hover_text(&s.pdf_switch);
        let painter = ui.painter_at(strip);
        painter.rect_filled(strip, 0., ui.visuals().panel_fill);
        let color = ui.visuals().text_color();
        painter.rect_filled(
            badge,
            4.,
            color.gamma_multiply(if mode.hovered() { 0.2 } else { 0.09 }),
        );
        painter.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            text,
            font.clone(),
            color,
        );
        let mut left = strip;
        left.max.x = badge.left() - 3.;
        painter.with_clip_rect(left).text(
            left.left_center() + vec2(6., 0.),
            egui::Align2::LEFT_CENTER,
            label,
            font.clone(),
            color,
        );
        if count > 0 {
            let mut right = strip;
            right.min.x = badge.right() + 3.;
            painter.with_clip_rect(right).text(
                right.right_center() - vec2(6., 0.),
                egui::Align2::RIGHT_CENTER,
                zoom,
                font,
                color,
            );
        }
        if mode.clicked() {
            response.request_focus();
        }
        (response, mode.clicked())
    }
}

#[test]
fn recoloring_maps_luminance_and_alpha() {
    let mut pixels = [0, 0, 0, 255, 255, 255, 255, 255, 128, 128, 128, 255];
    duotone(&mut pixels, [255, 0, 0, 128], [0, 255, 0, 255]);
    assert_eq!(pixels, [255, 0, 0, 128, 0, 255, 0, 255, 127, 128, 0, 192]);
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
fn jumps_align_even_short_last_pages_and_clamp_at_both_ends() {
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
            assert_eq!(visible[0].0, index);
            if mode == "single" {
                assert_eq!(visible[0].1.center(), area.center());
            } else {
                assert_eq!(visible[0].1.top(), area.top());
            }
            assert_eq!(view.position.ratio, 0.);
        }
        let zoom = view.position.zoom;
        view.action(PdfAction::ZoomIn, &mut c);
        assert!(view.position.zoom > zoom && view.raster_due.is_some());
    }
}
