//! O modo Fast: o documento desenhado sem compilar.
//!
//! `parser` e `markdown` leem o texto e devolvem blocos; `renderer` mede e desenha cada
//! um; `math` faz as fórmulas; `sheet`, as folhas; e `strip` mostra só o que está sob o
//! cursor.
mod markdown;
pub mod math;
pub mod parser;
pub mod renderer;
pub mod sheet;
pub mod strip;
