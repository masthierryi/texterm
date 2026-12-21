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

fn line_stats(old: &[u8], current: &[u8]) -> Option<String> {
    if old == current {
        return None;
    }
    if !crate::diff::textual(old) || !crate::diff::textual(current) {
        return Some("binary".into());
    }
    let lines =
        |b: &[u8]| crate::sync::contract::fragment_lf(std::str::from_utf8(b).unwrap()).into_owned();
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
    pub(crate) fn disk_revision(&self) -> crate::sync::paths::DiskRevision {
        crate::sync::paths::DiskRevision::new(&self.root, self.disk.as_deref())
    }

    pub(crate) fn reload(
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
            .and_then(crate::sync::contract::LineEnding::detect)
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

    fn timeline_rows(&mut self, ui: &mut egui::Ui, config: &Config) {
        let mut last = None;
        for (i, v) in self.versions.iter().enumerate().rev() {
            let seconds = v.timestamp / 1000;
            let date = seconds / 86400;
            if last != Some(date) {
                ui.strong(day(date));
                last = Some(date);
            }
            let pin = if v.pinned { " · Pinned" } else { "" };
            let time = format!(
                "{:02}:{:02} · {}{pin}",
                seconds / 3600 % 24,
                seconds / 60 % 60,
                badge(v)
            );
            let label = v
                .label
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| badge(v));
            let mut clicked = false;
            let p = crate::theme::palette(config);
            let modern = config.ui_style == super::styles::MODERN;
            egui::Frame::new()
                .fill(if modern { p.surface } else { p.bg })
                .corner_radius(if modern { 8 } else { 0 })
                .stroke((
                    1.,
                    if i == self.selected {
                        p.accent
                    } else {
                        p.border
                    },
                ))
                .inner_margin(8.)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 3.;
                    clicked = ui
                        .add(
                            egui::Button::selectable(
                                i == self.selected,
                                egui::RichText::new(label).strong(),
                            )
                            .truncate()
                            .min_size(egui::vec2(ui.available_width(), 0.)),
                        )
                        .on_hover_text(label)
                        .clicked();
                    clicked |= ui
                        .add(
                            egui::Label::new(egui::RichText::new(&time).small())
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(&time)
                        .clicked();
                });
            if clicked && i != self.selected {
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
            ui.weak("Matches current files");
            return;
        }
        ui.strong("Changes since snapshot");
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
        ui.horizontal(|ui| {
            ui.heading("Version History");
            if super::widgets::tool_text(ui, config, "Refresh").clicked() {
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
                if !self.versions[self.selected].files.is_empty()
                    && super::widgets::tool_text(ui, config, "Restore Full Snapshot").clicked()
                {
                    *restore = Some(true);
                }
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
    fn calendar_dates() {
        assert_eq!(day(0), "1970-01-01 UTC");
        assert_eq!(day(11016), "2000-02-29 UTC");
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
                timeline.show(ui.ctx(), &Config::default(), &mut []);
            });
            output.textures_delta.clear();
            assert_eq!(timeline.file, "main.tex");
        }
        let mut buffers = [DocumentBuffer::new(Some(file), BufferKind::Tex, "ç ã é 🦀")];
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
