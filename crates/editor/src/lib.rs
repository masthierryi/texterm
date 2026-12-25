//! The text and what is done with it: edit, color, complete, correct and compile.
//!
//! It is the second crate, on top of `core`. Nothing here opens a window; what needs egui
//! only uses its measured text and its keys. Who reads begins with `editor::buffer`,
//! which keeps the text, and with `compiler::runner`, which makes the PDF.
pub use texterm_core::*;

pub mod compiler;
pub mod editor;
pub mod grammar;
pub mod keybinds;
pub mod personal;
pub mod recovery;
pub mod snippets;
pub mod spelling;
