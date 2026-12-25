//! Mandar compilar e receber o que sai.
//!
//! Ideia central: salvar, escolher o documento principal, rodar fora da tela e, no fim,
//! trocar o PDF sem mudar a página em que se está. Um pedido durante uma compilação não
//! se perde: espera a vez, e vale o texto mais novo. Entra: um pedido ou um salvamento.
//! Sai: o PDF novo, os problemas e, se pedido, um som.
use super::*;
use crate::sounds::Sound;

impl Texterm {
    /// O formato do documento que está na tela. Um arquivo de configuração não tem um;
    /// nele vale o do documento aberto.
    pub(super) fn format(&self) -> Format {
        let active = self.active();
        if active.kind == BufferKind::Document {
            active.format()
        } else {
            self.buffers[0].format()
        }
    }

    /// Se o texto é desenhado agora pelo modo Fast.
    pub(super) fn is_fast(&self) -> bool {
        self.config.inline_preview && self.format().has_fast_mode()
    }

    /// As configurações como as barras as mostram: sem modo Fast onde não há um.
    pub(super) fn shown_config(&self) -> Config {
        Config {
            inline_preview: self.is_fast(),
            ..self.config.clone()
        }
    }

    /// Compila do jeito escolhido no menu, que fica para a próxima vez.
    pub(super) fn build_as(&mut self, ctx: &Context, way: ui::status_bar::Way) {
        use ui::status_bar::Way;
        let mut config = self.config.clone();
        match way {
            Way::Recipe(name) => return self.build(ctx, runner::BuildMode::Full, Some(name)),
            Way::Engine(name) => config.markdown_engine = name,
            Way::MarkdownStyle(name) => config.markdown_style = name,
        }
        if let Some(draft) = &mut self.settings {
            draft.markdown_engine.clone_from(&config.markdown_engine);
            draft.markdown_style.clone_from(&config.markdown_style);
        }
        self.persist(config, ctx);
        self.build(ctx, runner::BuildMode::Full, None);
    }

    pub(super) fn build(&mut self, ctx: &Context, mode: runner::BuildMode, recipe: Option<String>) {
        if self.build.is_some() || self.collaboration.copy_busy() {
            return;
        }
        if self.collaboration.uses_host_compile() {
            self.collaboration
                .sync_buffers(&mut self.buffers, self.active, &mut self.tabstops);
            if self.collaboration.request_compile() {
                self.show_pdf = self.config.has(Module::Pdf);
                return;
            }
        }
        // Um documento com nome é compilado a partir do disco. Só um sem nome pede para
        // ser salvo antes.
        if self.buffers[0].path.is_none() && !self.write_buffer(0, true) {
            self.build_status = Some(self.strings.save_cancelled.clone());
            return;
        }
        if !self.save_all() {
            return;
        }
        self.resolve_document();
        let Some(path) = self.build_path() else {
            return;
        };
        self.queued_compile = None;
        self.run_recipe(ctx, path, mode, recipe, false);
    }

    /// Grava todos os arquivos editados do projeto antes de compilar. `false` quando um
    /// deles precisa de uma resposta antes.
    pub(super) fn save_all(&mut self) -> bool {
        for index in 0..self.buffers.len() {
            let buffer = &self.buffers[index];
            // Quem hospeda uma sessão grava sozinho os arquivos dela.
            let is_mine = buffer
                .path
                .as_deref()
                .is_some_and(|path| !self.collaboration.owns(path));
            if buffer.dirty && is_mine && !buffer.review_snapshot && !self.save(index) {
                return false;
            }
        }
        true
    }

