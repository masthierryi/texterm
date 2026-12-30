//! The base of everything: files, settings, texts, themes and the rules of the formats.
//!
//! It is the first of the crates (core, editor, services, interface and the program), and
//! knows none of the others. Nothing here draws or waits for the network. Who reads the
//! project from the start begins with `format`, `project` and `config`.
pub mod bibtex;
pub mod calendar;
pub mod config;
pub mod desktop;
pub mod diff;
pub mod files;
pub mod format;
pub mod history;
pub mod i18n;
pub mod latex;
pub mod line_endings;
pub mod modules;
pub mod names;
pub mod network;
pub mod panels;
pub mod privacy;
pub mod programs;
pub mod project;
pub mod recent;
pub mod recipes;
pub mod sounds;
pub mod suggestions;
pub mod survey;
pub mod symbols;
pub mod temporary;
pub mod tex_paths;
pub mod theme;
pub mod typst_math;
pub mod workspace;
