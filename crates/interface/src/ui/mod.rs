pub mod ai_panel;
pub mod collaboration;
pub mod dialogs;
pub mod diff_view;
pub mod file_icons;
pub mod finder;
pub mod fonts;
pub mod git_modal;
pub mod help_modals;
pub mod history_modal;
pub mod icons;
pub mod image_conflict;
pub mod keybinds_modal;
pub mod menu_bar;
pub mod pdf_cheatsheet_modal;
pub mod problems_panel;
pub mod project_tree;
pub mod settings_modal;
pub mod shell;
pub mod snippets_modal;
pub mod split;
pub mod status_bar;
pub mod styles;
pub mod tabs;
pub mod themes;
pub mod tools;
pub mod welcome;
pub mod widgets;
pub mod window_controls;
use crate::i18n::Strings;
use egui::Ui;
#[derive(Default)]
pub struct Find {
    query: String,
    replacement: String,
    focused: bool,
}
impl Find {
    pub fn had_focus(ctx: &egui::Context) -> bool {
        ctx.memory(|m| {
            m.had_focus_last_frame(egui::Id::new("find_query"))
                || m.had_focus_last_frame(egui::Id::new("find_replacement"))
        })
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        b: &mut crate::editor::buffer::DocumentBuffer,
        s: &Strings,
        reveal: &mut bool,
        config: &crate::config::Config,
    ) -> bool {
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            let query = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(egui::Id::new("find_query"))
                    .hint_text(&s.find)
                    .desired_width(125.),
            );
            if !self.focused {
                query.request_focus();
                self.focused = true;
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.replacement)
                    .id(egui::Id::new("find_replacement"))
                    .hint_text(&s.replace)
                    .desired_width(125.),
            );
            let next = widgets::tool_text(ui, config, &s.next_match).clicked()
                || query.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let replace = widgets::tool_text(ui, config, &s.replace).clicked();
            let all = widgets::tool_text(ui, config, &s.replace_all).clicked();
            close = widgets::tool_text(ui, config, &s.close).clicked();
            if self.query.is_empty() {
                return;
            }
            if all {
                let text = b.rope().to_string().replace(&self.query, &self.replacement);
                b.replace(0..b.len(), &text);
                *reveal = true;
            } else if next || replace || query.changed() {
                if replace && b.rope().slice(b.selected()) == self.query.as_str() {
                    b.replace(b.selected(), &self.replacement);
                }
                let text = b.rope().to_string();
                let start =
                    b.rope()
                        .char_to_byte(if query.changed() { 0 } else { b.selected().end });
                if let Some(pos) = text[start..]
                    .find(&self.query)
                    .map(|i| i + start)
                    .or_else(|| text.find(&self.query))
                {
                    b.move_to(b.rope().byte_to_char(pos), false);
                    b.move_to(b.rope().byte_to_char(pos + self.query.len()), true);
                    *reveal = true;
                } else {
                    b.selection = None;
                }
                if !query.has_focus() {
                    query.request_focus();
                }
            }
        });
        close
    }
}
