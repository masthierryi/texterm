//! Fast Mode: the document drawn without compiling.
//!
//! `parser` and `markdown` read the text and give back blocks; `renderer` measures and
//! draws each one; `math` makes the formulas; `sheet`, the sheets; and `strip` shows only
//! what is under the cursor.
mod markdown;
pub mod math;
pub mod parser;
pub mod renderer;
pub mod sheet;
pub mod strip;

#[cfg(test)]
mod fuzz_tests;
