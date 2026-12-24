//! A aba "Modules": o único lugar que mostra o que dorme.
//!
//! Lê a tabela `modules::LIST` e desenha um botão por módulo, em grupos. O
//! que muda vai para o rascunho dos ajustes; quem acorda e adormece de fato é
//! `Texterm::set_config`, na hora de salvar, sem reiniciar o programa.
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
            "An inactive module uses no memory, runs no background work and has no controls in the interface. Changes take effect immediately after saving.",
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

/// O botão de um módulo. O último formato acordado não pode dormir.
pub(in crate::ui) fn module_toggle(ui: &mut Ui, c: &mut Config, module: Module) {
    let info = &LIST[module as usize];
    let is_last = c.modules.is_last_format(module);
    let sleeps_with = info.parent.filter(|parent| !c.has(*parent));
    let mut on = c.modules.is_set(module);
    let button = ui.add_enabled_ui(!is_last && sleeps_with.is_none(), |ui| {
        crate::ui::widgets::toggle(ui, info.name, &mut on);
    });
    if is_last {
        let why = "At least one of LaTeX, Typst and Markdown must remain active.";
        button.response.on_disabled_hover_text(tr(why));
    }
    if on != c.modules.is_set(module) {
        c.modules.set(module, on);
    }
}
