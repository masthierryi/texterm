//! Where an API key is typed, for the AI, Zotero and every other service.
//!
//! The idea: a key enters and does not come back. The field takes it, "Save" sends it to the
//! vault of the system (`services::vault`), and from then on the screen only says where it
//! is and offers to remove it. The settings file never sees it.
use super::widgets;
use crate::{
    config::Config,
    i18n::tr,
    vault::{self, State},
};
use egui::{Id, Ui};

#[cfg(windows)]
const IN_VAULT: &str = "Kept by Windows";
#[cfg(target_os = "macos")]
const IN_VAULT: &str = "Kept by the Keychain";
#[cfg(not(any(windows, target_os = "macos")))]
const IN_VAULT: &str = "Kept by the keyring";
const IN_VAULT_HELP: &str = "Encrypted by the system, outside the files of texterm";
const IN_MEMORY: &str = "Kept until the program closes";
const IN_MEMORY_HELP: &str =
    "This system has no keyring available, and texterm writes no key to a file";

/// `name` is the one of the vault; the text not yet saved lives in the memory of the screen.
pub fn show(ui: &mut Ui, config: &Config, name: &str) {
    ui.horizontal(|ui| match vault::state(name) {
        State::Unknown => vault::later(ui.ctx(), name, None),
        State::Waiting => {
            ui.spinner();
            ui.weak(tr("Waiting for the keyring"));
        }
        state @ (State::InVault | State::InMemory) => {
            let width = widgets::tool_width(ui, config, "Remove") + ui.spacing().item_spacing.x;
            let (place, help) = match state {
                State::InVault => (IN_VAULT, IN_VAULT_HELP),
                _ => (IN_MEMORY, IN_MEMORY_HELP),
            };
            let size = egui::vec2(ui.available_width() - width, widgets::row_height(ui));
            let left = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(size, left, |ui| {
                ui.set_min_width(size.x);
                let label = egui::Label::new(tr(place)).truncate();
                ui.add(label).on_hover_text(tr(help));
            });
            if widgets::tool_text(ui, config, "Remove").clicked() {
                vault::later(ui.ctx(), name, Some(String::new()));
            }
        }
        State::Missing => {
            let draft = Id::new(("key", name));
            let mut text = ui.data(|d| d.get_temp::<String>(draft).unwrap_or_default());
            let width = widgets::tool_width(ui, config, "Save") + ui.spacing().item_spacing.x;
            let field = widgets::field(ui, &mut text)
                .id_salt(draft)
                .password(true)
                .desired_width((ui.available_width() - width).max(0.));
            let field = ui.add(field);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let save = widgets::tool_text(ui, config, "Save").clicked() || enter;
            if save && !text.trim().is_empty() {
                vault::later(ui.ctx(), name, Some(std::mem::take(&mut text)));
            }
            ui.data_mut(|d| d.insert_temp(draft, text));
        }
    });
}
