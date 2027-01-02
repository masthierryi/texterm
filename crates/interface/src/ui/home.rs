//! The welcome page: first steps, projects and templates.
//!
//! It covers the window, and the open project stays behind: going back to it reads
//! nothing again. At the left, the pages; at the right, the chosen one. `Home` keeps what
//! the person typed while the screen is open and nothing else; `show` draws and gives
//! back what was asked (`Go`), which the program executes.
//!
//! The covers (the first page of the PDF of a project, or `cover.png`) are read on
//! another thread, one at a time, in the order they appear.
use super::{
    fonts, icons, settings_modal,
    shell::{nav_row, segmented, symbol},
    styles::{
        self,
        graphic::{hover_fill, unit},
    },
    tools::templates::{self, Template},
    widgets,
};
use crate::{
    calendar::ago,
    config::Config,
    editor::keymap::{Action, COMMANDS},
    format::Format,
    i18n::{Strings, message, tr},
    integrations::{
        background,
        gallery::{self, Offer},
    },
    keybinds::Bindings,
    modules::Module,
    recent::{self, Recent},
    theme::{self, Palette},
};
use egui::{
    Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, StrokeKind, Ui, UiBuilder, Vec2,
    pos2, vec2,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Projects,
    New,
    Start,
}

/// What the person asked for.
pub enum Go {
    Back,
    Settings,
    OpenFolder,
    OpenFile,
    /// The editor with nothing in it: no file and no folder.
    Blank,
    /// Asks for the name of a temporary document.
    TempFile,
    File(PathBuf),
    Project(PathBuf),
    Create(Template, PathBuf),
}

pub struct Home {
    pub page: Page,
    recent: Vec<Recent>,
    temporary: Vec<PathBuf>,
    filter: String,
    templates: Vec<Template>,
    chosen: usize,
    /// Only the templates of this format.
    format: Option<Format>,
    name: String,
    place: PathBuf,
    error: String,
    covers: Covers,
    more: More,
}

/// The gallery on the internet, which nobody asked for until the button is clicked.
#[derive(Default)]
struct More {
    offers: Option<Result<Vec<Offer>, String>>,
    asking: Option<mpsc::Receiver<Result<Vec<Offer>, String>>>,
    importing: Option<mpsc::Receiver<Result<PathBuf, String>>>,
}

impl Home {
    pub fn new(page: Page) -> Self {
        Self::at(page, documents())
    }

    /// The new projects go to `place`.
    pub fn at(page: Page, place: PathBuf) -> Self {
        let written = templates::install();
        let mut home = Self {
            page,
            recent: recent::load(),
            temporary: crate::temporary::recent(),
            filter: String::new(),
            templates: Template::all(),
            chosen: 0,
            format: None,
            name: String::new(),
            place,
            error: written.err().map(|e| e.to_string()).unwrap_or_default(),
            covers: Covers::default(),
            more: More::default(),
        };
        home.name = home.free_name();
        home
    }

    /// The first "project-N" that does not exist yet in the chosen place.
    fn free_name(&self) -> String {
        let names = (1..).map(|n| format!("{}-{n}", tr("project")));
        let mut free = names.filter(|name| !self.place.join(name).exists());
        free.next().unwrap_or_default()
    }

