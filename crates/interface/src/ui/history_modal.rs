//! A janela das versões salvas.
//!
//! Ideia central: uma linha do tempo à esquerda e, à direita, o que mudou desde a versão
//! escolhida; restaurar salva antes o estado atual, então também se desfaz. O disco é
//! conferido antes de trocar cada arquivo. Entra: `History`. Sai: arquivos restaurados.
use crate::i18n::{tr, tr_message};
use crate::{
    config::Config,
    editor::buffer::DocumentBuffer,
    history::{History, Snapshot, Trigger},
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

fn badge(version: &Snapshot) -> &'static str {
    match version.trigger {
        Trigger::Checkpoint => "Saved version",
        Trigger::Session => "Session",
        Trigger::Auto20m => "Automatic",
        Trigger::PreRestore => "Before a restore",
    }
}

fn line_stats(old: &[u8], current: &[u8]) -> Option<String> {
    if old == current {
        return None;
    }
    if !crate::diff::textual(old) || !crate::diff::textual(current) {
        return Some("binary".into());
    }
    let lines =
        |b: &[u8]| crate::line_endings::fragment_lf(std::str::from_utf8(b).unwrap()).into_owned();
    let (a, b) = (lines(old), lines(current));
    if a == b {
        return None;
    }
    let a: Vec<_> = a.split_inclusive('\n').collect();
    let b: Vec<_> = b.split_inclusive('\n').collect();
    let (mut added, mut removed) = (0, 0);
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, &a, &b) {
        if op.tag() != similar::DiffTag::Equal {
            added += op.new_range().len();
            removed += op.old_range().len();
        }
    }
    Some(format!("+{added} / -{removed}"))
}

struct Preview {
    old: Vec<u8>,
    current: Vec<u8>,
    disk: Option<Vec<u8>>,
}

pub struct Review {
    pub root: PathBuf,
    pub version: Snapshot,
    current: Vec<u8>,
    disk: Option<Vec<u8>>,
}

