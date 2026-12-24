//! O editor sem a tela: o texto, as teclas, as cores e as ajudas ao escrever.
//!
//! `buffer` guarda o texto; `keymap` e `vim` o mudam; `syntax` diz o que muda entre os
//! formatos; `highlight`, `heights` e `folding` dizem como ele se mostra.
pub mod autocomplete;
pub mod buffer;
pub mod clipboard_image;
pub mod folding;
pub mod heights;
pub mod highlight;
pub mod keymap;
pub mod linter;
pub mod pieces;
pub mod snippets;
pub mod syntax;
pub mod vim;