    /// `has_work` says whether there is a document behind the screen to go back to.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        c: &mut Config,
        s: &Strings,
        keys: &Bindings,
        has_work: bool,
    ) -> Option<Go> {
        self.covers.collect(ctx);
        let screen = ctx.content_rect();
        let mut go = None;
        egui::Area::new("home".into())
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (whole, back) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                // The top of the screen moves the window, like the title bar.
                let is_top = back
                    .interact_pointer_pos()
                    .is_some_and(|at| at.y < whole.top() + unit(c, 52.));
                if is_top && back.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                let p = theme::palette(c);
                let style = super::styles::active(c);
                // The letters of the terminal are wider.
                let side = if style.is_terminal() { 276. } else { 256. };
                let side = unit(c, side).min(whole.width() * 0.4);
                let (mut left, mut right) = whole.split_left_right_at_x(whole.left() + side);
                let frame = style.pane_frame(c, p).filter(|frame| frame.gap > 0.);
                if let Some(frame) = frame {
                    // Two cards over the scene of the style, which shows around them.
                    let painter = ui.painter();
                    let skin = style.skin();
                    let b = super::styles::graphic::Brush { painter, p };
                    painter.rect_filled(whole, 0., p.frame.to_opaque());
                    if c.style_decorations {
                        skin.scene(b, whole);
                    }
                    // Under the buttons of the window; the scene shows around the cards.
                    let top = whole.top() + super::shell::toolbar_height(c) - 4.;
                    let card = |rect: Rect, left: f32, right: f32| {
                        let min = pos2(rect.left() + left, top);
                        Rect::from_min_max(min, pos2(rect.right() - right, whole.bottom() - EDGE))
                    };
                    (left, right) = (card(left, EDGE, 0.), card(right, EDGE, EDGE));
                    for (rect, fill) in [(left, p.panel), (right, p.bg)] {
                        if let Some(shadow) = skin.pane_shadow(p) {
                            painter.add(shadow.as_shape(rect, frame.radius));
                        }
                        painter.rect_filled(rect, frame.radius, fill.to_opaque());
                        let inside = StrokeKind::Inside;
                        painter.rect_stroke(rect, frame.radius, frame.stroke, inside);
                        if c.style_decorations {
                            skin.pane(b, rect, frame.radius);
                        }
                    }
                } else {
                    ui.painter().rect_filled(whole, 0., p.panel.to_opaque());
                    ui.painter().rect_filled(left, 0., p.frame.to_opaque());
                    ui.painter()
                        .vline(left.right(), left.y_range(), (1., p.border));
                }
                let inside = UiBuilder::new().max_rect(left.shrink(12.));
                go = ui
                    .scope_builder(inside, |ui| self.side(ui, c, has_work))
                    .inner;
                let width = (right.width() - 48.).min(1020.);
                let top = match (frame.is_some(), whole.height() < 640.) {
                    (true, _) => 16.,
                    (_, true) => 28.,
                    _ => 44.,
                };
                let page = Rect::from_min_size(
                    pos2(right.center().x - width / 2., right.top() + top),
                    vec2(width, right.height() - top - 12.),
                );
                let own = ui
                    .scope_builder(UiBuilder::new().max_rect(page), |ui| match self.page {
                        Page::Projects => self.projects(ui, c),
                        Page::New => self.new_project(ui, c),
                        Page::Start => start(ui, c, s, keys, self),
                    })
                    .inner;
                go = go.take().or(own);
            });
        let is_covered = ctx.memory(|m| m.top_modal_layer().is_some());
        let is_free = !is_covered && !egui::Popup::is_any_open(ctx) && !ctx.text_edit_focused();
        if has_work && is_free && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            go = Some(Go::Back);
        }
        go
    }

    /// The name of the program, the pages and, below, the way back and what opens first.
    fn side(&mut self, ui: &mut Ui, c: &mut Config, has_work: bool) -> Option<Go> {
        let p = theme::palette(c);
        let mut go = None;
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::hover());
        let mark = head.left_center() + vec2(28., 2.);
        if styles::active(c).is_terminal() {
            let font = FontId::monospace(c.ui_font_size);
            let logo = "[∫_]";
            ui.painter()
                .text(mark, Align2::CENTER_CENTER, logo, font, p.accent);
        } else {
            symbol(ui.painter(), mark, 32., p);
        }
        let at = head.left_center() + vec2(60., 0.);
        let title = fonts::strong(ui.ctx(), c.ui_font_size * 17. / 13.);
        ui.painter().text(
            at + vec2(0., -8.),
            Align2::LEFT_CENTER,
            "texterm",
            title,
            p.fg,
        );
        let version = format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION"));
        let small = egui::TextStyle::Small.resolve(ui.style());
        ui.painter().text(
            at + vec2(0., 11.),
            Align2::LEFT_CENTER,
            version,
            small,
            p.muted,
        );
        ui.add_space(20.);
        ui.spacing_mut().item_spacing.y = 4.;
        for (page, icon, name) in [
            (Page::Start, "book", "Getting started"),
            (Page::Projects, "folder", "Projects"),
            (Page::New, "pages", "New from template"),
        ] {
            if nav_row(ui, c, icon, name, self.page == page).clicked() {
                self.page = page;
                self.error.clear();
            }
        }
        if nav_row(ui, c, "plus", "Blank project", false).clicked() {
            go = Some(Go::Blank);
        }
        if nav_row(ui, c, "file", "Create temp file", false).clicked() {
            go = Some(Go::TempFile);
        }
        if nav_row(ui, c, "settings", "Settings", false).clicked() {
            go = Some(Go::Settings);
        }
        // At the foot of the column, or right after the pages in a short window. A long
        // name of a toggle takes two lines.
        let row = ui.spacing().interact_size.y.max(c.ui_font_size * 2.8) + 4.;
        let foot = row * if has_work { 3. } else { 2. } + 13.;
        ui.add_space((ui.available_height() - foot).max(4.));
        widgets::divider(ui);
        if has_work && widgets::tool_text(ui, c, "Back to the document").clicked() {
            go = Some(Go::Back);
        }
        let shown = "Show when no project is open";
        widgets::toggle(ui, shown, &mut c.show_hints_on_startup);
        widgets::toggle(ui, "Always open the last project", &mut c.open_last_project);
        go
    }

    fn projects(&mut self, ui: &mut Ui, c: &Config) -> Option<Go> {
        let mut go = None;
        headline(ui, c, "Projects");
        if self.recent.is_empty() && self.temporary.is_empty() {
            return self.first_time(ui, c);
        }
        ui.horizontal_wrapped(|ui| {
            let buttons = ["Open folder", "Open file"].map(|text| widgets::tool_width(ui, c, text));
            let used = buttons.iter().sum::<f32>() + 3. * ui.spacing().item_spacing.x;
            let field = egui::TextEdit::singleline(&mut self.filter)
                .id_salt("home_filter")
                .hint_text(tr("Filter by name or folder"))
                .margin(vec2(10., 6.))
                .desired_width((ui.available_width() - used - 20.).max(80.));
            ui.add(field);
            if widgets::tool_text(ui, c, "Open folder").clicked() {
                go = Some(Go::OpenFolder);
            }
            if widgets::tool_text(ui, c, "Open file").clicked() {
                go = Some(Go::OpenFile);
            }
        });
        ui.add_space(12.);
        let wanted = self.filter.to_lowercase();
        let mut removed = None;
        let mut count = 0;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                let files = self
                    .temporary
                    .iter()
                    .filter(|p| p.display().to_string().to_lowercase().contains(&wanted));
                for path in files {
                    if count == 0 {
                        ui.strong(tr("Recent temporary files"));
                    }
                    count += 1;
                    if recent_link(ui, path) {
                        go = Some(Go::File(path.clone()));
                    }
                }
                if !self.recent.is_empty() {
                    ui.strong(tr("Recent projects"));
                }
                for own in &self.recent {
                    let path = own.path.display().to_string();
                    if !path.to_lowercase().contains(&wanted) {
                        continue;
                    }
                    count += 1;
                    match project_row(ui, c, own, &mut self.covers) {
                        Some(Row::Open) => go = Some(Go::Project(own.path.clone())),
                        Some(Row::Remove) => removed = Some(own.path.clone()),
                        None => {}
                    }
                }
                if count == 0 {
                    ui.add_space(24.);
                    ui.weak(tr("No project matches the filter."));
                }
            });
        if let Some(path) = removed {
            self.recent.retain(|own| own.path != path);
            if let Err(error) = recent::remove(&path) {
                self.error = error.to_string();
            }
        }
        go
    }

    /// No project yet: three ways to begin, the size of a hand.
    fn first_time(&mut self, ui: &mut Ui, c: &Config) -> Option<Go> {
        let p = theme::palette(c);
        let mut go = None;
        ui.weak(tr(
            "Start from a template, or open an existing folder or file.",
        ));
        ui.add_space(24.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(16.);
            for (index, (icon, name)) in [
                ("pages", "New from template"),
                ("folder", "Open folder"),
                ("file", "Open file"),
            ]
            .into_iter()
            .enumerate()
            {
                let (rect, response) = ui.allocate_exact_size(vec2(148., 112.), Sense::click());
                let radius = card_radius(c);
                let fill = if response.hovered() {
                    p.raised
                } else {
                    p.frame
                };
                ui.painter()
                    .rect(rect, radius, fill, (1., p.border), StrokeKind::Inside);
                let place = Rect::from_center_size(rect.center() - vec2(0., 14.), Vec2::splat(28.));
                let color = if index == 0 { p.hot } else { p.fg };
                icons::paint(ui.painter(), place, icon, 28., color);
                let font = egui::TextStyle::Button.resolve(ui.style());
                let at = rect.center_bottom() - vec2(0., 24.);
                ui.painter()
                    .text(at, Align2::CENTER_CENTER, tr(name), font, p.fg);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr(name))
                });
                if response.clicked() {
                    match index {
                        0 => self.page = Page::New,
                        1 => go = Some(Go::OpenFolder),
                        _ => go = Some(Go::OpenFile),
                    }
                }
            }
        });
        go
    }

    /// The templates, and the name and the place of the chosen one: beside them or, in a
    /// narrow window, in two lines below.
    fn new_project(&mut self, ui: &mut Ui, c: &Config) -> Option<Go> {
        headline(ui, c, "New from template");
        let area = ui.available_rect_before_wrap();
        let is_wide = area.width() > 700.;
        let (grid, side) = if is_wide {
            let edge = area.right() - 292.;
            let (grid, side) = area.split_left_right_at_x(edge - 16.);
            (grid.with_max_x(edge - 32.), side.with_min_x(edge))
        } else {
            let form = 2. * (unit(c, 32.) + 8.) + 8.;
            area.split_top_bottom_at_y(area.bottom() - form)
        };
        let is_back = ui.input(|i| i.events.contains(&egui::Event::WindowFocused(true)));
        if is_back {
            // The person may have touched the templates folder.
            self.templates = Template::all();
        }
        let create = ui
            .scope_builder(UiBuilder::new().max_rect(grid), |ui| self.gallery(ui, c))
            .inner;
        let accepted = ui
            .scope_builder(UiBuilder::new().max_rect(side), |ui| match is_wide {
                true => self.form(ui, c),
                false => self.short_form(ui, c),
            })
            .inner;
        let template = self.templates.get(self.chosen)?;
        if !create && !accepted {
            return None;
        }
        let name = self.name.trim();
        if name.is_empty() || name.contains(['/', '\\']) {
            self.error = tr("Enter a project name without slashes.").into();
            return None;
        }
        Some(Go::Create(template.clone(), self.place.join(name)))
    }

    fn gallery(&mut self, ui: &mut Ui, c: &Config) -> bool {
        let formats: Vec<Format> = Format::all_awake()
            .filter(|format| self.templates.iter().any(|t| t.format == *format))
            .collect();
        ui.horizontal_wrapped(|ui| {
            if formats.len() > 1 {
                let mut names = vec![("All", "")];
                names.extend(formats.iter().map(|format| (format.name(), "")));
                let now = self
                    .format
                    .and_then(|f| formats.iter().position(|o| *o == f));
                let now = now.map_or(0, |i| i + 1);
                let height = unit(c, 28.);
                if let Some(i) = segmented(ui, c, "formats", &names, now, height) {
                    self.format = i.checked_sub(1).map(|i| formats[i]);
                }
            }
            self.ask_for_more(ui, c);
            if widgets::tool_text(ui, c, "Open the templates folder").clicked() {
                let folder = templates::folder();
                let opened =
                    std::fs::create_dir_all(&folder).and_then(|()| crate::desktop::open(&folder));
                if let Err(error) = opened {
                    self.error = error.to_string();
                }
            }
        });
        ui.add_space(8.);
        let shown: Vec<usize> = (0..self.templates.len())
            .filter(|i| self.format.is_none_or(|f| self.templates[*i].format == f))
            .collect();
        if !shown.contains(&self.chosen) {
            self.chosen = shown.first().copied().unwrap_or(0);
        }
        let mut create = false;
        egui::ScrollArea::vertical()
            .id_salt(("gallery", self.format.map(|f| f as u8)))
            .auto_shrink(false)
            .show(ui, |ui| {
                self.offers(ui, c);
                if shown.is_empty() {
                    ui.weak(tr("The templates folder is empty."));
                }
                let gap = 14.;
                ui.spacing_mut().item_spacing = Vec2::splat(gap);
                let room = ui.available_width() - 10.;
                let columns = (((room + gap) / 172.) as usize).max(2);
                let width = ((room + gap) / columns as f32 - gap).floor();
                for row in shown.chunks(columns) {
                    ui.horizontal(|ui| {
                        for &i in row {
                            let template = &self.templates[i];
                            let cover = self.covers.get(&template.path, pixels(ui, width));
                            let is_on = i == self.chosen;
                            let card = template_card(ui, c, template, cover, width, is_on);
                            if card.clicked() {
                                self.chosen = i;
                                self.error.clear();
                            }
                            create |= card.double_clicked();
                        }
                    });
                }
            });
        create
    }

    /// The button that asks the gallery for its list.
    fn ask_for_more(&mut self, ui: &mut Ui, c: &Config) {
        let address = c.template_index.trim().to_owned();
        if address.is_empty() || matches!(self.more.offers, Some(Ok(_))) {
            return;
        }
        if self.more.asking.is_some() {
            ui.spinner();
            return;
        }
        let host = address.split("://").last().unwrap_or_default();
        let host = host.split('/').next().unwrap_or_default();
        let tip = tr("Asks {host} for its list. Nothing else is sent.");
        let tip = message(tip, "host", host);
        let button = widgets::tool_text(ui, c, "More templates");
        if button.on_hover_text(tip).clicked() {
            let ask = move || gallery::offers(&address);
            self.more.asking = Some(background(ui.ctx(), ask));
        }
    }

    /// One line for each template of the gallery, over the ones of this computer.
    fn offers(&mut self, ui: &mut Ui, c: &Config) {
        if let Some(answer) = self.more.asking.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.more.asking = None;
            self.more.offers = Some(answer);
        }
        if let Some(done) = self
            .more
            .importing
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            self.more.importing = None;
            match done {
                Ok(place) => {
                    self.templates = Template::all();
                    let found = self.templates.iter().position(|t| t.path == place);
                    self.chosen = found.unwrap_or(self.chosen);
                    self.error.clear();
                }
                Err(reason) => self.error = crate::privacy::message(&reason),
            }
        }
        let offers = match &self.more.offers {
            None => return,
            Some(Err(reason)) => {
                ui.colored_label(theme::palette(c).error, crate::privacy::message(reason));
                return;
            }
            Some(Ok(offers)) => offers,
        };
        ui.strong(tr("From the gallery"));
        if offers.is_empty() {
            ui.weak(tr("The gallery is empty."));
        }
        for offer in offers {
            ui.horizontal(|ui| {
                let button = |ui: &mut Ui| widgets::tool_text(ui, c, "Import");
                let is_free = self.more.importing.is_none();
                if ui.add_enabled_ui(is_free, button).inner.clicked() {
                    let (address, offer) = (c.template_index.trim().to_owned(), offer.clone());
                    let work = move || gallery::import(&address, &offer, &templates::folder());
                    self.more.importing = Some(background(ui.ctx(), work));
                }
                ui.label(tr(&offer.name));
                ui.add(egui::Label::new(RichText::new(tr(&offer.about)).weak()).truncate());
            });
        }
        ui.add_space(12.);
        ui.strong(tr("On this computer"));
        ui.add_space(4.);
    }

    fn form(&mut self, ui: &mut Ui, c: &Config) -> bool {
        let Some(template) = self.templates.get(self.chosen).cloned() else {
            return false;
        };
        let soft = theme::palette(c).soft;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        ui.heading(tr(&template.name));
        ui.weak(tr(&template.about));
        ui.add_space(14.);
        ui.label(RichText::new(tr("Name")).small().color(soft));
        let is_enter = self.name_field(ui, f32::INFINITY);
        ui.add_space(8.);
        ui.label(RichText::new(tr("Location")).small().color(soft));
        ui.horizontal(|ui| self.place_field(ui, c));
        let path = RichText::new(self.target(&template));
        ui.label(path.small().color(theme::palette(c).muted));
        if !self.error.is_empty() {
            super::dialogs::modal_callout(ui, c, true, |ui| {
                ui.label(&self.error);
            });
        }
        ui.add_space(8.);
        super::shell::wide_button(ui, c, "Create project").clicked() || is_enter
    }

    /// The same in two lines, which leave the room to the templates.
    fn short_form(&mut self, ui: &mut Ui, c: &Config) -> bool {
        let Some(template) = self.templates.get(self.chosen).cloned() else {
            return false;
        };
        let p = theme::palette(c);
        let mut is_enter = false;
        ui.add_space(8.);
        ui.horizontal(|ui| {
            is_enter = self.name_field(ui, ui.available_width() * 0.35);
            self.place_field(ui, c);
        });
        let line = Layout::right_to_left(Align::Center);
        let size = vec2(ui.available_width(), unit(c, 32.));
        let clicked = ui.allocate_ui_with_layout(size, line, |ui| {
            let button = widgets::primary(ui, c, "Create project");
            let (text, color) = match self.error.is_empty() {
                true => (self.target(&template), p.muted),
                false => (self.error.clone(), p.error),
            };
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let text = RichText::new(&text).small().color(color);
                ui.add(egui::Label::new(text).truncate());
            });
            button.clicked()
        });
        clicked.inner || is_enter
    }

    /// The main file that would be written.
    fn target(&self, template: &Template) -> String {
        let main = Path::new("main").with_extension(template.format.extension());
        let main = self.place.join(self.name.trim()).join(main);
        crate::privacy::shown(main)
    }

    /// Whether Enter was pressed in it.
    fn name_field(&mut self, ui: &mut Ui, width: f32) -> bool {
        let field = egui::TextEdit::singleline(&mut self.name)
            .id_salt("project_name")
            .hint_text(tr("Name"))
            .margin(FIELD)
            .desired_width(width);
        ui.add(field).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
    }

    fn place_field(&mut self, ui: &mut Ui, c: &Config) {
        let mut place = self.place.display().to_string();
        let width = ui.available_width() - unit(c, 32.) - 8.;
        let edit = widgets::path_field(ui, "project_place", &mut place, |field| {
            field
                .hint_text(tr("Location"))
                .margin(FIELD)
                .desired_width(width)
        });
        if edit.changed() {
            self.place = place.into();
        }
        if super::shell::icon_button(ui, c, "folder", tr("Select folder"), false).clicked()
            && let Some(dialog) = crate::desktop::file_dialog()
            && let Some(folder) = dialog.set_directory(&self.place).pick_folder()
        {
            self.place = folder;
            self.name = self.free_name();
        }
    }

    /// Says why what was asked did not work.
    pub fn fail(&mut self, error: String) {
        self.error = error;
    }
}