fn disk(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl Review {
    pub fn disk_revision(&self) -> crate::files::DiskRevision {
        crate::files::DiskRevision::new(&self.root, self.disk.as_deref())
    }

    pub fn reload(
        &mut self,
        name: &str,
        buffers: &[DocumentBuffer],
    ) -> io::Result<crate::diff::DiffDocument> {
        let mut timeline = Timeline::open(&self.root)?;
        timeline.selected = timeline
            .versions
            .iter()
            .position(|v| v == &self.version)
            .ok_or_else(|| io::Error::other("Snapshot no longer available."))?;
        let preview = timeline.read_preview(name, buffers)?;
        self.disk = preview.disk;
        self.current = preview.current;
        Ok(self.document(name, &preview.old))
    }

    fn document(&self, name: &str, old: &[u8]) -> crate::diff::DiffDocument {
        let mut doc = crate::diff::DiffDocument::history(
            name,
            format!("history:{}:{}", self.root.display(), self.version.id),
            old,
            &self.current,
        );
        doc.present = [
            self.version.files.contains_key(name),
            self.disk.is_some() || !self.current.is_empty(),
        ];
        if !doc.present[0] {
            doc.notice = Some("New working file. No snapshot version to restore.");
        }
        if let Some(eol) = self
            .disk
            .as_deref()
            .and_then(|s| std::str::from_utf8(s).ok())
            .and_then(crate::line_endings::LineEnding::detect)
        {
            doc.line_ending = eol;
        }
        doc
    }

    pub fn restore(
        &self,
        doc: &crate::diff::DiffDocument,
        hunk: Option<usize>,
        buffers: &mut [DocumentBuffer],
    ) -> io::Result<()> {
        let history = History::new(&self.root)?;
        let name = &doc.relative_path;
        let path = history.path(name)?;
        let index = buffers.iter().position(|b| {
            !b.review_snapshot
                && b.path.as_ref().is_some_and(|p| {
                    p == &path
                        || p == &self.root.join(name)
                        || p.canonicalize().is_ok_and(|v| v == path)
                })
        });
        let live = index.map(|i| buffers[i].rope().to_string().into_bytes());
        if disk(&path)? != self.disk
            || live
                .as_ref()
                .or(self.disk.as_ref())
                .map_or(&[][..], Vec::as_slice)
                != self.current
        {
            return Err(io::Error::other(
                "File changed. Reopen this comparison before restoring.",
            ));
        }
        let mut edits = BTreeMap::new();
        if let Some(i) = index
            && buffers[i].dirty
        {
            edits.insert(name.clone(), buffers[i].rope().to_string());
        }
        let replacement = hunk
            .map(|i| doc.restore_hunk(i).map_err(io::Error::other))
            .transpose()?;
        history.restore_with(
            &self.version,
            Some(name),
            &edits,
            replacement,
            Some(&self.disk_revision()),
            |_, text| {
                if let Some(i) = index {
                    buffers[i].restore_history(text);
                }
            },
        )
    }
}
pub enum Outcome {
    Close,
    Compare(Box<(crate::diff::DiffDocument, Review)>),
}

pub struct Timeline {
    history: History,
    root: PathBuf,
    versions: Vec<Snapshot>,
    selected: usize,
    file: String,
    preview: Option<Preview>,
    rows: Option<Vec<(String, String)>>,
    focused: bool,
    compare: bool,
    error: Option<String>,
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
            rows: None,
            focused: false,
            compare: false,
            error: None,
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
        self.read_preview(&self.file, buffers)
    }

    fn read_preview(&self, name: &str, buffers: &[DocumentBuffer]) -> io::Result<Preview> {
        let version = &self.versions[self.selected];
        let old = if version.files.contains_key(name) {
            self.history.bytes(version, name)?
        } else {
            Vec::new()
        };
        let disk = disk(&self.history.path(name)?)?;
        let current = if let Some(index) = self.buffer(name, buffers)?.filter(|&i| buffers[i].dirty)
        {
            buffers[index].rope().to_string().into_bytes()
        } else {
            disk.clone().unwrap_or_default()
        };
        Ok(Preview { old, current, disk })
    }

    fn differences(&self, buffers: &[DocumentBuffer]) -> io::Result<Vec<(String, String)>> {
        let version = &self.versions[self.selected];
        let mut files = self.history.working_files()?;
        files.extend(version.files.keys().cloned());
        let mut rows = Vec::new();
        for name in files {
            let p = self.read_preview(&name, buffers)?;
            let stats = if !version.files.contains_key(&name) {
                Some("new".into())
            } else if p.disk.is_none() && p.current.is_empty() {
                Some("deleted".into())
            } else {
                line_stats(&p.old, &p.current)
            };
            if let Some(stats) = stats {
                rows.push((name, stats));
            }
        }
        Ok(rows)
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

    /// As versões, da mais nova à mais antiga: o nome em cima, quando e por quê
    /// embaixo.
    fn timeline_rows(&mut self, ui: &mut egui::Ui, config: &Config) {
        let p = crate::theme::palette(config);
        let style = super::styles::active(config);
        ui.spacing_mut().item_spacing.y = 2.;
        for (i, v) in self.versions.iter().enumerate().rev() {
            let seconds = v.timestamp / 1000;
            let when = crate::calendar::ago(seconds);
            let reason = tr(badge(v));
            let label = v.label.as_deref().filter(|label| !label.is_empty());
            let pin = if v.pinned { tr(" · Pinned") } else { "" };
            let detail = match label {
                Some(_) => format!("{when} · {reason}{pin}"),
                None => format!("{when}{pin}"),
            };
            let line = ui.text_style_height(&egui::TextStyle::Body);
            let size = egui::vec2(ui.available_width(), line * 2. + 18.);
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            let is_on = i == self.selected;
            if is_on || response.hovered() {
                let fill = p.panel.lerp_to_gamma(p.fg, if is_on { 0.12 } else { 0.06 });
                ui.painter()
                    .rect_filled(rect, style.button_radius(config).min(6), fill);
            }
            let text = |text: &str, look: egui::TextStyle, color| {
                let font = look.resolve(ui.style());
                let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 20.);
                ui.painter().layout_job(job)
            };
            let name = text(label.unwrap_or(reason), egui::TextStyle::Body, p.fg);
            let detail = text(&detail, egui::TextStyle::Small, p.soft);
            let at = rect.min + egui::vec2(10., 8.);
            ui.painter().galley(at, name, p.fg);
            let at = rect.min + egui::vec2(10., 10. + line);
            ui.painter().galley(at, detail, p.soft);
            let date = crate::calendar::date(seconds / 86400);
            let (hour, minute) = (seconds / 3600 % 24, seconds / 60 % 60);
            let exact = format!("{date} {hour:02}:{minute:02} UTC");
            let name = label.unwrap_or(reason);
            if response.on_hover_text(format!("{name}\n{exact}")).clicked() && !is_on {
                self.selected = i;
                self.rows = None;
                self.preview = None;
                self.error = None;
            }
        }
    }

    fn details(&mut self, ui: &mut egui::Ui, config: &Config, buffers: &[DocumentBuffer]) {
        if self.rows.is_none() && self.error.is_none() {
            match self.differences(buffers) {
                Ok(rows) => {
                    self.file = rows
                        .first()
                        .map(|r| r.0.clone())
                        .or_else(|| self.versions[self.selected].files.keys().next().cloned())
                        .unwrap_or_default();
                    self.rows = Some(rows);
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        let Some(rows) = &self.rows else { return };
        if rows.is_empty() {
            ui.weak(tr("Matches current files"));
            return;
        }
        ui.strong(tr("Changes since snapshot"));
        for (name, stats) in rows {
            if super::widgets::file_row(ui, config, name, stats, "Check diff") {
                self.file = name.clone();
                match self.preview(buffers) {
                    Ok(p) => {
                        self.preview = Some(p);
                        self.compare = true;
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
                break;
            }
        }
    }

    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        config: &Config,
        buffers: &[DocumentBuffer],
        close: &mut bool,
        restore: &mut Option<bool>,
    ) {
        super::dialogs::modal_head(ui, config, "Version History", |ui| {
            let again = super::shell::head_button(ui, config, "restart", "Refresh", false);
            if again.clicked() {
                match self.history.snapshots() {
                    Ok(versions) => {
                        let id = self.versions.get(self.selected).map(|v| v.id);
                        self.selected = versions
                            .iter()
                            .position(|v| Some(v.id) == id)
                            .unwrap_or_else(|| versions.len().saturating_sub(1));
                        self.versions = versions;
                        self.rows = None;
                        self.preview = None;
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        });
        if self.versions.is_empty() {
            let why = "The program saves one when a session opens and closes. Use File → Save Version... to add your own.";
            super::dialogs::nothing_yet(ui, config, "history", "No versions available", why, "");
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
        if width < 600. {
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
                    .show(&mut pane, |ui| self.timeline_rows(ui, config));
            } else {
                egui::ScrollArea::vertical()
                    .min_scrolled_height(0.)
                    .max_height(rect.height())
                    .auto_shrink([false, false])
                    .show(&mut pane, |ui| self.details(ui, config, buffers));
            }
        }
        let message = &self.error.as_deref().map_or_else(
            || tr("The current files are saved as a version before a restore.").to_owned(),
            tr_message,
        );
        let mut text = egui::RichText::new(message).color(ui.visuals().weak_text_color());
        if self.error.is_some() {
            text = text.color(ui.visuals().error_fg_color);
        }
        ui.add(egui::Label::new(text).truncate())
            .on_hover_text(message);
        let size = egui::vec2(ui.available_width(), super::widgets::row_height(ui));
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let actions = ui
            .allocate_ui_with_layout(size, layout, |ui| {
                if !self.versions[self.selected].files.is_empty()
                    && super::widgets::primary(ui, config, "Restore Full Snapshot").clicked()
                {
                    *restore = Some(true);
                }
                *close = super::widgets::tool_text(ui, config, "Close").clicked();
            })
            .response;
        #[cfg(any(test, feature = "testing"))]
        ui.data_mut(|d| d.insert_temp("history_actions".into(), actions.rect));
        let _ = actions;
    }
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        config: &Config,
        buffers: &mut [DocumentBuffer],
    ) -> Option<Outcome> {
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused {
            self.rows = None;
            self.error = None;
        }
        self.focused = focused;
        let mut close = false;
        let mut restore = None;
        let frame = super::styles::active(config)
            .modal_frame(&ctx.global_style(), crate::theme::palette(config));
        let viewport = ctx.content_rect().size();
        let outer = egui::vec2((viewport.x * 0.9).min(860.), (viewport.y * 0.85).min(610.))
            .min(viewport - egui::Vec2::splat(32.));
        let size = (outer - frame.total_margin().sum()).max(egui::Vec2::ZERO);
        let modal = egui::Modal::new("version_history".into())
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_max_size(size);
                ui.set_min_size(size);
                self.contents(ui, config, buffers, &mut close, &mut restore);
            });
        if std::mem::take(&mut self.compare)
            && let Some(p) = self.preview.take()
        {
            let version = self.versions[self.selected].clone();
            let review = Review {
                root: self.root.clone(),
                version,
                current: p.current,
                disk: p.disk,
            };
            return Some(Outcome::Compare(Box::new((
                review.document(&self.file, &p.old),
                review,
            ))));
        }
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
    fn selected_snapshot_vs_working_tree() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("ç ã é 😀.tex");
        let h = History::new(root.path()).unwrap();
        fs::write(&file, "previous").unwrap();
        h.snapshot(Trigger::Checkpoint, None, false).unwrap();
        fs::write(&file, "one\r\ntwo\r\n").unwrap();
        h.snapshot(Trigger::Checkpoint, None, false).unwrap();
        let timeline = Timeline::open(root.path()).unwrap();
        assert!(timeline.differences(&[]).unwrap().is_empty());
        fs::write(&file, "one\nthree\nfour\n").unwrap();
        fs::write(root.path().join("added.tex"), "new").unwrap();
        assert_eq!(
            timeline.differences(&[]).unwrap(),
            vec![
                ("added.tex".into(), "new".into()),
                ("ç ã é 😀.tex".into(), "+2 / -1".into())
            ]
        );
    }

    #[test]
    fn long_history_fits_viewport() {
        let root = tempfile::tempdir().unwrap();
        let mut t = Timeline::open(root.path()).unwrap();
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
        t.rows = Some(vec![(t.file.clone(), "+123 / -456".into())]);
        t.focused = true;
        t.preview = Some(Preview {
            old: vec![],
            current: vec![],
            disk: None,
        });
        for style in &crate::ui::styles::names() {
            let style = style.as_str();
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
                            t.show(&ctx, &config, &mut []);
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
    fn working_buffer_is_compared_saved_and_reloaded() {
        use crate::editor::buffer::BufferKind;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("main.tex");
        fs::write(&file, "old").unwrap();
        let h = History::new(dir.path()).unwrap();
        let version = h
            .snapshot(Trigger::Checkpoint, Some("label".into()), false)
            .unwrap();
        assert_eq!(badge(&version), "Saved version");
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
                timeline.show(ui.ctx(), &Config::default(), &mut []);
            });
            output.textures_delta.clear();
            assert_eq!(timeline.file, "main.tex");
        }
        let mut buffers = [DocumentBuffer::new(
            Some(file),
            BufferKind::Document,
            "ç ã é 🦀",
        )];
        buffers[0].dirty = true;
        assert_eq!(
            timeline.preview(&buffers).unwrap().current,
            "ç ã é 🦀".as_bytes()
        );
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
