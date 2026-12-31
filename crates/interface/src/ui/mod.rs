//! The pieces of the window.
//!
//! `styles` says the color, the radius and the measure of each piece; `widgets`, `shell`
//! and `dialogs` are the pieces that repeat; the rest is one screen for each file. A
//! screen chooses neither color nor measure: it asks for the piece.
pub mod ai_panel;
pub mod collaboration;
pub mod dialogs;
pub mod diff_view;
pub mod file_icons;
pub mod find;
pub mod finder;
pub mod fonts;
pub mod git_modal;
pub mod help_modals;
pub mod history_modal;
pub mod home;
pub mod icons;
pub mod image_conflict;
pub mod key_field;
pub mod keybinds_modal;
pub mod matching;
pub mod menu_bar;
pub mod outline;
pub mod pdf_cheatsheet_modal;
pub mod people;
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
pub mod widgets;
pub mod window_controls;
pub use find::Find;
