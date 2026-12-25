//! A base de tudo: arquivos, configurações, textos, temas e as regras dos formatos.
//!
//! É o primeiro dos crates (core, editor, services, interface e o programa), e não
//! conhece nenhum dos outros. Nada aqui desenha nem espera a rede. Quem lê o projeto
//! do começo começa por `format`, `project` e `config`.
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
pub mod tex_paths;
pub mod theme;
pub mod typst_math;
