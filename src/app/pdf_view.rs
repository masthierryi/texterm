//! The PDF pane.
use super::*;

impl Texterm {
    pub(super) fn viewed_revision(
        &self,
        main: &Path,
    ) -> Option<&crate::compiler::build_state::Revision> {
        self.revision.as_ref().filter(|rev| rev.main == main)
    }

    pub(super) fn sync_index(
        &mut self,
        pdf: Option<&Path>,
    ) -> Option<&crate::compiler::synctex::Index> {
        let main = pdf
            .map(|path| path.with_extension("tex"))
            .or_else(|| self.build_path())?;
        if self.sync_index.as_ref().is_none_or(|(p, _)| p != &main) {
            use crate::compiler::synctex::Index;
            let root = self.project.project_root.as_deref();
            let index = if let Some(revision) = self.viewed_revision(&main) {
                Index::load_revision(revision, root)
            } else {
                Index::load(&main, None, root)
            }
            .ok()?;
            self.sync_index = Some((main, index));
        }
        self.sync_index.as_ref().map(|(_, index)| index)
    }

    pub(super) fn pdf_action(&mut self, action: PdfAction, ctx: &Context) {
        let Some(pdf) = &mut self.pdf else { return };
        if matches!(
            action,
            PdfAction::Recolor | PdfAction::Invert | PdfAction::Mode
        ) {
            let mut config = self.config.clone();
            pdf.action(action, &mut config);
            self.persist(config, ctx);
        } else {
            pdf.action(action, &mut self.config);
        }
        ctx.request_repaint();
    }

    pub(super) fn reset_viewer(&mut self) {
        self.show_pdf = self.loaded.pdf;
        self.viewer.selected = None;
        self.pdf = self.loaded.pdf.then(PdfView::default);
        self.sync_index = None;
    }

    pub(super) fn compiled_tab(&self) -> Option<PathBuf> {
        self.build_path()
            .filter(|p| crate::project::compiles(p))
            .map(|p| p.with_extension("pdf"))
    }

    pub(super) fn pdf_pane(&mut self, ui: &mut Ui, status_height: f32) -> Rect {
        let resizing = self.split_drag.is_some()
            || self.resize_until.is_some()
            || self.secondary_resize.is_some();
        if self.config.enable_viewer_tabs
            && !self.viewer.tabs(
                ui,
                self.compiled_tab().as_deref(),
                &self.config,
                &self.strings,
            )
        {
            self.show_pdf = false;
            return Rect::NOTHING;
        }
        let source = self.viewer.selected.clone().or_else(|| self.build_path());
        let path = self.viewer.selected.clone().or_else(|| {
            source.as_deref().map(|source| {
                self.viewed_revision(source)
                    .map(|rev| rev.pdf())
                    .unwrap_or_else(|| source.with_extension("pdf"))
            })
        });
        self.finish_forward();
        let Some(pdf) = &mut self.pdf else {
            return Rect::NOTHING;
        };
        pdf.host_status = if self.viewer.selected.is_none() {
            self.collaboration.overlay(&self.buffers).map(str::to_owned)
        } else {
            None
        };
        let (canvas, toggle) = pdf.show(
            ui,
            source,
            path.as_deref(),
            self.project.project_root.as_deref(),
            status_height,
            self.settings.as_ref().unwrap_or(&self.config),
            &self.strings,
            &self.bindings,
            resizing,
        );
        use crate::pdf_viewer::ViewerEvent;
        if let Some(event) = toggle {
            match event {
                ViewerEvent::Action(action) => self.pdf_action(action, ui.ctx()),
                ViewerEvent::Reload => self.reset_viewer(),
                ViewerEvent::Inverse(target) => self.sync_inverse(target, ui.ctx()),
                ViewerEvent::Window => self.action(Action::PdfWindow, ui.ctx()),
                ViewerEvent::External => {
                    if let Some(path) = path.filter(|path| path.is_file()) {
                        let result = crate::desktop::open(&path);
                        if let Err(error) = result {
                            self.report(&self.strings.pdf_error.clone(), &error.to_string());
                        }
                    }
                }
            }
        }
        canvas
    }
}