    pub(super) fn poll_compile(&mut self, ctx: &Context, now: std::time::Instant) {
        // O Typst aberto sai com o documento dele ou com a compilação automática.
        if self.typst.is_some()
            && !(self.config.auto_compile_on_save
                && self.config.has(Module::Typst)
                && self
                    .build_path()
                    .is_some_and(|p| Format::of(&p) == Format::Typst))
        {
            self.typst = None;
        }
        if !self.config.auto_compile_on_save || self.collaboration.guest() {
            self.queued_compile = None;
            return;
        }
        if self.build.is_some() || self.collaboration.copy_busy() {
            return;
        }
        if let Some((_, due)) = &self.queued_compile {
            let remaining = due.saturating_duration_since(now);
            if remaining.is_zero() {
                let (path, _) = self.queued_compile.take().unwrap();
                self.run_recipe(ctx, path, runner::BuildMode::Full, None, true);
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
    }

    pub(super) fn build_error(&mut self, path: PathBuf, reason: String, automatic: bool) {
        if automatic {
            self.build_status = Some(reason.clone());
            self.compiler_issues = vec![Diagnostic {
                path: Some(path),
                line: 1,
                column: 1,
                length: 1,
                package: None,
                warning: false,
                compiler: true,
                message: reason,
            }];
        } else {
            self.notices = Some(reason);
        }
    }

    pub(super) fn run_recipe(
        &mut self,
        ctx: &Context,
        path: PathBuf,
        mode: runner::BuildMode,
        recipe: Option<String>,
        automatic: bool,
    ) {
        if self.build.is_some() || automatic && self.collaboration.guest() {
            return;
        }
        if self
            .git
            .as_ref()
            .is_some_and(|g| self.config.has(Module::Git) && g.blocks_build())
        {
            self.build_error(
                path,
                "Wait for Git or resolve conflicts in Git source control before compiling.".into(),
                automatic,
            );
            return;
        }
        if self.collaboration.copy_busy()
            || self.collaboration.isolated()
                && !path.canonicalize().is_ok_and(|p| {
                    self.project
                        .project_root
                        .as_ref()
                        .and_then(|root| root.canonicalize().ok())
                        .is_some_and(|root| p.starts_with(root))
                })
        {
            return;
        }
        let mut cache = match runner::Cache::new(path.clone(), mode) {
            Ok(cache) => cache,
            Err(error) => {
                self.build_error(
                    path,
                    message(&self.strings.compiler_error, "error", &error.to_string()),
                    automatic,
                );
                return;
            }
        };
        self.compiler_issues.clear();
        if !automatic {
            self.compiler_tab = true;
        }
        self.build_log.clear();
        if self.buffers.iter().any(|b| b.dirty) {
            self.build_log
                .push_str("Compiling saved files. Unsaved edits are excluded.\n");
        }
        self.build_summary.clear();
        let is_latex = Format::of(&path) == Format::Latex;
        if let Some(name) = recipe.filter(|_| is_latex) {
            // Escolher uma receita também a faz valer nas próximas vezes.
            let mut config = self.config.clone();
            config.choose_recipe(&name);
            if let Some(draft) = &mut self.settings {
                draft.choose_recipe(&name);
            }
            self.persist(config, ctx);
        }
        let mut job = self.config.clone();
        let is_auto = job.active_recipe == crate::recipes::AUTO_RECIPE;
        if is_latex {
            crate::compiler::detect::settle(&mut job, &path);
        }
        let selected = job.selected_recipe().name.clone();
        cache.root = self.project.project_root.clone();
        if automatic && self.collaboration.running() {
            cache.restrict_host();
        }
        if automatic && Format::of(&path) == Format::Typst {
            let since = self.queued_since.unwrap_or_else(std::time::Instant::now);
            cache.live = Some((self.typst.get_or_insert_default().clone(), since));
        }
        let control = runner::Control::default();
        let started = std::time::Instant::now();
        let result = runner::start(ctx, &job, cache, control.clone(), automatic);
        if is_latex && !automatic && !is_auto && selected != self.config.last_used_recipe {
            let mut config = self.config.clone();
            if let Some(draft) = &mut self.settings {
                draft.last_used_recipe = selected.clone();
            }
            config.last_used_recipe = selected;
            self.persist(config, ctx);
        }
        let count = if is_latex {
            job.selected_recipe().steps.len()
        } else {
            1
        };
        self.build_status = Some(format!("● 0/{count}"));
        self.build = Some(Build {
            steps: Default::default(),
            started,
            control,
            result,
            path,
            automatic,
        });
    }

    pub(super) fn check_build(&mut self, ctx: &Context) {
        while let Some(build) = &self.build {
            let path = build.path.clone();
            let event = match build.result.try_recv() {
                Ok(event) => event,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => runner::Progress::Done(Err(io::Error::other("Build worker stopped"))),
            };
            if build.control.cancelled() {
                match event {
                    runner::Progress::Done(_) => {
                        self.build = None;
                        self.build_status = Some("■ cancelled".into());
                        self.compiler_issues.clear();
                        return;
                    }
                    runner::Progress::Line(line) => {
                        self.build_log.push_str(&line);
                        self.build_log.push('\n');
                    }
                    _ => {}
                }
                continue;
            }
            if self.build_path().as_ref() != Some(&path) {
                if matches!(event, runner::Progress::Done(_)) {
                    self.build = None;
                    self.build_status = None;
                    return;
                }
                continue;
            }
            match event {
                runner::Progress::Diagnostics(items) => self.compiler_issues = items,
                runner::Progress::Line(line) => {
                    self.build_log.push_str(&line);
                    self.build_log.push('\n');
                }
                runner::Progress::Skipped(i, n, program) => {
                    self.build_log.push_str(&format!(
                        "\n{} [{i}/{n}]  {program}\n",
                        self.strings.step_skipped
                    ));
                    self.build.as_mut().unwrap().steps.skipped.push(program);
                }
                runner::Progress::Step(i, n, program) => {
                    let status = format!("{} [{i}/{n}]  {program}", self.strings.step);
                    self.build_log.push_str(&format!("\n{status}\n"));
                    self.build.as_mut().unwrap().steps.ran.push(program);
                    self.build_status = Some(format!("● {i}/{n}"));
                }
                runner::Progress::Done(result) => {
                    let finished = self.build.take().unwrap();
                    self.jumps.failed =
                        (!matches!(result, Ok(true))).then(|| finished.path.clone());
                    let seconds = finished.started.elapsed().as_secs_f64();
                    self.build_summary = finished.steps.summary(seconds);
                    self.build_status =
                        Some(finished.steps.finished(seconds, matches!(result, Ok(true))));
                    let has_error = self.compiler_issues.iter().any(|d| !d.warning);
                    // O que se compila sozinho enquanto se escreve fica calado.
                    if !finished.automatic {
                        self.sound(if matches!(result, Ok(true)) {
                            Sound::Done
                        } else {
                            Sound::Failed
                        });
                    }
                    if matches!(result, Ok(true)) {
                        let viewing_build = self.viewer.selected.is_none() || !finished.automatic;
                        if viewing_build {
                            self.viewer.selected = None;
                            if let Some(pdf) = &mut self.pdf {
                                pdf.reload();
                            }
                        }
                        self.revision = crate::compiler::build_state::Revision::open(&path);
                        if finished.automatic
                            && let Some(rev) = &self.revision
                        {
                            self.collaboration.publish_saved(rev);
                        }
                        if self.show_pdf {
                            self.load_index_ahead(&path, ctx);
                        } else {
                            self.sync_index = None;
                        }
                        if !finished.automatic {
                            self.show_pdf = self.config.has(Module::Pdf)
                                && (!self.is_fast()
                                    || (!self.config.enable_viewer_tabs && self.show_pdf));
                        }
                    } else {
                        if !finished.automatic {
                            self.reveal(crate::panels::Panel::Problems);
                            self.config.show_problems_panel = true;
                            // Com o erro localizado, a lista leva até ele; sem
                            // isso, só o registro do compilador explica.
                            self.compiler_tab = !has_error;
                        }
                        let reason = match result {
                            Err(e) => {
                                message(&self.strings.compiler_error, "error", &e.to_string())
                            }
                            _ => message(
                                &self.strings.compiler_failed,
                                "error",
                                finished
                                    .steps
                                    .ran
                                    .last()
                                    .map(String::as_str)
                                    .unwrap_or_default(),
                            ),
                        };
                        self.build_log.push_str(&reason);
                        if !has_error {
                            self.compiler_issues.push(Diagnostic {
                                path: Some(path),
                                line: 1,
                                column: 1,
                                length: 1,
                                package: None,
                                warning: false,
                                compiler: true,
                                message: reason,
                            });
                        }
                    }
                }
            }
        }
    }

    pub(super) fn clean_build(&mut self) -> io::Result<()> {
        self.typst = None;
        self.sync_index = None;
        self.revision = None;
        self.queued_compile = None;
        if let Some(main) = self.build_path().filter(|p| crate::project::compiles(p)) {
            runner::clean_build(&main, self.project.project_root.as_deref())?;
        }
        Ok(())
    }

    pub(super) fn sound(&self, sound: Sound) {
        if self.config.has(Module::Sounds) {
            crate::sounds::play(sound);
        }
    }

    /// Refaz a lista de problemas só quando uma das origens dela mudou.
    pub(super) fn collect_issues(&mut self) {
        let revision = (self.analyzer.revision, self.live.revision);
        if self.issues_revision == revision
            && self.issues[self.first_compiler_issue..] == self.compiler_issues
        {
            return;
        }
        self.issues_revision = revision;
        self.issues = self.analyzer.diagnostics(self.active());
        self.issues.extend(self.live.issues().cloned());
        // TeX says the same about a reference, once it has run.
        let is_said = |own: &Diagnostic, other: &Diagnostic| {
            own.line == other.line
                && own.path == other.path
                && own
                    .message
                    .split_once(": ")
                    .is_some_and(|(_, name)| other.message.contains(name))
        };
        let own = self.project_problems();
        let own = own.into_iter();
        let compiled = &self.compiler_issues;
        self.issues
            .extend(own.filter(|own| !compiled.iter().any(|other| is_said(own, other))));
        self.first_compiler_issue = self.issues.len();
        self.issues.extend(self.compiler_issues.iter().cloned());
    }

    pub(super) fn build_path(&self) -> Option<PathBuf> {
        self.project
            .main_tex
            .clone()
            .or_else(|| self.buffers[0].path.clone())
    }

    pub(super) fn resolve_document(&mut self) {
        let document = &self.buffers[0];
        self.project.main_tex = document
            .path
            .as_deref()
            .filter(|p| crate::project::compiles(p) || bibliography(p))
            .map(|p| {
                if Format::of(p) != Format::Latex {
                    return crate::project::main_document(
                        p,
                        self.project.manual_main_tex.as_deref(),
                    );
                }
                crate::project::resolve_source(
                    p,
                    self.project.project_root.as_deref(),
                    self.project.manual_main_tex.as_deref(),
                    (!bibliography(p))
                        .then(|| document.rope().to_string())
                        .as_deref(),
                )
            });
    }
}
