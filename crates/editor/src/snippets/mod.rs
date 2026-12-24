//! Trechos que se escrevem com poucas letras.
//!
//! `store` lê o TOML da pessoa, `parser` entende o corpo de cada um, `context` diz se
//! ele vale onde está o cursor, e `engine` o insere e cuida das paradas.
pub mod context;
pub mod engine;
pub mod parser;
pub mod store;
