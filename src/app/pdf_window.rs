//! The reader in a window of its own, for a second monitor. The editor leaves here
//! everything the window needs, and the window draws itself when it wants: neither waits
//! for the screen of the other.
use super::{pdf_view::Scene, window::resize_zone, *};
use crate::{i18n::Strings, pdf_viewer::ViewerEvent};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

const ID: &str = "pdf_window";
fn id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of(ID)
}

/// What happened in the window, for the editor to answer.
enum Asked {
    Viewer(ViewerEvent),
    Pdf(PdfAction),
    App(Action),
    /// Back beside the text.
    Dock,
    /// The last tab was closed.
    Hide,
}

struct Contents {
    /// Absent while the editor uses it.
    view: Option<PdfView>,
    tabs: ui::tabs::Viewer,
    scene: Scene,
    config: Config,
    strings: Strings,
    keys: Bindings,
    font: FontFamily,
    asked: Vec<Asked>,
    /// The message in the corner when the editor took the reader.
    said: Option<String>,
    is_pinned: bool,
    resize: Option<ResizeDrag>,
    ignores_release: bool,
    title_pressed: Option<Instant>,
    size: (egui::Vec2, Instant),
}

#[derive(Default)]
pub(super) struct PdfWindow(Option<Arc<Mutex<Contents>>>);

impl PdfWindow {
    pub(super) fn focused_path(&self, ctx: &Context) -> Option<std::path::PathBuf> {
        if !ctx.input(|i| {
            i.raw
                .viewports
                .get(&id())
                .is_some_and(|v| v.focused == Some(true))
        }) {
            return None;
        }
        let contents = self.lock()?;
        contents.scene.focused_path(&contents.tabs)
    }

    pub(super) fn remember(&self, view: &mut crate::workspace::View) {
        if let Some(contents) = self.lock()
            && let Some(pdf) = &contents.view
        {
            super::desktop::remember_reader(view, &contents.tabs, pdf);
        }
    }

    fn lock(&self) -> Option<MutexGuard<'_, Contents>> {
        let contents = self.0.as_ref()?;
        Some(contents.lock().unwrap_or_else(|broken| broken.into_inner()))
    }

    /// Takes care of what moves, resizes or closes the window. True when `input` is not
    /// for the editor.
    pub(super) fn input(&self, ctx: &Context, input: &mut egui::RawInput) -> bool {
        if input.viewport_id != id() {
            return false;
        }
        if let Some(mut contents) = self.lock() {
            contents.grab(ctx, input);
        }
        true
    }
}

