use crate::{
    config::Config,
    editor::buffer::DocumentBuffer,
    history::{History, Snapshot, Trigger},
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
};

fn badge(version: &Snapshot) -> &'static str {
    match version.trigger {
        Trigger::Checkpoint => "Checkpoint",
        Trigger::Session => "Session",
        Trigger::Auto20m => "Auto 20m",
        Trigger::PreRestore => "Pre-Restore",
    }
}

// Gregorian calendar, splitting Unix days into 400-year cycles starting in March.
fn day(days: u64) -> String {
    format!("{} UTC", calendar_date(days))
}
pub(crate) fn calendar_date(days: u64) -> String {
    let z = days + 719468;
    let era = z / 146097;
    let d = z % 146097;
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let ordinal = d - (365 * y + y / 4 - y / 100);
    let m = (5 * ordinal + 2) / 153;
    let date = ordinal - (153 * m + 2) / 5 + 1;
    let month = (m + 2) % 12 + 1;
    let year = era * 400 + y + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{date:02}")
}

fn changed_files(version: &Snapshot, prev: Option<&Snapshot>) -> usize {
    let Some(prev) = prev else {
        return version.files.len();
    };
    version
        .files
        .iter()
        .filter(|(k, v)| prev.files.get(*k) != Some(*v))
        .count()
        + prev
            .files
            .keys()
            .filter(|k| !version.files.contains_key(*k))
            .count()
}

fn unified(name: &str, old: &str, new: &str) -> Vec<String> {
    if old == new {
        return vec!["No changes".into()];
    }
    let a: Vec<_> = old.split_inclusive('\n').collect();
    let b: Vec<_> = new.split_inclusive('\n').collect();
    let first = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[first..]
        .iter()
        .rev()
        .zip(b[first..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let from = first.saturating_sub(3);
    let skip = tail.saturating_sub(3);
    let a = &a[from..a.len() - skip];
    let b = &b[from..b.len() - skip];
    let start = |len| from + usize::from(len != 0);
    let mut lines = vec![
        format!("--- snapshot/{name}"),
        format!("+++ working/{name}"),
        format!(
            "@@ -{},{} +{},{} @@",
            start(a.len()),
            a.len(),
            start(b.len()),
            b.len()
        ),
    ];
    // Cap the alignment matrix for widely separated edits in large documents.
    let w = b.len() + 1;
    let size = (a.len() + 1).saturating_mul(w);
    let mut lcs = Vec::<u32>::new();
    if size <= 4_000_000 {
        lcs.resize(size, 0);
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                let k = i * w + j;
                lcs[k] = if a[i] == b[j] {
                    1 + lcs[k + w + 1]
                } else {
                    lcs[k + w].max(lcs[k + 1])
                };
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let (sign, line) = if i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
            (' ', a[i - 1])
        } else if j == b.len()
            || i < a.len() && (lcs.is_empty() || lcs[(i + 1) * w + j] >= lcs[i * w + j + 1])
        {
            i += 1;
            ('-', a[i - 1])
        } else {
            j += 1;
            ('+', b[j - 1])
        };
        lines.push(format!("{sign}{}", line.trim_end_matches('\n')));
        if !line.ends_with('\n') {
            lines.push("\\ No newline at end of file".into())
        }
    }
    lines
}

fn executable(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    let suffixes = [".exe", ".cmd", ".bat"];
    #[cfg(not(windows))]
    let suffixes = [""];
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .flat_map(|p| {
            suffixes
                .into_iter()
                .map(move |suffix| p.join(format!("{name}{suffix}")))
        })
        .find(|p| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            {
                p.is_file()
            }
        })
}