/// What shows of the scene of a style around the cards.
const EDGE: f32 = 8.;
/// Inside the fields of a new project.
const FIELD: Vec2 = vec2(10., 7.);

/// The folder where a project is born: Documents, or the home one.
fn documents() -> PathBuf {
    let base = dirs::document_dir().or_else(dirs::home_dir);
    base.unwrap_or_default().join("texterm")
}

fn headline(ui: &mut Ui, c: &Config, text: &str) {
    let font = fonts::strong(ui.ctx(), c.ui_font_size * 25. / 13.);
    ui.label(RichText::new(tr(text)).font(font));
    ui.add_space(12.);
}

fn card_radius(c: &Config) -> f32 {
    f32::from(styles::active(c).button_radius(c)) * 10. / 6.
}

/// Where a program is. Looks again every few seconds: the person may be installing one
/// now.
fn found(ui: &Ui, name: &str, c: &Config) -> Option<PathBuf> {
    let find = |name: &str| match name {
        "LaTeX" => settings_modal::tex_folder(c),
        "Typst" => crate::programs::find("typst", &c.typst_program),
        _ => crate::programs::find("pandoc", &c.pandoc_program),
    };
    let id = egui::Id::new(("home_found", name));
    let now = ui.input(|i| i.time);
    let known = ui.data(|d| d.get_temp::<(f64, Option<PathBuf>)>(id));
    if let Some((time, path)) = known
        && now - time < 10.
    {
        return path;
    }
    let path = find(name);
    ui.data_mut(|d| d.insert_temp(id, (now, path.clone())));
    path
}

