//! O texto e o que se faz com ele: editar, colorir, completar, corrigir e compilar.
//!
//! É o segundo crate, em cima de `core`. Nada aqui abre janela; o que precisa do
//! egui usa dele só o texto medido e as teclas. Quem lê começa por `editor::buffer`,
//! que guarda o texto, e por `compiler::runner`, que faz o PDF.
pub use texterm_core::*;

pub mod compiler;
pub mod editor;
pub mod grammar;
pub mod keybinds;
pub mod personal;
pub mod recovery;
pub mod snippets;
pub mod spelling;