fn compare(program: PathBuf, old: String, current: String) -> io::Result<PathBuf> {
    let engine = ["pdflatex", "lualatex", "xelatex", "tectonic"]
        .into_iter()
        .find_map(executable)
        .ok_or_else(|| io::Error::other("No PDF LaTeX engine found in PATH"))?;
    compare_with_engine(program, engine, old, current)
}
fn compare_with_engine(
    program: PathBuf,
    engine: PathBuf,
    old: String,
    current: String,
) -> io::Result<PathBuf> {
    let cache = crate::config::cache_dir().join("build");
    fs::create_dir_all(&cache)?;
    let work = tempfile::Builder::new()
        .prefix("texterm-diff-")
        .tempdir_in(&cache)?;
    let dir = work.path();
    fs::write(dir.join("snapshot.tex"), old)?;
    fs::write(dir.join("working.tex"), current)?;
    let output = Command::new(program)
        .current_dir(dir)
        .args(["snapshot.tex", "working.tex"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "latexdiff failed: {}",
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(350)
                .collect::<String>()
        )));
    }
    fs::write(dir.join("comparison.tex"), output.stdout)?;
    let mut compiler = Command::new(&engine);
    if engine.file_stem().is_some_and(|s| s == "tectonic") {
        compiler.arg("--only-cached");
    } else {
        compiler.args([
            "-no-shell-escape",
            "-interaction=nonstopmode",
            "-halt-on-error",
        ]);
    }
    let result = compiler.current_dir(dir).arg("comparison.tex").output()?;
    let pdf = dir.join("comparison.pdf");
    if !result.status.success() || !pdf.is_file() {
        let log = String::from_utf8_lossy(&result.stdout);
        return Err(io::Error::other(format!(
            "Comparison failed. Select a standalone TeX document. {}",
            log.lines().find(|l| l.starts_with('!')).unwrap_or_default()
        )));
    }
    let output = cache.join(format!(
        "{}.pdf",
        dir.file_name().unwrap().to_string_lossy()
    ));
    fs::rename(pdf, &output)?;
    Ok(output)
}

struct Preview {
    old: String,
    current: String,
    lines: Vec<String>,
}
pub enum Outcome {
    Close,
    OpenPdf(PathBuf),
}

pub struct Timeline {
    history: History,
    root: PathBuf,
    versions: Vec<Snapshot>,
    selected: usize,
    file: String,
    preview: Option<Preview>,
    error: Option<String>,
    latexdiff: Option<PathBuf>,
    pending: Option<mpsc::Receiver<io::Result<PathBuf>>>,
    pub changed: bool,
}

impl Timeline {
    pub fn open(root: &Path) -> io::Result<Self> {
        let history = History::new(root)?;
        let versions = history.snapshots()?;
        let selected = versions.len().saturating_sub(1);
        Ok(Self {
            history,
            root: root.into(),
            versions,
            selected,
            file: String::new(),
            preview: None,
            error: None,
            latexdiff: executable("latexdiff"),
            pending: None,
            changed: false,
        })
    }

    fn buffer(&self, name: &str, buffers: &[DocumentBuffer]) -> io::Result<Option<usize>> {
        let target = self.history.path(name)?;
        let original = self.root.join(name);
        Ok(buffers.iter().position(|b| {
            !b.review_snapshot
                && b.path.as_ref().is_some_and(|p| {
                    p == &original
                        || p == &target
                        || p.canonicalize().is_ok_and(|path| path == target)
                })
        }))
    }

