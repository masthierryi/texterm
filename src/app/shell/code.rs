//! What Code arranges in its own way: the bar on top has the box that finds anything, and
//! the strip of tabs ends with the actions of the open file, with its path below.
//!
//! In: the open file and the width that the menu and the buttons of the window leave. Out:
//! the action that was clicked.
use super::*;

/// The menu stays on the left even when the letters are large.
const MENU: f32 = 32.;

impl Texterm {
    pub(super) fn code_toolbar(&mut self, ui: &mut Ui, show_menu: bool, asked: &mut Asked) {
        let bar = ui.max_rect();
        let right_edge = right_side(ui, &self.config, |ui| {
            let c = &self.config;
            let has_problems = c.show_problems_panel;
            self.bar_button(ui, "panel_bottom", Action::Problems, has_problems, asked);
            self.bar_button(ui, "panel_left", Action::Tree, c.show_project_tree, asked);
            let no_sidebar = !self.sees(Panel::LeftBar);
            self.panel_buttons(ui, no_sidebar, no_sidebar, asked);
            if !c.enable_editor_tabs || !self.sees(Panel::Tabs) {
                self.file_actions(ui, asked);
            }
        });
        let room = bar.with_max_x(right_edge - 8.);
        let most = MENU * self.config.ui_font_size;
        let left_edge = left_side(ui, &self.config.clone(), room, |ui| {
            self.menu_button(ui, show_menu, false, most);
        });
        self.command_center(ui, room.with_min_x(left_edge + 8.), asked);
    }

    /// The name of the project, in the middle of the window, which finds any command, file or
    /// symbol, and the two arrows that go through the open files.
    fn command_center(&self, ui: &mut Ui, room: Rect, asked: &mut Asked) {
        let c = &self.config;
        let p = crate::theme::palette(c);
        let arrows = unit(c, 58.);
        let bar = ui.max_rect();
        let width = (bar.width() * 0.32).min(600.).min(room.width() - arrows);
        if width < unit(c, 86.) {
            return;
        }
        let left = (bar.center().x - width / 2.)
            .max(room.left() + arrows)
            .min(room.right() - width);
        in_line(ui, room.with_min_x(left - arrows), |ui| {
            ui.spacing_mut().item_spacing.x = unit(c, 4.);
            for (back, icon) in [(true, "left"), (false, "right")] {
                self.bar_button(ui, icon, Action::CycleBuffer(back), false, asked);
            }
            let root = self.project.project_root.as_deref();
            let name = root
                .and_then(Path::file_name)
                .and_then(|name| name.to_str());
            let text = RichText::new(name.unwrap_or(tr("Search"))).small();
            let button = egui::Button::new(text.color(p.soft))
                .fill(p.raised)
                .stroke((1., p.strong))
                .truncate();
            let find = ui.add_sized([width, unit(c, 24.)], button);
            let tip = self.tip(Action::Quick, "Finds any command, file, section or text");
            if find.on_hover_text(tip).clicked() {
                asked.action = Some(Action::Quick);
            }
        });
    }

    /// The tabs, the actions of the file at their end, and its path below.
    pub(in crate::app) fn code_tabs(&mut self, ui: &mut Ui) {
        let c = self.config.clone();
        let p = crate::theme::palette(&c);
        let style = ui::styles::active(&c);
        let size = vec2(ui.available_width(), style.tab_height(&c));
        let (row, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let painter = ui.painter();
        painter.add(style.skin().tab_track(ui.ctx(), row, p));
        // With the main bar hidden, the buttons of the window are on this corner.
        let taken = ui::window_controls::overlap(ui.ctx(), row, &c);
        let layout = Layout::right_to_left(Align::Center);
        let place = row.with_max_x(row.right() - taken);
        let mut tools = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(layout));
        tools.spacing_mut().item_spacing.x = 2.;
        tools.add_space(5.);
        let mut asked = Asked::default();
        self.file_actions(&mut tools, &mut asked);
        let free = tools.available_rect_before_wrap();
        let mut tabs = ui.new_child(egui::UiBuilder::new().max_rect(free));
        tabs.set_clip_rect(ui.clip_rect().intersect(free));
        self.editor_tabs(&mut tabs);
        let size = vec2(row.width(), unit(&c, 20.));
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
            ui.add_space(10.);
            shell::breadcrumbs(ui, &c, &self.file_trail(), p.soft);
        });
        if let Some(action) = asked.action {
            self.toolbar_action(action, ui.ctx());
        }
    }

    fn file_actions(&self, ui: &mut Ui, asked: &mut Asked) {
        let c = &self.config;
        if self.active().kind != BufferKind::Document {
            return;
        }
        let is_running = self.build.is_some();
        let run = if is_running { "stop" } else { "play" };
        for (icon, action, is_on) in [
            (run, Action::Compile, is_running),
            ("eye", Action::TogglePreview, self.is_fast()),
            ("draft", Action::DraftRun, false),
            ("split", Action::TogglePdf, self.show_pdf),
            ("bolt", Action::CompileOnSave, c.auto_compile_on_save),
        ] {
            let compiles = [Action::Compile, Action::DraftRun, Action::CompileOnSave];
            let is_there = action.is_awake(c.modules)
                && action.fits(self.format())
                && (self.shows_compile() || !compiles.contains(&action));
            if !is_there || ui.available_width() < unit(c, 32.) {
                continue;
            }
            let tip = match action {
                Action::Compile if is_running => tr("Stop").into(),
                _ => self.tip(action, action.label(&self.strings)),
            };
            if shell::title_button(ui, c, icon, &tip, is_on).clicked() {
                asked.action = Some(action);
            }
        }
    }
}