/// The programs that make the PDF of the formats turned on, and where they come from.
fn programs(c: &Config) -> impl Iterator<Item = (&'static str, &'static str)> {
    [
        (Module::Latex, "LaTeX", "https://tug.org/texlive"),
        (Module::Typst, "Typst", "https://typst.app/open-source"),
        (
            Module::MarkdownPdf,
            "Pandoc",
            "https://pandoc.org/installing.html",
        ),
    ]
    .into_iter()
    .filter(|(module, ..)| c.has(*module))
    .map(|(_, name, url)| (name, url))
}

enum Row {
    Open,
    Remove,
}

fn project_row(ui: &mut Ui, c: &Config, own: &Recent, covers: &mut Covers) -> Option<Row> {
    let p = theme::palette(c);
    let height = unit(c, 72.);
    let width = ui.available_width() - 10.;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let is_there = own.path.exists();
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 8., hover_fill(p));
    }
    let picture = Rect::from_min_size(rect.min + vec2(8., 8.), vec2(82., height - 16.));
    paint_cover(
        ui,
        c,
        picture,
        covers.get(&own.path, pixels(ui, picture.width())),
        "folder",
        6.,
    );
    let left = picture.right() + 16.;
    let right = rect.right() - 48.;
    let middle = rect.center().y;
    let small = egui::TextStyle::Small.resolve(ui.style());
    let since = ui.painter().text(
        pos2(right, middle - 9.),
        Align2::RIGHT_CENTER,
        ago(own.opened),
        small.clone(),
        p.soft,
    );
    let name = own.path.file_name().unwrap_or(own.path.as_os_str());
    let title = fonts::medium(ui.ctx(), c.ui_font_size * 14. / 13.);
    let ink = if is_there { p.fg } else { p.muted };
    let room = since.left() - left - 16.;
    line(
        ui,
        pos2(left, middle - 9.),
        &name.to_string_lossy(),
        title,
        ink,
        room,
    );
    let folder = crate::privacy::shown(&own.path);
    let folder = if is_there {
        folder
    } else {
        format!("{}: {folder}", tr("Folder not found"))
    };
    line(
        ui,
        pos2(left, middle + 11.),
        &folder,
        small,
        p.muted,
        right - left,
    );
    let place = Rect::from_center_size(rect.right_center() - vec2(24., 0.), Vec2::splat(28.));
    let mut more = ui.new_child(UiBuilder::new().max_rect(place));
    let more = super::shell::title_button(&mut more, c, "more", tr("More options"), false);
    let mut chosen = (response.clicked() && is_there).then_some(Row::Open);
    let labels = [
        "Open",
        "Show in the file manager",
        "Copy path",
        "Remove from the list",
    ];
    let mut menu = |ui: &mut Ui| {
        widgets::popup_width(ui, &labels);
        for (i, label) in labels.into_iter().enumerate() {
            let needs_folder = i < 2;
            let row = ui.add_enabled_ui(is_there || !needs_folder, |ui| widgets::item(ui, label));
            if !row.inner.clicked() {
                continue;
            }
            match i {
                0 => chosen = Some(Row::Open),
                1 => drop(crate::desktop::reveal(&own.path)),
                2 => ui.ctx().copy_text(own.path.display().to_string()),
                _ => chosen = Some(Row::Remove),
            }
            ui.close();
        }
    };
    widgets::dropdown(&more).show(|ui| menu(ui));
    response.context_menu(|ui| menu(ui));
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name.to_string_lossy())
    });
    chosen
}