impl Texterm {
    /// Takes the reader back from the window and answers to what happened in it.
    pub(super) fn bring_pdf(&mut self, ctx: &Context) {
        let Some(mut contents) = self.pdf_window.lock() else {
            return;
        };
        self.pdf = contents.view.take();
        self.viewer = std::mem::take(&mut contents.tabs);
        contents.said = self.pdf.as_ref().and_then(|pdf| pdf.sync_message.clone());
        let asked = std::mem::take(&mut contents.asked);
        drop(contents);
        for asked in asked {
            match asked {
                Asked::Viewer(event) => self.viewer_event(event, ctx),
                Asked::Pdf(PdfAction::Help) => {
                    self.action(Action::PdfRef, ctx);
                    ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Focus);
                }
                Asked::Pdf(action) => self.pdf_action(action, ctx),
                Asked::App(action) => self.action(action, ctx),
                Asked::Dock => {
                    let mut config = self.config.clone();
                    config.pdf_window = false;
                    self.persist(config, ctx);
                }
                Asked::Hide => self.show_pdf = false,
            }
        }
    }

    /// Leaves the reader in its window, and only redraws it when there is something new
    /// to see.
    pub(super) fn leave_pdf(&mut self, ctx: &Context) {
        let is_open = self.show_pdf && self.config.pdf_window && self.diffs.active.is_none();
        crate::pdf_viewer::set_apart(ctx, is_open.then(id));
        if !is_open || self.pdf.is_none() {
            self.pdf_window.0 = None;
            return;
        }
        self.finish_forward();
        if self.jumps.is_waiting() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let style = ui::styles::active(&self.config);
        let scene = self.pdf_scene(style.row_height(&self.config));
        let config = self.settings.as_ref().unwrap_or(&self.config);
        let mut view = self.pdf.take().unwrap();
        let mut is_new = std::mem::take(&mut view.changed);
        let contents = self.pdf_window.0.get_or_insert_with(|| {
            is_new = true;
            Arc::new(Mutex::new(Contents {
                view: None,
                tabs: Default::default(),
                scene: scene.clone(),
                config: config.clone(),
                strings: self.strings.clone(),
                keys: self.bindings.clone(),
                font: self.ui_font.clone(),
                asked: vec![],
                said: None,
                is_pinned: false,
                resize: None,
                ignores_release: false,
                title_pressed: None,
                size: (egui::Vec2::ZERO, Instant::now()),
            }))
        });
        let shared = contents.clone();
        {
            let mut contents = contents.lock().unwrap_or_else(|broken| broken.into_inner());
            if contents.config != *config || contents.font != self.ui_font {
                contents.config = config.clone();
                contents.strings = self.strings.clone();
                contents.font = self.ui_font.clone();
                is_new = true;
            }
            if contents.keys != self.bindings {
                contents.keys = self.bindings.clone();
            }
            if contents.scene != scene {
                contents.scene = scene;
                is_new = true;
            }
            is_new |= contents.said != view.sync_message;
            contents.view = Some(view);
            contents.tabs = std::mem::take(&mut self.viewer);
        }
        let name = self.build_path();
        let name = name
            .as_deref()
            .and_then(Path::file_stem)
            .unwrap_or_default();
        let title = format!("{} — PDF", name.to_string_lossy());
        let window = egui::ViewportBuilder::default()
            .with_title(title.clone())
            .with_icon(crate::WINDOW_ICON.clone())
            .with_decorations(false)
            .with_transparent(crate::TRANSPARENT_VIEWPORT)
            .with_inner_size([720., 900.])
            .with_min_inner_size([360., 240.]);
        ctx.show_viewport_deferred(id(), window, move |ui, _| {
            let mut contents = shared.lock().unwrap_or_else(|broken| broken.into_inner());
            #[cfg(windows)]
            windows::pdf_input(ui.ctx(), &title, &contents.config);
            contents.show(ui);
        });
        if is_new {
            ctx.request_repaint_of(id());
        }
    }
}

impl Contents {
    fn ask(&mut self, ctx: &Context, asked: Asked) {
        self.asked.push(asked);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }

    fn controls(&self) -> Config {
        Config {
            always_on_top: self.is_pinned,
            ..self.config.clone()
        }
    }

