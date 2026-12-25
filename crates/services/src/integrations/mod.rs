//! Os serviços que o editor usa, um por arquivo.
//!
//! `background` é o jeito único de fazer algo demorado: uma linha de execução, um
//! canal e um pedido de redesenho quando a resposta chega.
pub mod ai;
pub mod convert;
pub mod copilot;
pub mod dictionaries;
pub mod forge;
pub mod gallery;
pub mod git;
pub mod mendeley;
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
