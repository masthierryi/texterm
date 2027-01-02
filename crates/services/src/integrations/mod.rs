//! The services the editor uses, one for each file.
//!
//! `background` is the only way of doing something that takes time: a thread, a channel
//! and a redraw request when the answer arrives.
pub mod ai;
pub mod brief;
pub mod convert;
pub mod copilot;
pub mod dictionaries;
pub mod forge;
pub mod gallery;
pub mod git;
pub mod mendeley;
mod nearby;
pub mod references;
pub mod tex;
pub mod zotero;

use std::sync::mpsc::{self, Receiver};

pub fn background<T: Send + 'static>(
    ctx: &egui::Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(work());
        ctx.request_repaint();
    });
    rx
}
