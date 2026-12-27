//! A moldura do estilo Code. O projeto leva à busca e a aba leva ao documento.
//! O menu e os controles da janela delimitam o espaço disponível para a busca.
//! Entram os painéis disponíveis e o arquivo aberto, saem ações do editor.
use super::*;
use ui::styles::graphic::unit;

impl Texterm {
    pub(super) fn command_center(&self, ui: &mut Ui, room: Rect) -> Option<Action> {
        let c = &self.config;
        let p = crate::theme::palette(c);
        let arrows = unit(c, 58.);
        let width = (ui.max_rect().width() * 0.32)
            .min(600.)
            .min(room.width() - arrows);
        if width < unit(c, 86.) {
            return None;
        }
        let x = ui.max_rect().center().x - width / 2.;
        let left = x.max(room.left() + arrows).min(room.right() - width);
        let area = room.with_min_x(left - arrows);
        let layout = Layout::left_to_right(Align::Center);
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(layout));
        bar.spacing_mut().item_spacing.x = unit(c, 4.);
        let mut chosen = None;
        for (back, icon) in [(true, "left"), (false, "right")] {
            let action = Action::CycleBuffer(back);
            let tip = self.tip(action, action.label(&self.strings));
            if shell::icon_button(&mut bar, c, icon, &tip, false).clicked() {
                chosen = Some(action);
            }
        }
        let folder = self.project.project_root.as_deref();
        let root = folder.and_then(Path::file_name);
        let name = root.and_then(|n| n.to_str()).unwrap_or(tr("Search"));
        let text = RichText::new(name).small().color(p.soft);
        let button = egui::Button::new(text)
            .fill(p.raised)
            .stroke((1., p.strong))
            .truncate();
        let search = bar.add_sized([width, unit(c, 24.)], button);
        let tip = self.tip(Action::Quick, "Finds any command, file or symbol");
        if search.on_hover_text(tip).clicked() {
            chosen = Some(Action::Quick);
        }
        chosen
    }

    pub(in crate::app) fn code_tabs(&mut self, ui: &mut Ui) {
        let c = &self.config;
        let p = crate::theme::palette(c);
        let height = ui::styles::active(c).tab_height(c);
        let (row, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
        ui.painter()
            .rect_filled(row, 0., p.panel.lerp_to_gamma(p.frame, 0.5));
        let layout = Layout::right_to_left(Align::Center);
        let mut tools = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(layout));
        tools.spacing_mut().item_spacing.x = 2.;
        tools.add_space(5.);
        let chosen = self.code_actions(&mut tools);
        let free = tools.available_rect_before_wrap();
        let mut tabs = ui.new_child(egui::UiBuilder::new().max_rect(free));
        tabs.set_clip_rect(ui.clip_rect().intersect(free));
        self.editor_tabs(&mut tabs);
        let size = vec2(row.width(), unit(&self.config, 20.));
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
            ui.add_space(10.);
            shell::breadcrumbs(ui, &self.config, &self.file_trail());
        });
        if let Some(action) = chosen {
            self.toolbar_action(action, ui.ctx());
        }
    }

    pub(super) fn code_actions(&self, tools: &mut Ui) -> Option<Action> {
        let c = &self.config;
        if self.active().kind != BufferKind::Document {
            return None;
        }
        let running = self.build.is_some();
        let run = if running { "stop" } else { "play" };
        let mut chosen = None;
        for (icon, action, lit) in [
            ("split", Action::TogglePdf, self.show_pdf),
            ("eye", Action::TogglePreview, self.is_fast()),
            (run, Action::Compile, running),
            ("bolt", Action::CompileOnSave, c.auto_compile_on_save),
        ] {
            if tools.available_width() < unit(c, 130.)
                || !action.is_awake(c.modules)
                || !action.fits(self.format())
            {
                continue;
            }
            let tip = if running && action == Action::Compile {
                tr("Stop").into()
            } else {
                self.tip(action, action.label(&self.strings))
            };
            if shell::title_button(tools, c, icon, &tip, lit).clicked() {
                chosen = Some(action);
            }
        }
        chosen
    }
}
