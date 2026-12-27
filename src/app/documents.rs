//! Os documentos abertos: trocar, salvar, recarregar e fechar.
//!
//! Ideia central: a aba da frente é sempre `buffers[active]`, e um arquivo está aberto
//! uma vez só. O que outro programa mudou é relido se não há nada a perder; se há, vira
//! uma pergunta. Entra: um caminho. Sai: a aba certa na frente.
use super::*;

impl Texterm {
    pub(super) fn restore_buffers(&mut self, buffers: Vec<DocumentBuffer>) {
        // O que se recupera não é de confiança. Nunca entra em nenhuma das prévias
        // antes de a pessoa poder olhar e salvar o texto.
        self.config.inline_preview = false;
        self.config.live_preview_strip = false;
        self.fast_preview = None;
        self.layout_cache = Default::default();
        self.buffers = buffers;
        self.home = None;
        self.switch(0);
    }

    pub(super) fn reload_sources(&mut self, changed: &std::collections::HashSet<PathBuf>) {
        if !changed.is_empty() {
            self.diffs.recheck();
        }
        for (index, b) in self.buffers.iter_mut().enumerate() {
            if b.kind != BufferKind::Document || b.shared_id().is_some() {
                continue;
            }
            let Some(path) = b.path.as_ref().filter(|path| changed.contains(*path)) else {
                continue;
            };
            if b.dirty {
                if b.changed_on_disk() && self.disk_conflict.is_none() {
                    self.disk_conflict = Some(DiskConflict {
                        path: path.clone(),
                        overwrite: false,
                    });
                }
                continue;
            }
            match fs::read_to_string(path) {
                Ok(text) => {
                    if b.reload_external(&text) && index == self.active {
                        self.tabstops = None;
                        self.completion = None;
                        self.reveal_cursor = true;
                        self.build_status = Some(
                            crate::i18n::tr(
                                "Another program changed this file · undo brings back what was here",
                            )
                            .to_owned(),
                        );
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => {
                    self.notices = Some(message(
                        &self.strings.project_error,
                        "error",
                        &e.to_string(),
                    ))
                }
            }
        }
    }

    pub(super) fn switch(&mut self, index: usize) {
        self.diffs.active = None;
        self.home = None;
        if self.active != index && self.active == 0 {
            self.save_before_switch();
        }
        self.sync_highlight = None;
        self.jumps.focus = None;
        self.cancel_figure();
        self.analyzer = Default::default();
        self.autosave = None;
        if let Some(old) = self.buffers.get_mut(self.active) {
            old.snippet_session = Default::default();
        }
        self.active = index;
        if index == 0 {
            self.resolve_document();
        }
        self.completion = None;
        self.close_find();
        self.vim.reset();
        self.tabstops = None;
        self.focus_editor = true;
        self.reveal_cursor = true;
    }

    pub(super) fn open_auxiliary(&mut self, kind: BufferKind) {
        if let Some(index) = self.buffers.iter().position(|buffer| buffer.kind == kind) {
            self.switch(index);
            return;
        }
        let (path, template) = match kind {
            BufferKind::Recipes => (
                crate::recipes::recipes_path(),
                crate::recipes::recipe_template(&self.config.recipes),
            ),
            BufferKind::Themes => (crate::theme::path(), crate::theme::template()),
            BufferKind::Keybinds => (keybinds::path(), keybinds::template().to_owned()),
            BufferKind::Dictionary => {
                let language = self.config.spell_languages.first();
                let language = language.map_or("en", String::as_str);
                match crate::personal::open(language) {
                    Ok(text) => (crate::personal::path(), text),
                    Err(error) => {
                        self.report(&self.strings.open_error.clone(), &error.to_string());
                        return;
                    }
                }
            }
            BufferKind::Snippets | BufferKind::Document => {
                use crate::snippets::store;
                (store::path(), store::DEFAULT.to_owned())
            }
        };
        let template = crate::i18n::tr_comments(&template);
        let result = ensure_file(&path, &template).and_then(|()| DocumentBuffer::open(path, kind));
        match result {
            Ok(buffer) => {
                self.buffers.push(buffer);
                self.switch(self.buffers.len() - 1);
            }
            Err(error) => self.report(&self.strings.open_error.clone(), &error.to_string()),
        }
    }

    pub(super) fn save(&mut self, index: usize) -> bool {
        self.save_as(index, false)
    }

    pub(super) fn save_as(&mut self, index: usize, ask: bool) -> bool {
        let since = std::time::Instant::now();
        let saved = self.write_buffer(index, ask);
        if saved {
            self.after_save(index, since);
        }
        saved
    }

    /// `since` é a hora em que o arquivo começou a ser escrito.
    pub(super) fn after_save(&mut self, index: usize, since: std::time::Instant) {
        self.diffs.recheck();
        if let Some(git) = &mut self.git {
            git.refresh = true;
        }
        if self.config.auto_compile_on_save
            && !self.collaboration.guest()
            && let Some(path) = self.buffers[index].path.as_deref()
            && (crate::project::compiles(path) || bibliography(path))
        {
            let chosen = self.project.manual_main_tex.as_deref();
            let main = if index == 0 {
                self.build_path().unwrap_or_else(|| path.to_owned())
            } else if !crate::project::tex(path) && !bibliography(path) {
                crate::project::main_document(path, chosen)
            } else {
                crate::project::resolve_main_tex(path, self.project.project_root.as_deref(), chosen)
            };
            if crate::project::compiles(&main) {
                // Só gravações completas chegam aqui. Um salvamento posterior toma o lugar do
                // único prazo pendente, mesmo durante a limpeza.
                if let Some(build) = &self.build
                    && build.automatic
                {
                    build.control.cancel();
                }
                // O Typst aberto já está compilando; o LaTeX é caro e espera
                // para ver se há outro salvamento.
                let pause = if Format::of(&main) == Format::Typst {
                    0
                } else {
                    800
                };
                let now = std::time::Instant::now();
                self.queued_since = Some(since);
                self.queued_compile = Some((main, now + std::time::Duration::from_millis(pause)));
            }
        }
    }

    pub(super) fn write_buffer(&mut self, index: usize, ask: bool) -> bool {
        if self.figure.is_some() {
            self.notices = Some(self.strings.finish_image.clone());
            return false;
        }
        let buffer = &self.buffers[index];
        let old_path = buffer.path.clone();
        let format = match buffer.format() {
            Format::Plain => Format::untitled(),
            format => format,
        };
        let path = buffer.path.clone().filter(|_| !ask).or_else(|| {
            // O formato do documento vem primeiro na lista.
            let mut formats: Vec<_> = Format::all_awake().collect();
            formats.sort_by_key(|other| *other != format);
            let dialog = crate::desktop::file_dialog()?;
            let dialog = formats.iter().fold(dialog, |dialog, format| {
                dialog.add_filter(format.name(), &[format.extension()])
            });
            let name = old_path.as_deref().and_then(Path::file_name);
            let name = name.map_or(self.strings.untitled.clone(), |name| {
                name.to_string_lossy().into_owned()
            });
            dialog
                .set_title(if ask {
                    &self.strings.save_as
                } else {
                    &self.strings.save
                })
                .set_file_name(name)
                .save_file()
                .map(|path| {
                    if path.extension().is_none() {
                        path.with_extension(format.extension())
                    } else {
                        path
                    }
                })
        });
        let Some(path) = path else { return false };
        if self
            .buffers
            .iter()
            .enumerate()
            .any(|(i, b)| i != index && b.path.as_ref() == Some(&path))
        {
            self.notices = Some(self.strings.duplicate_file.clone());
            return false;
        }
        let buffer = &mut self.buffers[index];
        let loaded = match Loaded::read(buffer) {
            Ok(loaded) => loaded,
            Err(error) => {
                let text = match buffer.kind {
                    BufferKind::Recipes => &self.strings.recipes_error,
                    BufferKind::Themes => &self.strings.themes_error,
                    BufferKind::Keybinds => &self.strings.keys_error,
                    _ => tr("The file has an error and was not saved. {error}"),
                };
                self.notices = Some(message(text, "error", &error.to_string()));
                return false;
            }
        };
        if ask && buffer.kind != BufferKind::Document {
            if let Err(e) = crate::files::writer_lock::ProjectWriter::local(&path)
                .and_then(|_writer| crate::files::write_file(&path, |f| buffer.rope().write_to(f)))
            {
                self.notices = Some(message(&self.strings.save_error, "error", &e.to_string()));
                return false;
            }
            return true;
        }
        let owned_by_session = self.collaboration.owns(&path);
        let overwrite = self
            .disk_conflict
            .take()
            .is_some_and(|conflict| conflict.overwrite && conflict.path == path);
        if !ask && !overwrite && !owned_by_session && buffer.changed_on_disk() {
            self.disk_conflict = Some(DiskConflict {
                path,
                overwrite: false,
            });
            return false;
        }
        let saved = if owned_by_session {
            self.collaboration
                .save_buffer(&path, buffer)
                .and_then(|()| buffer.finish_save(path))
        } else {
            buffer.save_to(path)
        };
        if let Err(error) = saved {
            self.notices = Some(self.save_problem(index, &error));
            return false;
        }
        self.unsaved = None;
        if let Some(recovery) = &mut self.recovery
            && let Err(error) = recovery.update(&self.buffers, true)
        {
            self.recovery_error(error);
        }
        let buffer = &self.buffers[index];
        if old_path != buffer.path {
            let _ = self.project.refresh();
            self.pdf = self.config.has(Module::Pdf).then(PdfView::default);
        }
        match loaded {
            Loaded::Recipes(recipes) => self.config.install_recipes(recipes),
            Loaded::Themes(themes) => themes.install(),
            Loaded::Keys(keys) => self.bindings = *keys,
            Loaded::Snippets => {
                if let Err(error) = self.snippets.reload() {
                    let text = message(&self.strings.open_error, "error", &error.to_string());
                    self.notices = Some(text);
                }
                self.tabstops = None;
            }
            Loaded::Words => self.spelling.reload(),
            Loaded::Nothing => {}
        }
        if buffer.kind == BufferKind::Document {
            self.resolve_document();
        }
        true
    }

    /// Por que um arquivo não foi salvo, e a saída.
    fn save_problem(&self, index: usize, error: &io::Error) -> String {
        let mut text = message(&self.strings.save_error, "error", &error.to_string());
        if let Some(path) = &self.buffers[index].path {
            text.push_str(&format!("\n{}", path.display()));
        }
        if error.kind() == io::ErrorKind::PermissionDenied {
            text.push_str("\n\n");
            text.push_str(crate::i18n::tr(
                "Your text is still open here. File > Save as puts it somewhere else.",
            ));
        }
        text
    }

    /// Salvar sem ninguém pedir falhou. Diz-se uma vez em uma janela, depois na linha
    /// de estado, e o mesmo texto não é tentado de novo: uma janela que volta a cada
    /// pausa travaria o programa.
    fn autosave_failed(&mut self, index: usize, error: &io::Error) {
        let Some(path) = self.buffers[index].path.clone() else {
            return;
        };
        let is_known = self
            .unsaved
            .as_ref()
            .is_some_and(|(known, _)| *known == path);
        let rope = self.buffers[index].rope().clone();
        self.unsaved = Some((path, rope));
        if is_known {
            let text = message(&self.strings.save_error, "error", &error.to_string());
            self.build_status = Some(text);
        } else {
            self.notices = Some(self.save_problem(index, error));
        }
    }

    pub(super) fn discard_images(&mut self, index: usize) -> bool {
        match self.buffers[index].discard_images() {
            Ok(()) => true,
            Err(e) => {
                self.notices = Some(message(
                    &self.strings.image_cleanup_error,
                    "error",
                    &e.to_string(),
                ));
                false
            }
        }
    }

    pub(super) fn tex_buffer_index(&self, path: &Path) -> Option<usize> {
        self.buffers.iter().position(|b| {
            b.kind == BufferKind::Document
                && b.path
                    .as_deref()
                    .is_some_and(|p| crate::files::paths::same_source(p, path))
        })
    }

    pub(super) fn open_project_file(&mut self, path: PathBuf) -> bool {
        let existing = self.tex_buffer_index(&path);
        if existing != Some(0) {
            self.save_before_switch();
            if let Some(i) = existing {
                self.buffers.swap(0, i);
            } else {
                match DocumentBuffer::open(path, BufferKind::Document) {
                    Ok(buffer) => {
                        let previous = std::mem::replace(&mut self.buffers[0], buffer);
                        if previous.dirty
                            || self.config.enable_editor_tabs && previous.path.is_some()
                            || !previous.session_created_images.is_empty()
                        {
                            self.buffers.push(previous);
                        }
                    }
                    Err(e) => {
                        self.notices =
                            Some(message(&self.strings.open_error, "error", &e.to_string()));
                        return false;
                    }
                }
            }
        }
        self.switch(0);
        true
    }

    pub(super) fn unsaved_under(&self, path: &Path) -> bool {
        self.buffers
            .iter()
            .any(|b| b.dirty && b.path.as_ref().is_some_and(|p| p.starts_with(path)))
    }

    /// Fecha todos os documentos de um arquivo ou pasta apagado. A posição 0 sempre tem
    /// um documento.
    pub(super) fn close_buffers_under(&mut self, path: &Path) {
        self.buffers
            .retain(|b| !b.path.as_ref().is_some_and(|p| p.starts_with(path)));
        match self
            .buffers
            .iter()
            .position(|b| b.kind == BufferKind::Document)
        {
            Some(index) => self.buffers.swap(0, index),
            None => self
                .buffers
                .insert(0, DocumentBuffer::new(None, BufferKind::Document, "")),
        }
    }

    pub(super) fn save_before_switch(&mut self) {
        if self.config.auto_save_on_switch && self.active == 0 {
            self.queue_autosave();
        }
    }

    pub(super) fn queue_autosave(&mut self) {
        if self.collaboration.copy_busy() {
            return;
        }
        let b = &self.buffers[0];
        let Some(path) = b.path.clone() else { return };
        if self.collaboration.guest()
            || self
                .deferred_saves
                .iter()
                .any(|rope| rope.is_instance(b.rope()))
            || !self.config.auto_save
            || self.figure.is_some()
            || !b.dirty
            || b.review_snapshot
            || b.kind != BufferKind::Document
            || self
                .unsaved
                .as_ref()
                .is_some_and(|(failed, rope)| *failed == path && rope.is_instance(b.rope()))
        {
            return;
        }
        if self.collaboration.owns(&path) {
            // Quem hospeda é o único que grava o projeto. Espera a confirmação de SAVE
            // antes de marcar o documento como salvo e pôr uma compilação na fila.
            if b.shared_id().is_some() {
                self.save(0);
            }
            return;
        }
        if b.changed_on_disk() {
            self.build_status = Some(self.strings.disk_changed.clone());
            return;
        }
        let rope = b.rope().clone();
        if self
            .saving
            .iter()
            .any(|job| job.path == path && job.rope.is_instance(&rope))
        {
            return;
        }
        let (tx, result) = std::sync::mpsc::channel();
        let job = PendingSave {
            path: path.clone(),
            rope: rope.clone(),
            since: std::time::Instant::now(),
            result,
        };
        std::thread::spawn(move || {
            let staged =
                crate::files::writer_lock::ProjectWriter::local(&path).and_then(|_writer| {
                    crate::files::stage_document(&path, |file| {
                        let mut writer = std::io::BufWriter::new(file);
                        rope.write_to(&mut writer)?;
                        std::io::Write::flush(&mut writer)
                    })
                });
            let _ = tx.send(staged);
        });
        self.saving.push(job);
    }

    pub(super) fn poll_saves(&mut self, ctx: &Context) {
        for i in (0..self.saving.len()).rev() {
            let staged = match self.saving[i].result.try_recv() {
                Ok(result) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(30));
                    continue;
                }
                Err(_) => Err(std::io::Error::other("Auto-save worker stopped")),
            };
            let job = self.saving.swap_remove(i);
            if self.collaboration.owns(&job.path) {
                continue;
            }
            // Só publica se a mesma revisão ainda não foi salva, também depois de as
            // abas mudarem de lugar.
            let Some(index) = self.buffers.iter().position(|b| {
                b.dirty
                    && !b.review_snapshot
                    && b.path.as_ref() == Some(&job.path)
                    && b.rope().is_instance(&job.rope)
            }) else {
                continue;
            };
            if self.buffers[index].changed_on_disk() {
                self.build_status = Some(self.strings.disk_changed.clone());
                continue;
            }
            let result = staged
                .and_then(|file| {
                    let _writer = crate::files::writer_lock::ProjectWriter::local(&job.path)?;
                    file.publish()
                })
                .and_then(|_| self.buffers[index].finish_save(job.path));
            match result {
                Ok(()) => {
                    self.unsaved = None;
                    if index == 0 {
                        self.resolve_document();
                    }
                    self.after_save(index, job.since);
                    if let Some(recovery) = &mut self.recovery
                        && let Err(e) = recovery.update(&self.buffers, true)
                    {
                        self.recovery_error(e);
                    }
                }
                Err(e) => self.autosave_failed(index, &e),
            }
        }
    }