    fn preview(&self, buffers: &[DocumentBuffer]) -> io::Result<Preview> {
        let old = self
            .history
            .contents(&self.versions[self.selected], &self.file)?;
        let current = if let Some(index) = self.buffer(&self.file, buffers)? {
            buffers[index].rope().to_string()
        } else {
            match fs::read_to_string(self.history.path(&self.file)?) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
                result => result?,
            }
        };
        let lines = unified(&self.file, &old, &current);
        Ok(Preview {
            old,
            current,
            lines,
        })
    }

    fn restore(&mut self, full: bool, buffers: &mut [DocumentBuffer]) -> io::Result<()> {
        let version = &self.versions[self.selected];
        let mut edits = BTreeMap::new();
        let mut open = BTreeMap::new();
        for name in version.files.keys() {
            if (full || name == &self.file)
                && let Some(index) = self.buffer(name, buffers)?
            {
                let b = &buffers[index];
                if b.dirty {
                    edits.insert(name.clone(), b.rope().to_string());
                }
                open.insert(name.clone(), index);
            }
        }
        self.history.restore(
            version,
            (!full).then_some(self.file.as_str()),
            &edits,
            |name, text| {
                self.changed = true;
                if let Some(&index) = open.get(name) {
                    buffers[index].restore_history(text);
                }
            },
        )
    }

    fn timeline_rows(&mut self, ui: &mut egui::Ui) {
        let mut last = None;
        for (i, v) in self.versions.iter().enumerate().rev() {
            let seconds = v.timestamp / 1000;
            let date = seconds / 86400;
            if last != Some(date) {
                ui.strong(day(date));
                last = Some(date);
            }
            let count = changed_files(v, i.checked_sub(1).map(|j| &self.versions[j]));
            let pin = if v.pinned { " · Pinned" } else { "" };
            let title = format!(
                "{:02}:{:02} [{}{}]",
                seconds / 3600 % 24,
                seconds / 60 % 60,
                badge(v),
                pin
            );
            let mut clicked = ui.selectable_label(i == self.selected, title).clicked();
            if let Some(label) = &v.label {
                clicked |= ui
                    .add(
                        egui::Label::new(label)
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text(label)
                    .clicked();
            }
            ui.small(format!(
                "{count} changed file{}",
                if count == 1 { "" } else { "s" }
            ));
            if clicked {
                self.selected = i;
                self.preview = None;
                self.error = None;
            }
        }
    }
    fn details(&mut self, ui: &mut egui::Ui, buffers: &[DocumentBuffer]) {
        let version = &self.versions[self.selected];
        if version.files.is_empty() {
            ui.label("No files in this version.");
            return;
        }
        if !version.files.contains_key(&self.file) {
            self.file = version.files.keys().next().unwrap().clone();
            self.preview = None;
        }
        egui::ComboBox::from_id_salt("history_file")
            .width(ui.available_width())
            .truncate()
            .selected_text(&self.file)
            .show_ui(ui, |ui| {
                for name in version.files.keys() {
                    if ui
                        .add(egui::Button::selectable(self.file == *name, name).truncate())
                        .on_hover_text(name)
                        .clicked()
                    {
                        self.file = name.clone();
                        self.preview = None;
                        self.error = None;
                    }
                }
            })
            .response
            .on_hover_text(&self.file);
        if self.preview.is_none() && self.error.is_none() {
            match self.preview(buffers) {
                Ok(p) => self.preview = Some(p),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        if let Some(preview) = &self.preview {
            let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::both()
                .id_salt((version.id, &self.file))
                .min_scrolled_height(0.)
                .min_scrolled_width(0.)
                .max_width(ui.available_width())
                .max_height(ui.available_height())
                .auto_shrink([false, false])
                .show_rows(ui, row_height, preview.lines.len(), |ui, range| {
                    for line in &preview.lines[range] {
                        let mut text = egui::RichText::new(line).monospace();
                        if line.starts_with('+') {
                            text = text.color(ui.visuals().hyperlink_color);
                        }
                        if line.starts_with('-') {
                            text = text.color(ui.visuals().error_fg_color);
                        }
                        ui.add(egui::Label::new(text).extend());
                    }
                });
        }
    }
    fn compare_button(&mut self, ui: &mut egui::Ui, config: &Config, viewer: bool) {
        let ctx = ui.ctx().clone();
        if self.pending.is_some() {
            ui.spinner();
        } else if let (Some(program), Some(preview)) = (&self.latexdiff, &self.preview)
            && self.file.to_ascii_lowercase().ends_with(".tex")
            && super::widgets::tool_text(ui, config, "Compare PDF (latexdiff)").clicked()
        {
            if !viewer {
                self.error = Some("Enable the PDF viewer first.".into());
                return;
            }
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            self.error = None;
            let (program, old, current, ctx) = (
                program.clone(),
                preview.old.clone(),
                preview.current.clone(),
                ctx.clone(),
            );
            std::thread::spawn(move || {
                let _ = tx.send(compare(program, old, current));
                ctx.request_repaint();
            });
        }
    }

    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        config: &Config,
        buffers: &[DocumentBuffer],
        viewer: bool,
        close: &mut bool,
        restore: &mut Option<bool>,
    ) {
        ui.horizontal(|ui| {
            ui.heading("Version History");
            if super::widgets::tool_text(ui, config, "Refresh").clicked() {
                match self.history.snapshots() {
                    Ok(versions) => {
                        self.versions = versions;
                        self.selected = self.versions.len().saturating_sub(1);
                        self.preview = None;
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        });
        if self.versions.is_empty() {
            ui.label("No versions yet. Use File → Save Version... to create a checkpoint.");
            *close = super::widgets::tool_text(ui, config, "Close").clicked();
            return;
        }
        let width = ui.available_width();
        let gap = ui.spacing().item_spacing;
        let rows = if width < 580. { 2. } else { 1. };
        let footer = rows * (super::widgets::row_height(ui).ceil() + gap.y + 6.)
            + ui.text_style_height(&egui::TextStyle::Body)
            + gap.y * 2.;
        let height = (ui.available_height() - footer).max(0.);
        let (_, body) = ui.allocate_space(egui::vec2(width, height));
        let (mut left, mut right) = (body, body);
        if width < 740. {
            left.max.y = left.top() + height * 0.36;
            right.min.y = left.bottom() + gap.y;
        } else {
            left.max.x = left.left() + width * 0.32;
            right.min.x = left.right() + gap.x;
        }
        for (id, rect) in [("timeline", left), ("preview", right)] {
            let mut pane = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
            pane.shrink_clip_rect(rect);
            if id == "timeline" {
                egui::ScrollArea::vertical()
                    .min_scrolled_height(0.)
                    .max_height(rect.height())
                    .auto_shrink([false, false])
                    .show(&mut pane, |ui| self.timeline_rows(ui));
            } else {
                self.details(&mut pane, buffers);
            }
        }
        let message = self
            .error
            .as_deref()
            .unwrap_or("Restore backs up files and unsaved edits. Other files stay in place.");
        let mut text = egui::RichText::new(message);
        if self.error.is_some() {
            text = text.color(ui.visuals().error_fg_color);
        }
        ui.add(egui::Label::new(text).truncate())
            .on_hover_text(message);
        let actions = ui
            .horizontal_wrapped(|ui| {
                if self.preview.is_some() {
                    if super::widgets::tool_text(ui, config, "Restore File").clicked() {
                        *restore = Some(false);
                    }
                    if super::widgets::tool_text(ui, config, "Restore Full Snapshot").clicked() {
                        *restore = Some(true);
                    }
                }
                self.compare_button(ui, config, viewer);
                *close = super::widgets::tool_text(ui, config, "Close").clicked();
            })
            .response;
        #[cfg(test)]
        ui.data_mut(|d| d.insert_temp("history_actions".into(), actions.rect));
        let _ = actions;
    }
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        config: &Config,
        buffers: &mut [DocumentBuffer],
        viewer: bool,
    ) -> Option<Outcome> {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(path)) => return Some(Outcome::OpenPdf(path)),
                Ok(Err(e)) => {
                    self.error = Some(e.to_string());
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.error = Some("Comparison stopped".into());
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut close = false;
        let mut restore = None;
        let frame = super::styles::active(config)
            .modal_frame(&ctx.global_style(), crate::theme::palette(config));
        let viewport = ctx.content_rect().size();
        let outer = egui::vec2((viewport.x * 0.9).min(1100.), viewport.y * 0.85)
            .min(viewport - egui::Vec2::splat(32.));
        let size = (outer - frame.total_margin().sum()).max(egui::Vec2::ZERO);
        let modal = egui::Modal::new("version_history".into())
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_max_size(size);
                ui.set_min_size(size);
                self.contents(ui, config, buffers, viewer, &mut close, &mut restore);
            });
        if let Some(full) = restore {
            match self.restore(full, buffers) {
                Ok(()) => close = true,
                Err(e) => {
                    self.error = Some(format!("Restore failed: {e}"));
                    ctx.request_repaint();
                }
            }
        }
        (close || modal.should_close()).then_some(Outcome::Close)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeline_counts_additions_edits_and_removals_once() {
        let previous = Snapshot {
            id: 1,
            timestamp: 0,
            trigger: Trigger::Session,
            label: None,
            pinned: false,
            files: BTreeMap::from([
                ("same.tex".into(), "a".into()),
                ("ç ã é 🦀.tex".into(), "b".into()),
                ("removed.tex".into(), "c".into()),
            ]),
        };
        let mut next = previous.clone();
        next.files.remove("removed.tex");
        next.files.insert("added.tex".into(), "c".into());
        next.files.insert("ç ã é 🦀.tex".into(), "d".into());
        assert_eq!(changed_files(&previous, None), 3);
        assert_eq!(changed_files(&previous, Some(&previous)), 0);
        assert_eq!(changed_files(&next, Some(&previous)), 3);
    }

    #[test]
    fn long_history_fits_viewport() {
        let root = tempfile::tempdir().unwrap();
        let mut t = Timeline::open(root.path()).unwrap();
        t.latexdiff = Some("latexdiff".into());
        t.file = format!("{}main.tex", "directory/".repeat(30));
        t.versions = vec![
            Snapshot {
                id: 1,
                timestamp: 0,
                trigger: Trigger::Checkpoint,
                label: Some("label".repeat(100)),
                pinned: true,
                files: BTreeMap::from([(t.file.clone(), String::new())])
            };
            30
        ];
        t.preview = Some(Preview {
            old: String::new(),
            current: String::new(),
            lines: unified(&t.file, "old", &"x".repeat(250)),
        });
        for style in [crate::ui::styles::TUI, crate::ui::styles::MODERN] {
            let config = Config {
                ui_style: style.into(),
                ..Default::default()
            };
            let ctx = egui::Context::default();
            for size in [egui::vec2(1280., 720.), egui::vec2(800., 600.)] {
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                for _ in 0..3 {
                    ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |_| {
                            t.show(&ctx, &config, &mut [], true);
                        },
                    )
                    .textures_delta
                    .clear();
                }
                let modal = ctx.memory(|m| m.area_rect("version_history")).unwrap();
                let actions = ctx
                    .data(|d| d.get_temp::<egui::Rect>("history_actions".into()))
                    .unwrap();
                assert!(
                    screen.contains_rect(modal)
                        && modal.contains_rect(actions)
                        && modal.width() <= size.x * 0.9 + 1.
                        && modal.height() <= size.y * 0.85 + 1.,
                    "{style} {modal:?} {actions:?}"
                );
            }
        }
    }
    #[test]
    fn unicode_diff_preserves_lines_and_final_newline() {
        let lines = unified("ç.tex", "same\nã é 🦀\n", "same\nç 🦀");
        assert_eq!(
            &lines[2..],
            [
                "@@ -1,2 +1,2 @@",
                " same",
                "-ã é 🦀",
                "+ç 🦀",
                "\\ No newline at end of file"
            ]
        );
        assert_eq!(day(0), "1970-01-01 UTC");
        assert_eq!(day(11016), "2000-02-29 UTC");
    }
    #[test]
    #[cfg(windows)]
    fn isolated_comparison_pipeline() {
        let dir = tempfile::tempdir().unwrap();
        let diff = dir.path().join("diff.cmd");
        let engine = dir.path().join("engine.cmd");
        fs::write(&diff, "@echo off\r\ntype snapshot.tex working.tex\r\n").unwrap();
        fs::write(
            &engine,
            "@echo off\r\ncopy /b comparison.tex comparison.pdf > nul\r\n",
        )
        .unwrap();
        let pdf = compare_with_engine(diff, engine, "old".into(), "new".into()).unwrap();
        assert!(pdf.starts_with(crate::config::cache_dir().join("build")));
        assert_eq!(fs::read_to_string(pdf).unwrap(), "oldnew");
    }
    #[test]
    fn working_buffer_is_compared_saved_and_reloaded() {
        use crate::editor::buffer::BufferKind;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("main.tex");
        fs::write(&file, "old").unwrap();
        let h = History::new(dir.path()).unwrap();
        let version = h
            .snapshot(Trigger::Checkpoint, Some("label".into()), false)
            .unwrap();
        assert_eq!(badge(&version), "Checkpoint");
        assert!(version.pinned);
        let mut timeline = Timeline::open(dir.path()).unwrap();
        let ctx = egui::Context::default();
        for width in [510., 1100.] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 720.),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                timeline.show(ui.ctx(), &Config::default(), &mut [], true);
            });
            output.textures_delta.clear();
            assert_eq!(timeline.file, "main.tex");
        }
        let mut buffers = [DocumentBuffer::new(Some(file), BufferKind::Tex, "ç ã é 🦀")];
        buffers[0].dirty = true;
        assert_eq!(timeline.preview(&buffers).unwrap().current, "ç ã é 🦀");
        let changes = buffers[0].trace_mutations();
        timeline.restore(false, &mut buffers).unwrap();
        let (origin, revision, range, text) = changes.try_recv().unwrap();
        assert_eq!(origin, crate::editor::buffer::MutationOrigin::Restore);
        assert_eq!((revision, range, text.as_str()), (1, 0..7, "old"));
        assert_eq!(buffers[0].rope().to_string(), "old");
        assert!(!buffers[0].dirty);
        let versions = h.snapshots().unwrap();
        assert_eq!(
            h.contents(versions.last().unwrap(), "main.tex").unwrap(),
            "ç ã é 🦀"
        );
    }
}