    /// The same gestures as the main window: the edges and Alt with the right button
    /// resize; the title and Alt with the left one move.
    fn grab(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        let Some(rect) = input.screen_rect else {
            return;
        };
        let viewport = input.viewport();
        let outer = viewport.outer_rect.or(viewport.inner_rect).unwrap_or(rect);
        let inner = viewport.inner_rect.unwrap_or(outer);
        let is_maximized = viewport.maximized.unwrap_or(false);
        if viewport.focused == Some(false) {
            self.resize = None;
            self.ignores_release = false;
        }
        let controls = self.controls();
        input.events.retain(|event| {
            if let Event::PointerMoved(pos) = event
                && let Some(drag) = &mut self.resize
            {
                drag.pending = Some(inner.min + pos.to_vec2());
                return false;
            }
            let Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            } = event
            else {
                return true;
            };
            if *button == PointerButton::Secondary {
                if *pressed && modifiers.alt && controls.alt_mouse_window {
                    self.resize = Some(ResizeDrag {
                        geometry: WindowResize {
                            viewport: id(),
                            outer,
                            inner_size: inner.size(),
                            pointer: inner.min + pos.to_vec2(),
                            direction: resize_direction(rect, *pos),
                        },
                        pending: None,
                        last_sent: None,
                        captured: false,
                    });
                    return false;
                }
                if !pressed && let Some(drag) = self.resize.take() {
                    drag.geometry.update(ctx, inner.min + pos.to_vec2());
                    return false;
                }
                return true;
            }
            if *button != PointerButton::Primary {
                return true;
            }
            if !pressed {
                return !std::mem::take(&mut self.ignores_release);
            }
            let control = ui::window_controls::hit(rect, *pos, &controls);
            let title = rect.top() + ui::window_controls::height(&controls);
            let command = if controls.alt_mouse_window && modifiers.alt && !modifiers.ctrl {
                ViewportCommand::StartDrag
            } else if let Some((direction, _)) = resize_zone(rect, *pos) {
                ViewportCommand::BeginResize(direction)
            } else if let Some(control) = control {
                match control {
                    0 => {
                        self.is_pinned = !self.is_pinned;
                        ViewportCommand::WindowLevel(if self.is_pinned {
                            egui::WindowLevel::AlwaysOnTop
                        } else {
                            egui::WindowLevel::Normal
                        })
                    }
                    1 => ViewportCommand::Minimized(true),
                    2 => ViewportCommand::Maximized(!is_maximized),
                    _ => ViewportCommand::Close,
                }
            } else if pos.y < title {
                let now = Instant::now();
                let last = self.title_pressed.replace(now);
                let is_double = last.is_some_and(|last| now - last < Duration::from_millis(400));
                match is_double {
                    true => ViewportCommand::Maximized(!is_maximized),
                    false => ViewportCommand::StartDrag,
                }
            } else {
                return true;
            };
            ctx.send_viewport_cmd_to(id(), command);
            self.ignores_release = true;
            false
        });
        if let Some(drag) = &mut self.resize {
            drag.flush(ctx, Instant::now());
        }
    }

    /// The keys of the reader, and the ones of the editor that make sense here.
    fn keys(&mut self, ctx: &Context) {
        // The page number is being typed.
        if ctx.egui_wants_keyboard_input() && !PdfView::focused(ctx) {
            return;
        }
        let (events, now) = ctx.input(|i| (i.events.clone(), i.time));
        for event in &events {
            let Some(view) = &mut self.view else { return };
            let pdf = self.keys.pdf_shortcut(event, true, &mut view.sequence, now);
            if let Some(action) = pdf {
                self.ask(ctx, Asked::Pdf(action));
                continue;
            }
            let known = self.keys.shortcut(event, false).filter(|action| {
                use Action::*;
                matches!(
                    action,
                    Save | Compile | DraftRun | TogglePdf | PdfWindow | ToggleLight | AlwaysOnTop
                )
            });
            match known {
                Some(Action::AlwaysOnTop) => {
                    self.is_pinned = !self.is_pinned;
                    apply_window_level(ctx, self.is_pinned);
                }
                Some(action) => self.ask(ctx, Asked::App(action)),
                None => {}
            }
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) {
            self.ask(&ctx, Asked::Dock);
        }
        self.keys(&ctx);
        let Some(mut view) = self.view.take() else {
            return;
        };
        let size = ui.max_rect().size();
        if self.size.0 != size {
            self.size = (size, Instant::now());
        }
        // The pages are drawn again when the window stops changing.
        let wait = Duration::from_millis(120).checked_sub(self.size.1.elapsed());
        if let Some(wait) = wait {
            ctx.request_repaint_after(wait);
        }
        let config = self.controls();
        let palette = crate::theme::palette(&config);
        ui.visuals_mut().override_text_color = Some(palette.fg);
        ui.visuals_mut().selection.bg_fill = palette.selection;
        let area = ui.max_rect();
        let mut panes = layout::Panes::new(&config);
        let background = ui::styles::backdrop::pane_base(&config);
        let layers = [(); 3].map(|()| ui.painter().add(egui::Shape::Noop));
        let title = ui::window_controls::height(&config);
        let row = Rect::from_min_size(area.min, vec2(area.width(), title));
        self.title(ui, row, &config);
        let edge = config.border_width
            + if panes.is_framed() {
                0.
            } else {
                config.padding
            };
        let mut place = area.shrink(edge.round());
        place.min.y = place.min.y.max(row.bottom());
        place = panes.inside(place);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        let (canvas, event) = self.scene.draw(
            &mut child,
            &mut view,
            &mut self.tabs,
            &config,
            &self.strings,
            &self.keys,
            wait.is_some(),
        );
        self.view = Some(view);
        match (canvas, event) {
            (None, _) => self.ask(&ctx, Asked::Hide),
            (_, Some(event)) => self.ask(&ctx, Asked::Viewer(event)),
            _ => {}
        }
        let canvas = canvas.unwrap_or(Rect::NOTHING);
        panes.place(place, canvas);
        let [backdrop, surfaces, grain] = layers;
        let holes = [if panes.is_framed() { place } else { canvas }, canvas];
        let painter = ui.painter();
        painter.set(
            backdrop,
            ui::widgets::background_around(area, holes, &ctx, &config),
        );
        painter.set(surfaces, egui::Shape::Vec(panes.surfaces(background, &ctx)));
        painter.set(
            grain,
            ui::styles::backdrop::grain_around(&ctx, area, canvas, &config),
        );
        panes.trim(painter, palette);
        if config.border_width > 0. {
            let line = (config.border_width, palette.border);
            painter.rect_stroke(area, 0., line, egui::StrokeKind::Inside);
        }
        ui::window_controls::show(ui, &config, &self.strings);
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        if let Some((_, icon)) = pointer.and_then(|at| resize_zone(area, at)) {
            ctx.set_cursor_icon(icon);
        }
    }

    fn title(&self, ui: &Ui, row: Rect, config: &Config) {
        let palette = crate::theme::palette(config);
        let name = self.scene.name(&self.tabs);
        let font = FontId::new(config.ui_font_size, self.font.clone());
        let mut job = egui::text::LayoutJob::simple_singleline(name, font, palette.soft);
        let left = row.left() + ui::window_controls::room(config, "left") + 14.;
        job.wrap.max_width = row.right() - ui::window_controls::room(config, "right") - left - 8.;
        job.wrap.max_rows = 1;
        let text = ui.painter().layout_job(job);
        let place = pos2(left, row.center().y - text.size().y * 0.5);
        ui.painter().galley(place, text, palette.soft);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> (Context, Texterm) {
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        let config = Config {
            pdf_window: true,
            ui_style: "tui".into(),
            pin_window_controls: false,
            show_hints_on_startup: false,
            ..Default::default()
        };
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
        (app.notices, app.watch, app.show_pdf) = (None, None, true);
        (ctx, app)
    }

    /// Draws the editor. Gives back the outputs of the windows.
    fn frame(ctx: &Context, app: &mut Texterm) -> egui::OrderedViewportIdMap<egui::ViewportOutput> {
        let mut frame = eframe::Frame::_new_kittest();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame));
        output.textures_delta.clear();
        output.viewport_output
    }

    #[test]
    fn the_window_keeps_the_viewer_and_gives_it_back() {
        let (ctx, mut app) = open();
        let output = frame(&ctx, &mut app);
        let window = &output[&id()].builder;
        assert_eq!(
            (window.decorations, window.transparent),
            (Some(false), Some(true))
        );
        assert!(app.pdf.is_none() && app.pdf_window.lock().unwrap().view.is_some());
        // It draws itself, and with nothing new the editor leaves it alone.
        for _ in 0..4 {
            let output = frame(&ctx, &mut app);
            let draw = output[&id()].viewport_ui_cb.clone().unwrap();
            let mut input = egui::RawInput {
                viewport_id: id(),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700., 900.))),
                time: Some(1.),
                ..Default::default()
            };
            input.viewports.insert(id(), Default::default());
            ctx.run_ui(input, |ui| draw(ui)).textures_delta.clear();
        }
        let asked = Arc::new(Mutex::new(0));
        let count = asked.clone();
        ctx.set_request_repaint_callback(move |info| {
            *count.lock().unwrap() += usize::from(info.viewport_id == id());
        });
        frame(&ctx, &mut app);
        assert_eq!(*asked.lock().unwrap(), 0);
        app.config.theme = "Ayu Light".into();
        frame(&ctx, &mut app);
        assert_eq!(*asked.lock().unwrap(), 1);
        // The key pressed there reaches the editor.
        app.pdf_window
            .lock()
            .unwrap()
            .asked
            .push(Asked::App(Action::PdfWindow));
        let output = frame(&ctx, &mut app);
        assert!(app.pdf.is_some() && !app.config.pdf_window && app.show_pdf);
        assert!(!output.contains_key(&id()));
    }

    #[test]
    fn the_window_moves_resizes_and_closes_without_borders() {
        let (ctx, mut app) = open();
        frame(&ctx, &mut app);
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(700., 900.));
        let send = |app: &mut Texterm, events: Vec<Event>| -> (Vec<ViewportCommand>, usize) {
            let mut input = egui::RawInput {
                viewport_id: id(),
                screen_rect: Some(rect),
                events,
                ..Default::default()
            };
            input.viewports.insert(id(), Default::default());
            eframe::App::raw_input_hook(app, &ctx, &mut input);
            let output = frame(&ctx, app);
            (output[&id()].commands.clone(), input.events.len())
        };
        let press = |x: f32, y: f32, button, pressed, alt| Event::PointerButton {
            pos: pos2(x, y),
            button,
            pressed,
            modifiers: egui::Modifiers {
                alt,
                ..Default::default()
            },
        };
        use PointerButton::{Primary, Secondary};
        let (commands, _) = send(&mut app, vec![press(100., 10., Primary, true, false)]);
        assert_eq!(commands, [ViewportCommand::StartDrag]);
        // Again right after: it was a double click.
        let (commands, _) = send(&mut app, vec![press(100., 10., Primary, true, false)]);
        assert_eq!(commands, [ViewportCommand::Maximized(true)]);
        let (commands, _) = send(&mut app, vec![press(698., 899., Primary, true, false)]);
        assert_eq!(
            commands,
            [ViewportCommand::BeginResize(ResizeDirection::SouthEast)]
        );
        let (commands, _) = send(&mut app, vec![press(350., 400., Primary, true, true)]);
        assert_eq!(commands, [ViewportCommand::StartDrag]);
        send(&mut app, vec![press(350., 400., Primary, false, true)]);
        // A common click belongs to the page.
        let click = [true, false].map(|down| press(350., 400., Primary, down, false));
        assert_eq!(send(&mut app, click.to_vec()), (vec![], 2));
        send(&mut app, vec![press(650., 850., Secondary, true, true)]);
        let (commands, left) = send(&mut app, vec![Event::PointerMoved(pos2(670., 860.))]);
        assert_eq!(left, 0);
        assert!(commands.contains(&ViewportCommand::InnerSize(vec2(720., 910.))));
        send(&mut app, vec![press(670., 860., Secondary, false, true)]);
        for (x, command) in [
            (690., ViewportCommand::Close),
            (690. - 23. * 2., ViewportCommand::Minimized(true)),
        ] {
            let (commands, _) = send(&mut app, vec![press(x, 12., Primary, true, false)]);
            assert_eq!(commands, [command]);
        }
        app.pdf_window.lock().unwrap().config = Config::parse("alt_mouse_window = false").unwrap();
        let alt = [Primary, Secondary].map(|b| press(350., 400., b, true, true));
        assert_eq!(send(&mut app, alt.into()), (vec![], 2));
        // The editor keeps its own events.
        let mut input = egui::RawInput {
            events: vec![press(350., 400., Primary, true, false)],
            ..Default::default()
        };
        assert!(!app.pdf_window.input(&ctx, &mut input));
    }
}
