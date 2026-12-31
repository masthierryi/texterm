//! Asks how the person wants to be called, before the first time others see it.
//!
//! The idea: a suggestion and a session show a name to other people, and it is never taken
//! from the computer. While the settings have none, what was asked waits for an answer here.
//! In: what waits. Out: the name in the settings, and what waited goes on.
use super::*;
use crate::i18n::tr;

/// What goes on after the name.
#[derive(Clone, Copy)]
pub(super) enum After {
    Suggest,
    Host,
    Join(ui::collaboration::Dialog),
}

pub(super) struct Naming {
    pub(super) name: String,
    then: After,
}

fn is_name(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

impl Texterm {
    /// Whether the name is missing, and then its window opens.
    pub(super) fn asks_name(&mut self, then: After) -> bool {
        let config = self.settings.as_ref().unwrap_or(&self.config);
        let is_missing = !is_name(&config.display_name);
        if is_missing {
            let name = String::new();
            self.naming = Some(Naming { name, then });
        }
        is_missing
    }

    pub(super) fn naming_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(naming) = &mut self.naming else {
            return;
        };
        let modal = modal_shell(ctx, &self.config, "naming", "Display name", |ui| {
            let text = "The others see this name in suggestions and in sessions. It stays in Settings > Collaboration, and nothing is taken from the computer.";
            ui.add(egui::Label::new(tr(text)).wrap());
            let field = ui::widgets::field(ui, &mut naming.name)
                .char_limit(24)
                .desired_width(f32::INFINITY);
            let field = ui.add(field);
            if ctx.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }
            let is_ready = is_name(&naming.name);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let choice = Footer {
                cancel: &self.strings.cancel,
                primary: "Continue",
                blocked: !is_ready,
                ..Default::default()
            }
            .modal_footer(ui, &self.config);
            match enter && is_ready {
                true => Some(Choice::Primary),
                false => choice,
            }
        });
        let is_closed = modal.should_close();
        match modal.inner {
            Some(Choice::Primary) => self.finish_naming(ctx),
            None if !is_closed => {}
            _ => self.naming = None,
        }
    }

    pub(super) fn finish_naming(&mut self, ctx: &Context) {
        let Some(Naming { name, then }) = self.naming.take() else {
            return;
        };
        let name = name.trim().to_owned();
        if let Some(draft) = &mut self.settings {
            draft.display_name.clone_from(&name);
        }
        let mut config = self.config.clone();
        config.display_name = name;
        self.persist(config, ctx);
        if self.notices.is_some() {
            return;
        }
        match then {
            After::Suggest => self.suggest(),
            After::Host => self.start_session(ctx),
            After::Join(dialog) => self.join_session(dialog),
        }
    }

    /// Opens the window that enters the session of someone else.
    pub(super) fn join_session(&mut self, dialog: ui::collaboration::Dialog) {
        if self.asks_name(After::Join(dialog)) {
            return;
        }
        let name = &self.config.display_name;
        self.collaboration.name.clone_from(name);
        self.invite_visible = false;
        self.collaboration.dialog = Some(dialog);
        self.collaboration.error = None;
    }
}