/// A text of one line centered at `at`, with an ellipsis if it does not fit.
fn line(ui: &Ui, at: egui::Pos2, text: &str, font: FontId, color: Color32, width: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.));
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(at - vec2(0., galley.size().y / 2.), galley, color);
}

/// The cover in the rectangle, with the top of the page in sight, or an icon.
fn paint_cover(
    ui: &Ui,
    c: &Config,
    space: Rect,
    cover: Option<egui::TextureHandle>,
    icon: &str,
    radius: f32,
) {
    let p = theme::palette(c);
    let ground = p.bg.to_opaque().lerp_to_gamma(p.fg, 0.06);
    ui.painter().rect_filled(space, radius, ground);
    let Some(cover) = cover else {
        icons::paint(ui.painter(), space, icon, 24., p.muted);
        return;
    };
    let size = cover.size_vec2();
    let margin = space.width() * MARGIN;
    let page = size * ((space.width() - 2. * margin) / size.x);
    let top = ((space.height() - page.y) / 2.).max(margin * 0.8);
    let corner = space.min + vec2(margin, top);
    let clip = space.shrink2(vec2(0., 1.)).intersect(ui.clip_rect());
    let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    ui.painter().with_clip_rect(clip).image(
        cover.id(),
        Rect::from_min_size(corner, page),
        whole,
        Color32::WHITE,
    );
}