    pub(super) fn autosave(&mut self, ctx: &Context) {
        self.deferred_saves.retain(|rope| {
            self.buffers
                .iter()
                .any(|b| b.dirty && rope.is_instance(b.rope()))
        });
        if self.collaboration.copy_busy() {
            return;
        }
        if self.figure.is_none() {
            self.collaboration
                .sync_buffers(&mut self.buffers, self.active, &mut self.tabstops);
        }
        let away = !ctx.input(|i| i.focused) || self.show_pdf && PdfView::focused(ctx);
        if away && !self.focus_away && self.config.auto_save_on_focus_lost && self.active == 0 {
            self.queue_autosave();
        }
        self.focus_away = away;
        let b = &self.buffers[0];
        if self.figure.is_some()
            || self.collaboration.guest()
            || !self.config.auto_save
            || !self.config.auto_save_on_pause
            || b.review_snapshot
            || !b.dirty
            || b.path.is_none()
            || b.kind != BufferKind::Document
        {
            self.autosave = None;
            return;
        }
        if self
            .autosave
            .as_ref()
            .is_none_or(|(rope, _)| !rope.is_instance(b.rope()))
        {
            self.autosave = Some((b.rope().clone(), std::time::Instant::now()));
        }
        let elapsed = self.autosave.as_ref().unwrap().1.elapsed();
        // Com o Typst aberto, mostrar o resultado custa pouco: uma pausa curta.
        let pause = match self.typst {
            Some(_) => self.config.auto_save_delay_ms.min(250),
            None => self.config.auto_save_delay_ms,
        };
        if let Some(wait) = std::time::Duration::from_millis(pause).checked_sub(elapsed) {
            ctx.request_repaint_after(wait);
        } else if self.notices.is_none() {
            self.queue_autosave();
            self.autosave = None;
        }
    }

