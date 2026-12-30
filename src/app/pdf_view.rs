//! The panel of the PDF, attached to the window or in its own.
//!
//! The idea: a single scene, drawn in both places; detaching the panel neither opens the
//! file again nor loses the page. In: the reader and its bar. Out: its events, fulfilled.
use super::*;
use crate::{i18n::Strings, pdf_viewer::ViewerEvent};

impl Texterm {
    pub(super) fn viewed_revision(
        &self,
        main: &Path,
    ) -> Option<&crate::compiler::build_state::Revision> {
        self.revision.as_ref().filter(|rev| rev.main == main)
    }

    /// Reads the map right after compiling, so that the first jump does not wait.
    pub(super) fn load_index_ahead(&mut self, main: &Path, ctx: &Context) {
        self.sync_index = None;
        let root = self.project.project_root.clone();
        let of = main.to_owned();
        let load = move || {
            use crate::compiler::{build_state::Revision, synctex::Index};
            let revision = Revision::open(&of).ok_or(io::ErrorKind::NotFound)?;
            let index = Index::load_revision(&revision, root.as_deref())?;
            index.documents();
            Ok(index)
        };
        let loading = crate::integrations::background(ctx, load);
        self.index_loading = Some((main.to_owned(), loading));
    }

    pub(super) fn sync_index(
        &mut self,
        pdf: Option<&Path>,
    ) -> Option<&crate::compiler::synctex::Index> {
        let main = pdf
            .map(crate::project::source_of)
            .or_else(|| self.build_path())?;
        if let Some((of, index)) = self.index_loading.take()
            && of == main
            && let Ok(Ok(index)) = index.recv()
        {
            self.sync_index = Some((of, index));
        }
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
            PdfAction::Recolor | PdfAction::Invert | PdfAction::Shader | PdfAction::Mode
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
        self.show_pdf = self.config.has(Module::Pdf);
        self.viewer.selected = None;
        self.pdf = self.config.has(Module::Pdf).then(PdfView::default);
        self.sync_index = None;
    }

    pub(super) fn compiled_tab(&self) -> Option<PathBuf> {
        self.build_path()
            .filter(|p| crate::project::compiles(p))
            .map(|p| p.with_extension("pdf"))
    }

    pub(super) fn pdf_scene(&mut self, row_height: f32) -> Scene {
        let main = self.build_path();
        Scene {
            built: main.as_deref().map(|main| {
                self.viewed_revision(main)
                    .map_or_else(|| main.with_extension("pdf"), |revision| revision.pdf())
            }),
            compiled: self.compiled_tab(),
            overlay: self.collaboration.overlay(&self.buffers).map(str::to_owned),
            main,
            row_height,
        }
    }

    /// The reader beside the text.
    pub(super) fn pdf_pane(&mut self, ui: &mut Ui, row_height: f32) -> Rect {
        let resizing = self.split_drag.is_some()
            || self.resize_until.is_some()
            || self.secondary_resize.is_some();
        self.finish_forward();
        let scene = self.pdf_scene(row_height);
        let config = self.seen_config();
        let Some(pdf) = &mut self.pdf else {
            return Rect::NOTHING;
        };
        let (canvas, event) = scene.draw(
            ui,
            pdf,
            &mut self.viewer,
            &config,
            &self.strings,
            &self.bindings,
            resizing,
        );
        self.show_pdf &= canvas.is_some();
        if let Some(event) = event {
            self.viewer_event(event, ui.ctx());
        }
        canvas.unwrap_or(Rect::NOTHING)
    }

    pub(super) fn viewer_event(&mut self, event: ViewerEvent, ctx: &Context) {
        match event {
            ViewerEvent::Action(action) => self.pdf_action(action, ctx),
            ViewerEvent::Reload => self.reset_viewer(),
            ViewerEvent::Inverse(target) => self.sync_inverse(target, ctx),
            ViewerEvent::Window => self.action(Action::PdfWindow, ctx),
            ViewerEvent::External => {
                let built = self.pdf_scene(0.).built;
                let path = self.viewer.selected.clone().or(built);
                if let Some(path) = path.filter(|path| path.is_file())
                    && let Err(error) = crate::desktop::open(&path)
                {
                    self.report(&self.strings.pdf_error.clone(), &error.to_string());
                }
            }
        }
    }
}

/// What the reader shows, wherever it is.
#[derive(Clone, PartialEq)]
pub(super) struct Scene {
    main: Option<PathBuf>,
    /// The PDF of `main` on the screen: the one of the last compilation, or the one
    /// beside it.
    built: Option<PathBuf>,
    /// The PDF of the first tab.
    compiled: Option<PathBuf>,
    /// What the session says about the compiled PDF.
    overlay: Option<String>,
    row_height: f32,
}
impl Scene {
    pub(super) fn focused_path(&self, tabs: &ui::tabs::Viewer) -> Option<PathBuf> {
        tabs.selected
            .clone()
            .or_else(|| self.compiled.clone().filter(|_| !tabs.compiled_closed))
    }

    pub(super) fn name(&self, tabs: &ui::tabs::Viewer) -> String {
        let path = tabs.selected.as_ref().or(self.compiled.as_ref());
        let name = path.and_then(|path| path.file_name()).unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    /// Where the pages are, or `None` when the last tab was closed.
    #[expect(
        clippy::too_many_arguments,
        reason = "Drawn by two windows that keep them apart"
    )]
    pub(super) fn draw(
        &self,
        ui: &mut Ui,
        view: &mut PdfView,
        tabs: &mut ui::tabs::Viewer,
        config: &Config,
        strings: &Strings,
        keys: &Bindings,
        resizing: bool,
    ) -> (Option<Rect>, Option<ViewerEvent>) {
        if config.enable_viewer_tabs && !tabs.tabs(ui, self.compiled.as_deref(), config, strings) {
            return (None, None);
        }
        let selected = tabs.selected.clone();
        view.host_status = self.overlay.clone().filter(|_| selected.is_none());
        view.name = self.name(tabs);
        let path = selected.clone().or_else(|| self.built.clone());
        let source = selected.or_else(|| self.main.clone());
        let row = self.row_height;
        let (canvas, event) = view.show(
            ui,
            source,
            path.as_deref(),
            row,
            config,
            strings,
            keys,
            resizing,
        );
        (Some(canvas), event)
    }
}