fn template_card(
    ui: &mut Ui,
    c: &Config,
    template: &Template,
    cover: Option<egui::TextureHandle>,
    width: f32,
    is_on: bool,
) -> egui::Response {
    let p = theme::palette(c);
    let caption = unit(c, 38.);
    let picture = (width * 0.72).round();
    let size = vec2(width, picture + caption);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let radius = card_radius(c);
    let is_hot = response.hovered() || response.has_focus();
    ui.painter().rect_filled(rect, radius, p.frame);
    if is_hot {
        ui.painter().rect_filled(rect, radius, hover_fill(p));
    }
    let space = Rect::from_min_size(rect.min, vec2(width, picture)).shrink(1.);
    let icon = match template.format {
        Format::Latex => "tex",
        Format::Typst => "typst",
        _ => "markdown",
    };
    paint_cover(ui, c, space, cover, icon, radius - 1.);
    let base = rect.left_bottom() + vec2(12., -caption / 2.);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let format = ui.painter().text(
        base + vec2(width - 24., 0.),
        Align2::RIGHT_CENTER,
        template.format.name(),
        small,
        p.muted,
    );
    let font = egui::TextStyle::Button.resolve(ui.style());
    let room = format.left() - base.x - 8.;
    line(ui, base, tr(&template.name), font, p.fg, room);
    let ring = match (is_on, is_hot) {
        (true, _) => (2., p.hot),
        (_, true) => (1., p.strong),
        _ => (1., p.border),
    };
    ui.painter()
        .rect_stroke(rect, radius, ring, StrokeKind::Inside);
    response.widget_info(|| {
        let name = tr(&template.name);
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, is_on, name)
    });
    response
}

/// First steps: the style, the editing mode, the programs, the modules and the shortcuts
/// worth knowing on the first day.
fn recent_link(ui: &mut Ui, path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    ui.add(egui::Button::selectable(false, name.as_ref()).truncate())
        .on_hover_text(crate::privacy::shown(path))
        .clicked()
}

fn start(ui: &mut Ui, c: &mut Config, s: &Strings, keys: &Bindings, home: &Home) -> Option<Go> {
    let mut go = None;
    headline(ui, c, "Getting started");
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 12.).min(720.));
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            let look = c.clone();
            let part = |ui: &mut Ui, title: &str, body: &mut dyn FnMut(&mut Ui)| {
                styles::active(&look).section(ui, &look, tr(title), body);
            };
            if home.recent.iter().any(|r| r.path.is_dir()) {
                ui.strong(tr("Recent projects"));
                ui.horizontal_wrapped(|ui| {
                    for r in home.recent.iter().filter(|r| r.path.is_dir()).take(5) {
                        if recent_link(ui, &r.path) {
                            go = Some(Go::Project(r.path.clone()));
                        }
                    }
                });
            }
            if !home.temporary.is_empty() {
                ui.strong(tr("Recent temporary files"));
                ui.horizontal_wrapped(|ui| {
                    for p in home.temporary.iter().take(5) {
                        if recent_link(ui, p) {
                            go = Some(Go::File(p.clone()));
                        }
                    }
                });
            }
            part(ui, "Interface style", &mut |ui| style_cards(ui, c));
            part(ui, "Editing", &mut |ui| {
                let now = usize::from(c.editor_mode == "vim");
                let height = unit(c, 28.);
                let look = c.clone();
                if let Some(i) = segmented(
                    ui,
                    &look,
                    "mode",
                    &[("Standard", ""), ("Vim", "")],
                    now,
                    height,
                ) {
                    c.editor_mode = ["standard", "vim"][i].into();
                }
                settings_modal::theme_picker(ui, c, s);
            });
            part(ui, "Programs that produce the PDF", &mut |ui| {
                for (name, url) in programs(c) {
                    program(ui, c, name, found(ui, name, c), url);
                }
                if c.has(Module::Latex) {
                    settings_modal::toolchain_picker(ui, c, s);
                }
            });
            part(ui, "Modules", &mut |ui| {
                for module in [
                    Module::Latex,
                    Module::Typst,
                    Module::Markdown,
                    Module::Git,
                    Module::Ai,
                    Module::Collab,
                ] {
                    settings_modal::module_toggle(ui, c, module);
                }
                ui.weak(tr(
                    "An inactive module has no controls in the interface. The full list is in Settings > Modules.",
                ));
            });
            part(ui, "Main shortcuts", &mut |ui| {
                function_keys(ui, &look, s, keys);
                ui.add_space(6.);
                for action in [
                    Action::Palette,
                    Action::Quick,
                    Action::Tree,
                    Action::TogglePreview,
                    Action::SaveVersion,
                    Action::Settings,
                ] {
                    let chord = keys.active_chord(action, false);
                    let chord = chord.split('|').next().unwrap_or_default().trim();
                    if action.is_awake(look.modules) && !chord.is_empty() {
                        shortcut(ui, &look, action.label(s), chord);
                    }
                }
            });
        });
    go
}

