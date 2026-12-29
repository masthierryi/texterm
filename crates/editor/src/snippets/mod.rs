//! Stretches that are written with few letters.
//!
//! `store` reads the TOML of the person, `parser` understands the body of each, `context`
//! says whether it is valid where the cursor is, and `engine` inserts it and takes care
//! of the stops.
pub mod context;
pub mod engine;
pub mod parser;
pub mod store;
