//! The people with access to the repository, inside the Git panel.
//!
//! The idea: closed until someone opens it, because opening it asks the server. One line for
//! each person, with the role in the words of the server; who did not answer the invitation
//! yet says so. Removing takes a second click in the same place. In and out: `People`, which
//! does the requests (`services::integrations::forge`).
use super::{dialogs, key_field, shell, widgets};
use crate::{
    config::Config,
    i18n::tr,
    integrations::forge::{Kind, People, Role},
    theme,
    vault::{self, State},
};
use egui::{Label, RichText, Ui};

const ROLES: [(&str, Role); 3] = [
    ("Read", Role::Read),
    ("Write", Role::Write),
    ("Administer", Role::Admin),
];

pub fn show(ui: &mut Ui, people: &mut People, c: &Config) {
    if people.forge.is_none() {
        return;
    }
    let is_waiting = people.is_waiting();
    egui::CollapsingHeader::new(tr("People with access"))
        .default_open(false)
        .show(ui, |ui| {
            let Some(forge) = people.forge.clone() else {
                return;
            };
            let key = forge.key_name();
            ui.horizontal_wrapped(|ui| {
                dialogs::badge(ui, c, &forge.host);
                ui.weak(&forge.path);
            });
            let has_token = matches!(vault::state(&key), State::InVault | State::InMemory);
            if !has_token {
                let (page, how) = forge.token_page();
                ui.add(Label::new(RichText::new(tr(how)).weak()).wrap());
                if widgets::tool_text(ui, c, "Create a token").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(page));
                }
                key_field::show(ui, c, &key);
                people.list = None;
                return;
            }
            if people.list.is_none() && !is_waiting {
                people.act(ui.ctx(), |_| Ok(()));
            }
            ui.add_enabled_ui(!is_waiting, |ui| {
                list(ui, people, c);
                invitation(ui, people, c, forge.kind);
            });
            ui.horizontal(|ui| {
                ui.weak(tr("Token"));
                key_field::show(ui, c, &key);
            });
            if is_waiting {
                ui.spinner();
            }
        });
}

fn list(ui: &mut Ui, people: &mut People, c: &Config) {
    let p = theme::palette(c);
    if let Some(reason) = &people.refused {
        ui.colored_label(p.error, crate::privacy::message(reason));
    }
    let list = match &people.list {
        Some(Ok(list)) => list.clone(),
        Some(Err(reason)) => {
            ui.colored_label(p.error, crate::privacy::message(reason));
            if widgets::tool_text(ui, c, "Try again").clicked() {
                people.list = None;
            }
            return;
        }
        None => return,
    };
    for (i, person) in list.into_iter().enumerate() {
        ui.horizontal(|ui| {
            ui.add(Label::new(&person.name).truncate());
            dialogs::tag(ui, c, &person.role, p.soft, false);
            if person.is_pending {
                dialogs::tag(ui, c, tr("Invited"), p.warning, false);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if people.leaving != Some(i) {
                    if widgets::tool_text(ui, c, "Remove").clicked() {
                        people.leaving = Some(i);
                    }
                    return;
                }
                if widgets::tool_text(ui, c, "Cancel").clicked() {
                    people.leaving = None;
                }
                let sure = widgets::tinted_choice_button(
                    ui,
                    c,
                    tr("Confirm removal"),
                    false,
                    Some(p.error),
                );
                if sure.clicked() {
                    people.act(ui.ctx(), move |forge| forge.remove(&person));
                }
            });
        });
    }
}

fn invitation(ui: &mut Ui, people: &mut People, c: &Config, kind: Option<Kind>) {
    ui.horizontal_wrapped(|ui| {
        let hint = match kind {
            Some(Kind::GitLab) => "User name or e-mail",
            _ => "User name",
        };
        let field = widgets::field(ui, &mut people.name);
        ui.add(field.hint_text(tr(hint)).desired_width(200.));
        let names = ROLES.map(|(name, _)| (name, ""));
        let height = widgets::row_height(ui);
        if let Some(role) = shell::segmented(ui, c, "role", &names, people.role, height) {
            people.role = role;
        }
        let is_ready = !people.name.trim().is_empty();
        let button = |ui: &mut Ui| widgets::primary(ui, c, "Invite");
        if ui.add_enabled_ui(is_ready, button).inner.clicked() {
            let (who, role) = (people.name.clone(), ROLES[people.role].1);
            people.act(ui.ctx(), move |forge| forge.invite(&who, role));
        }
    });
    if kind == Some(Kind::GitHub) {
        let text = "In a personal GitHub repository everyone invited may write. Roles are for repositories of an organization.";
        ui.add(Label::new(RichText::new(tr(text)).weak()).wrap());
    }
}