/// F1 to F11 in three groups, as on the keyboard, each with the command it has now.
fn function_keys(ui: &mut Ui, c: &Config, s: &Strings, keys: &Bindings) {
    let of_key = |key: &str| {
        let mut all = COMMANDS.iter().filter(|a| a.is_awake(c.modules));
        all.find(|a| {
            keys.active_chord(**a, false)
                .split('|')
                .any(|k| k.trim() == key)
        })
    };
    let show = |ui: &mut Ui, group: std::ops::RangeInclusive<u8>| {
        ui.spacing_mut().item_spacing.y = 0.;
        for key in group.map(|n| format!("F{n}")) {
            if let Some(action) = of_key(&key) {
                key_line(ui, c, &key, action.label(s));
            }
        }
    };
    let groups = [1..=4, 5..=8, 9..=11];
    if ui.available_width() < unit(c, 480.) {
        for group in groups {
            show(ui, group);
            ui.add_space(6.);
        }
        return;
    }
    ui.columns(3, |columns| {
        for (ui, group) in columns.iter_mut().zip(groups) {
            show(ui, group);
        }
    });
}

/// `F5  Compile`.
fn key_line(ui: &mut Ui, c: &Config, key: &str, label: &str) {
    let p = theme::palette(c);
    let size = vec2(ui.available_width(), c.ui_font_size * 1.6);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let at = rect.left_center();
    let left = c.ui_font_size * 2.4;
    let strong = egui::TextStyle::Button.resolve(ui.style());
    line(ui, at, key, strong, p.accent, left);
    let label = tr(label).trim_end_matches("...");
    let room = rect.width() - left;
    line(ui, at + vec2(left, 0.), label, font, p.fg, room);
}

/// A program: where it is, or where it comes from.
fn program(ui: &mut Ui, c: &Config, name: &str, found: Option<PathBuf>, url: &str) {
    let p = theme::palette(c);
    let height = ui.spacing().interact_size.y;
    ui.horizontal(|ui| {
        ui.set_min_height(height);
        let (color, mark) = match found.is_some() {
            true => (p.success, "[ok]"),
            false => (p.warning, "[--]"),
        };
        if styles::active(c).is_terminal() {
            ui.label(RichText::new(mark).color(color));
        } else {
            let (dot, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.5, color);
        }
        ui.label(name);
        if let Some(path) = found {
            let path = RichText::new(crate::privacy::shown(path)).small();
            ui.add(egui::Label::new(path.color(p.muted)).truncate());
        } else {
            ui.label(RichText::new(tr("Not installed")).color(p.soft));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::tool_text(ui, c, "Official download page").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            });
        }
    });
}

fn shortcut(ui: &mut Ui, c: &Config, label: &str, chord: &str) {
    let p = theme::palette(c);
    let size = vec2(ui.available_width(), c.ui_font_size * 1.6);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let label = tr(label).trim_end_matches("...");
    let font = egui::TextStyle::Body.resolve(ui.style());
    line(
        ui,
        rect.left_center(),
        label,
        font.clone(),
        p.fg,
        rect.width() * 0.6,
    );
    let at = rect.right_center();
    ui.painter()
        .text(at, Align2::RIGHT_CENTER, chord, font, p.soft);
}

/// The styles as miniatures of the window, each in the colors of its theme.
fn style_cards(ui: &mut Ui, c: &mut Config) {
    let p = theme::palette(c);
    let names = styles::names();
    let gap = 12.;
    let columns = (((ui.available_width() + gap) / 160.) as usize).clamp(2, 6);
    let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
    let mut chosen = None;
    ui.spacing_mut().item_spacing = Vec2::splat(gap);
    for row in names.chunks(columns) {
        ui.horizontal(|ui| {
            for id in row {
                let look = styles::look(id);
                let name = look.map_or_else(|| id.to_uppercase(), |look| look.name.into());
                let own = styles::named(id);
                let ([dark, light], is_light) = own.themes();
                let colors = theme::find(if is_light { light } else { dark }).unwrap_or(p);
                let picture = width * 0.56;
                let size = vec2(width, picture + unit(c, 28.));
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                let space = Rect::from_min_size(rect.min, vec2(width, picture));
                paint_window(ui.painter(), space, &own, colors);
                let corners = [true; 4];
                let round = card_radius(c);
                ui.painter()
                    .add(widgets::corner_masks(space, round, |_| p.bg, corners));
                let is_on = c.ui_style == *id;
                let ring = match (is_on, response.hovered()) {
                    (true, _) => (2., p.hot),
                    (_, true) => (1., p.muted),
                    _ => (1., p.border),
                };
                ui.painter()
                    .rect_stroke(space, card_radius(c), ring, StrokeKind::Inside);
                let style = if is_on {
                    egui::TextStyle::Button
                } else {
                    egui::TextStyle::Body
                };
                let at = rect.center_bottom() - vec2(0., unit(c, 11.));
                let font = style.resolve(ui.style());
                ui.painter()
                    .text(at, Align2::CENTER_CENTER, &name, font, p.fg);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, is_on, &name)
                });
                if response.clicked() && !is_on {
                    chosen = Some(id.clone());
                }
            }
        });
    }
    if let Some(id) = chosen {
        let old = std::mem::replace(&mut c.ui_style, id);
        styles::switch(c, &old);
    }
}

