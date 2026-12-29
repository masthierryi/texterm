//! From the saved document to the PDF: choose the engine, run, read the errors, find the
//! place.
//!
//! `detect` decides with which programs, `runner` runs them, `build_state` publishes the
//! pair of PDF and map without one replacing the other halfway, `diagnostics` translates
//! the log, and `synctex` and `remap` tie each point of the page to the line of the code.
pub mod alignment;
pub mod build_state;
pub mod detect;
pub mod diagnostics;
pub mod remap;
pub mod runner;
pub mod synctex;