    pub(super) fn track_edits(&mut self, ctx: &Context) {
        if let Some(recovery) = &mut self.recovery {
            match recovery.update(&self.buffers, false) {
                Ok(Some(wait)) => ctx.request_repaint_after(wait),
                Ok(None) => {}
                Err(error) => self.recovery_error(error),
            }
        }
    }

    pub fn recovery_error(&mut self, error: io::Error) {
        self.notices = Some(message(
            &self.strings.recovery_error,
            "error",
            &error.to_string(),
        ));
    }
}

/// O que passa a valer quando um arquivo de ajustes é salvo. Um arquivo com
/// erro não chega ao disco: o programa não abriria com ele.
enum Loaded {
    Recipes(Vec<crate::recipes::CompileRecipe>),
    Themes(crate::theme::Catalog),
    Keys(Box<Bindings>),
    Snippets,
    Words,
    Nothing,
}

impl Loaded {
    fn read(buffer: &DocumentBuffer) -> Result<Self, Box<dyn std::error::Error>> {
        if buffer.kind == BufferKind::Document {
            return Ok(Self::Nothing);
        }
        let text = buffer.rope().to_string();
        Ok(match buffer.kind {
            BufferKind::Recipes => Self::Recipes(crate::recipes::parse_recipes(&text)?),
            BufferKind::Themes => Self::Themes(crate::theme::Catalog::parse(&text)?),
            BufferKind::Keybinds => Self::Keys(Box::new(Bindings::parse(&text)?)),
            BufferKind::Snippets => {
                Snippets::parse(&text)?;
                Self::Snippets
            }
            BufferKind::Dictionary => {
                crate::personal::words(&text)?;
                Self::Words
            }
            BufferKind::Document => Self::Nothing,
        })
    }
}

pub(super) fn ensure_file(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file.write_all(text.as_bytes()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}
