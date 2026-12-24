pub mod ai;
pub mod copilot;
pub mod dictionaries;
pub mod git;
pub mod references;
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
