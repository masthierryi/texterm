//! Everything that is drawn: panels, windows, Fast Mode and the PDF reader.
//!
//! It is the fourth crate, over the other three; the program, in `src/`, joins the pieces
//! and decides when each appears. `ui::styles` says what the pieces look like, `ui`
//! builds them, `preview` draws the document without compiling and `pdf_viewer` shows the
//! PDF.
pub use texterm_services::*;

pub mod emoji;
pub mod pdf_viewer;
pub mod preview;
pub mod ui;
