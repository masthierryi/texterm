//! Opens the program as it was closed: the native window and the local workspace.
//!
//! The idea: explicit paths and crash recovery take precedence over the last folder, and only
//! named, readable tabs are reopened.
use super::*;
use crate::workspace::{Document, View, Window};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Desktop {
    window: Window,
    pub temporary: Option<temporary::Dialog>,
    next_cleanup: Option<Instant>,
}

impl Texterm {
    pub fn resume_desktop(&mut self, requested: Option<PathBuf>, first_launch: bool) {
        self.desktop.window = Window::load();
        let recovering = self
            .recovery
            .as_ref()
            .is_some_and(crate::recovery::Recovery::pending);
        self.desktop.next_cleanup = Some(Instant::now() + Duration::from_secs(3600));
        if !recovering {
            crate::temporary::expire(requested.as_deref().into_iter());
        }
        if let Some(path) = requested {
            self.open_argument(path);
        } else if !first_launch
            && !recovering
            && self.config.open_last_project
            && let Some(root) = self.last_project()
        {
            self.open_folder(root, false);
        }
    }

    /// The one of the last window or, if it had none, the last of the list.
    fn last_project(&self) -> Option<PathBuf> {
        let listed = crate::recent::load().into_iter().map(|own| own.path);
        let mut all = self
            .desktop
            .window
            .project
            .clone()
            .into_iter()
            .chain(listed);
        all.next().filter(|root| root.is_dir())
    }

    pub(super) fn track_desktop(&mut self, ctx: &Context) {
        ctx.input(|i| self.desktop.window.update(i.viewport()));
        if let Some(next) = self.desktop.next_cleanup {
            if Instant::now() >= next {
                if !self.recovery.as_ref().is_some_and(|r| r.pending()) {
                    crate::temporary::expire(self.buffers.iter().filter_map(|b| b.path.as_deref()));
                }
                self.desktop.next_cleanup = Some(Instant::now() + Duration::from_secs(3600));
            }
            ctx.request_repaint_after(next.saturating_duration_since(Instant::now()));
        }
        if !ctx.input(|i| i.pointer.any_down())
            && let Err(error) = self.project.remember(&self.config)
        {
            self.report(&self.strings.project_error.clone(), &error.to_string());
        }
    }

    pub(super) fn save_desktop(&mut self) {
        self.remember_view();
        self.desktop.window.project = self.project.project_root.clone().filter(|_| {
            self.config.remember_project_state
                && !self.collaboration.guest()
                && !self.collaboration.isolated()
        });
        if let Err(_error) = self.desktop.window.save() {
            eprintln!("Failed to save desktop window state.");
        }
    }

    // Write scroll positions at project boundaries, never on each wheel event.
    pub(super) fn remember_view(&mut self) {
        if self.project.project_root.is_none()
            || !self.config.remember_project_state
            || self.collaboration.guest()
            || self.collaboration.isolated()
        {
            return;
        }
        let mut view = View {
            documents: self
                .buffers
                .iter()
                .filter(|b| b.kind == BufferKind::Document && !b.review_snapshot)
                .filter_map(|b| {
                    Some(Document {
                        path: b.path.clone()?,
                        scroll: b.scroll,
                        cursor: b.cursor,
                    })
                })
                .collect(),
            expanded: self.tree.expanded.clone(),
            show_hidden: self.tree.show_hidden,
            show_pdf: self.show_pdf,
            ..Default::default()
        };
        if let Some(pdf) = &self.pdf {
            remember_reader(&mut view, &self.viewer, pdf);
        } else {
            self.pdf_window.remember(&mut view);
        }
        if let Err(error) = self.project.remember_view(&self.config, view) {
            self.report(&self.strings.project_error.clone(), &error.to_string());
        }
    }

    pub(super) fn restore_view(&mut self, keep_tabs: bool) -> bool {
        let Some(view) = &self.project.view else {
            return false;
        };
        self.tree.show_hidden = view.show_hidden;
        self.tree.expanded = view
            .expanded
            .intersection(&self.project.dirs)
            .cloned()
            .collect();
        if let Some(pdf) = &mut self.pdf {
            self.show_pdf = view.show_pdf && !self.config.inline_preview;
            let valid = |p: &&PathBuf| ui::tabs::supported(p) && p.is_file();
            self.viewer.paths = view.viewer.iter().filter(valid).cloned().collect();
            self.viewer.selected = view.selected.as_ref().filter(valid).cloned();
            self.viewer.compiled_closed = view.compiled_closed;
            pdf.position = view.pdf;
        }
        let documents = view
            .documents
            .iter()
            .filter(|d| {
                d.path.is_file() && (!keep_tabs || self.tex_buffer_index(&d.path).is_none())
            })
            .filter_map(|d| {
                let mut b = DocumentBuffer::open(d.path.clone(), BufferKind::Document).ok()?;
                b.cursor = d.cursor.min(b.len());
                b.scroll = d.scroll.map(|v| if v.is_finite() { v.max(0.) } else { 0. });
                Some(b)
            });
        let restored: Vec<_> = documents.collect();
        if keep_tabs {
            self.buffers.extend(restored);
        } else if restored.is_empty() && !view.documents.is_empty() {
            return false;
        } else if !restored.is_empty() {
            self.buffers = restored;
        }
        true
    }
}

pub(super) fn remember_reader(view: &mut View, tabs: &ui::tabs::Viewer, pdf: &PdfView) {
    view.viewer.clone_from(&tabs.paths);
    view.selected.clone_from(&tabs.selected);
    view.compiled_closed = tabs.compiled_closed;
    view.pdf = pdf.position;
}