/// A small window of a style in its own colours: the bar, the tree and the text.
fn paint_window(painter: &egui::Painter, rect: Rect, style: &styles::Style, p: Palette) {
    use styles::graphic::{Bar, Brush, Touch};
    let painter = &painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let b = Brush { painter, p };
    let skin = style.skin();
    let gap = skin.look().gap * 0.5;
    painter.add(skin.window(painter.ctx(), p, rect, rect, p.frame));
    let bar = rect.with_max_y(rect.top() + if gap > 0. { 26. } else { rect.height() * 0.2 });
    skin.bar(b, bar, Bar::Top);
    let body = Rect::from_min_max(pos2(rect.left(), bar.bottom()), rect.max).shrink(gap.max(1.));
    let split = body.left() + body.width() * 0.3;
    let tree = body.with_max_x(split - gap / 2. - 0.5);
    let text = body.with_min_x(split + gap / 2. + 0.5);
    let radius = if gap > 0. {
        f32::from(skin.look().radius) * 0.5
    } else {
        0.
    };
    for (pane, fill) in [(tree, p.panel), (text, p.bg)] {
        painter.rect_filled(pane, radius, fill);
        let line = skin.pane_line(p);
        let line = egui::Stroke::new(line.width * 0.6, line.color);
        painter.rect_stroke(pane, radius, line, StrokeKind::Inside);
    }
    let button = Rect::from_center_size(
        pos2(rect.right() - 24., bar.top() + bar.height() * 0.4),
        vec2(30., 12.),
    );
    skin.button(b, button, styles::ButtonKind::Primary, Touch::Rest, 6.);
    let stripe = |x: f32, y: f32, width: f32, color| {
        let line = Rect::from_min_size(pos2(x, y), vec2(width, 2.5));
        painter.rect_filled(line, 1., color);
    };
    let step = body.height() / 6.;
    for (i, share) in [0.55, 0.7, 0.45].into_iter().enumerate() {
        let y = tree.top() + step * (i as f32 + 0.8);
        stripe(tree.left() + 6., y, tree.width() * share, p.soft);
    }
    let lines = [
        (0.3, p.command),
        (0.62, p.fg),
        (0.5, p.fg),
        (0.26, p.keyword),
        (0.56, p.fg),
    ];
    for (i, (share, color)) in lines.into_iter().enumerate() {
        let y = text.top() + step * (i as f32 + 0.8);
        stripe(text.left() + 8., y, text.width() * share, color);
    }
}

/// The margin of a cover at each side, of the width of its place.
const MARGIN: f32 = 0.1;

/// The width to ask for a cover shown in `space` points. egui shrinks a texture by skipping
/// pixels, and thin letters turn into dots: the image is made in the size of the screen, in
/// steps, so that resizing the window does not read it again each time.
fn pixels(ui: &Ui, space: f32) -> u32 {
    let width = space * (1. - 2. * MARGIN) * ui.ctx().pixels_per_point();
    (width as u32).div_ceil(64) * 64
}

/// The covers already read and the thread that reads the others.
#[derive(Default)]
struct Covers {
    /// `None` is in the queue, or has no cover.
    ready: HashMap<Wanted, Option<egui::TextureHandle>>,
    worker: Option<(mpsc::Sender<Wanted>, mpsc::Receiver<Read>)>,
}
/// Whose cover, and its width in pixels.
type Wanted = (PathBuf, u32);
type Read = (Wanted, Option<egui::ColorImage>);

impl Covers {
    fn get(&mut self, path: &Path, width: u32) -> Option<egui::TextureHandle> {
        let wanted = (path.to_owned(), width);
        if let Some(known) = self.ready.get(&wanted) {
            return known.clone();
        }
        self.ready.insert(wanted.clone(), None);
        let (ask, _) = self.worker.get_or_insert_with(|| {
            let (ask, asked) = mpsc::channel::<Wanted>();
            let (answer, answers) = mpsc::channel();
            std::thread::spawn(move || {
                for wanted in asked {
                    let picture = cover(&wanted.0, wanted.1);
                    if answer.send((wanted, picture)).is_err() {
                        break;
                    }
                }
            });
            (ask, answers)
        });
        let _ = ask.send(wanted);
        None
    }

    fn collect(&mut self, ctx: &egui::Context) {
        let Some((_, answers)) = &self.worker else {
            return;
        };
        for (wanted, picture) in answers.try_iter().collect::<Vec<_>>() {
            let options = egui::TextureOptions::LINEAR;
            let name = wanted.0.display().to_string();
            let texture = picture.map(|picture| ctx.load_texture(name, picture, options));
            self.ready.insert(wanted, texture);
        }
        // Who reads does not know the window: it looks again while the screen is open and
        // one is missing.
        if self.ready.values().any(Option::is_none) {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }
}

/// The picture of a folder (`cover.png`, or the first page of the main PDF) or of a loose
/// file (the picture or the PDF with the same name).
pub fn cover(path: &Path, width: u32) -> Option<egui::ColorImage> {
    let is_folder = path.is_dir();
    let pictures = if is_folder {
        ["cover.png", "cover.jpg", "cover.jpeg"].map(|name| path.join(name))
    } else {
        ["png", "jpg", "jpeg"].map(|extension| path.with_extension(extension))
    };
    if let Some(image) = pictures.iter().find_map(|file| image::open(file).ok()) {
        let height = width * image.height() / image.width().max(1);
        let image = match image.width() > width {
            true => image.thumbnail(width, height.max(1)),
            false => image,
        };
        let pixels = image.to_rgba8();
        let size = [pixels.width() as usize, pixels.height() as usize];
        return Some(egui::ColorImage::from_rgba_unmultiplied(size, &pixels));
    }
    let pdf = if is_folder {
        let main = crate::project::Project::open(path.to_owned())
            .ok()?
            .main_tex?;
        main.with_extension("pdf")
    } else {
        path.with_extension("pdf")
    };
    let pdf = crate::pdf_viewer::load(&pdf).ok()?;
    let mut page = crate::pdf_viewer::render(&pdf, 0, width as i32, None).ok()?;
    for pixel in &mut page.pixels {
        *pixel = Color32::WHITE.blend(*pixel);
    }
    Some(page)
}
