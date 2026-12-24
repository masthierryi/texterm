//! O que fala com o mundo de fora: a sessão, o Git, a IA, o Zotero e as buscas.
//!
//! É o terceiro crate. Tudo aqui corre fora da tela e responde por um canal, e todo
//! pedido à rede passa por `network::allow`.
pub use texterm_editor::*;

pub mod collab;
pub mod integrations;
