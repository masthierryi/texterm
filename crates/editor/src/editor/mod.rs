//! The editor without the screen: the text, the keys, the colors and the help while
//! writing.
//!
//! `buffer` keeps the text; `keymap` and `vim` change it; `syntax` says what changes
//! between the formats; `highlight`, `heights` and `folding` say how it is shown.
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
