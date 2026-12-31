//! The "Modules" tab: the only place that shows what sleeps.
//!
//! Reads the `modules::LIST` table and draws a button for each module, in groups. What
//! changes goes to the draft of the settings; who actually wakes and puts to sleep is
//! `Texterm::set_config`, on saving, without restarting the program.
use super::*;
use crate::modules::LIST;

pub(super) fn show(ui: &mut Ui, c: &mut Config) {
    let p = c.clone();
    let mut groups: Vec<&str> = vec![];
    for info in &LIST {
        if !groups.contains(&info.group) {
            groups.push(info.group);
        }
    }
    if query(ui).is_empty() {
        ui.weak(tr(
            "An inactive module runs no background work and has no controls in the interface. The memory of an idle window barely changes, because a module is only loaded when first used. Changes take effect immediately after saving.",
        ));
    }
    for group in groups {
        card(ui, &p, group, |ui| {
            for info in LIST.iter().filter(|info| info.group == group) {
                if !visible(ui, info.name) {
                    continue;
                }
                let indent = if info.parent.is_some() { 22. } else { 0. };
                ui.horizontal(|ui| {
                    ui.add_space(indent);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        module_toggle(ui, c, info.module);
                        if query(ui).is_empty() {
                            ui.add(
                                egui::Label::new(egui::RichText::new(tr(info.help)).weak()).wrap(),
                            );
                        }
                    });
                });
            }
        });
    }
}

/// The button of a module. The last format awake cannot sleep.
pub(in crate::ui) fn module_toggle(ui: &mut Ui, c: &mut Config, module: Module) {
    let info = &LIST[module as usize];
    let is_last = c.modules.is_last_format(module);
    let sleeps_with = info.parent.filter(|parent| !c.has(*parent));
    let mut on = c.modules.is_set(module);
    let button = ui.add_enabled_ui(!is_last && sleeps_with.is_none(), |ui| {
        crate::ui::widgets::toggle(ui, info.name, &mut on);
    });
    if is_last {
        let why = match module {
            Module::Fast => "Fast Mode is the only active view of the only active format.",
            _ => "At least one of LaTeX, Typst and Markdown must remain active.",
        };
        button.response.on_disabled_hover_text(tr(why));
    }
    if on != c.modules.is_set(module) {
        c.modules.set(module, on);
    }
}
