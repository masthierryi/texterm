//! The tab that compares two versions of a file, side by side or in one column.
//!
//! The idea: it is a tab of the editor that is not a document; the choices of a conflict
//! stay in it until they are applied, and closing without applying changes nothing. In: a
//! `DiffDocument`. Out: the resolved text, or the stretch to stage in Git.
use super::{history_modal, widgets};
use crate::i18n::tr;
use crate::{
    config::Config,
    diff::{DiffDocument, DiffHunk, Resolution},
    files::DiskRevision,
    integrations::git,
    theme::{self, Palette},
};
use egui::{Align, Align2, Color32, FontId, RichText, Ui, vec2};

pub enum Source {
    History(Box<history_modal::Review>),
    Git(Box<git::Revision>),
    GitSnapshot(bool),
    Session,
    /// Another program changed a file with unsaved edits here.
    Disk,
    /// Written by the AI for this text.
    Proposal(ropey::Rope),
}

impl Source {
    /// How both sides are called on the buttons.
    fn sides(&self) -> [&'static str; 2] {
        match self {
            Self::Disk => ["Use disk version", "Use editor version"],
            Self::Proposal(_) => ["Keep current", "Use suggestion"],
            _ => ["Keep Local", "Use Remote"],
        }
    }
}

pub enum Action {
    Step(bool),
    Reload,
    Apply,
    Abort,
    Restore(Option<usize>),
    /// Takes the suggestion of someone out of the list, without writing it.
    Refuse,
    Go(Go),
}

/// Another suggestion of the ones that wait.
#[derive(Clone, Copy)]
pub enum Go {
    Previous,
    Next,
    /// Leaves this one waiting. After the last one, the review ends.
    Skip,
    To(usize),
}

/// Who suggested what a comparison shows, and which of the waiting ones it is.
#[derive(Default)]
pub struct About {
    pub author: String,
    pub date: String,
    pub file: String,
    pub reason: String,
    /// Why it can only be rejected.
    pub blocked: Option<String>,
    /// Which of the waiting ones it is, from 0.
    pub at: usize,
    /// The author with the file, and the reason, of each.
    pub waiting: Vec<(String, String)>,
    /// What is wrong with the files that could not be read.
    pub broken: Vec<String>,
}

impl About {
    /// Who, why and where, and `1 of 5`, which opens the list.
    fn show(&self, ui: &mut Ui, c: &Config) -> Option<Go> {
        let mut to = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.strong(&self.author);
            let when = [self.file.as_str(), &self.date];
            let when = when.into_iter().filter(|text| !text.is_empty());
            ui.weak(when.collect::<Vec<_>>().join(" · "));
            let count = self.waiting.len();
            let place = tr("{at} of {count}").replace("{at}", &(self.at + 1).to_string());
            let mut place = place.replace("{count}", &count.to_string());
            if !self.broken.is_empty() {
                place += " (!)";
            }
            let list = widgets::tool_text(ui, c, &place).on_hover_text(tr("All the suggestions"));
            let names = self.waiting.iter().enumerate();
            let names: Vec<_> = names
                .map(|(i, (name, _))| format!("{}. {name}", i + 1))
                .collect();
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            let describe = |i: usize| {
                let reason = self.waiting.get(i).map(|(_, reason)| reason.clone());
                let lines = reason.into_iter().filter(|reason| !reason.is_empty());
                let lines: Vec<_> = lines.chain(self.broken.iter().cloned()).collect();
                lines.join("\n")
            };
            let picked = widgets::options_popup(&list, &names, Some(self.at), None, describe);
            to = picked.map(Go::To);
            if count > 1 {
                for (label, go) in [("Previous", Go::Previous), ("Next", Go::Next)] {
                    if widgets::tool_text(ui, c, label).clicked() {
                        to = Some(go);
                    }
                }
            }
        });
        if !self.reason.is_empty() {
            ui.add(egui::Label::new(&self.reason).wrap());
        }
        to
    }
}

struct BinaryPreview {
    details: String,
    texture: Option<egui::TextureHandle>,
}

fn thumbnail(path: &str, bytes: &[u8]) -> Option<egui::ColorImage> {
    let ext = std::path::Path::new(path)
        .extension()?
        .to_str()?
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    ) {
        return None;
    }
    let format = image::ImageFormat::from_extension(ext)?;
    let mut decoder = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    decoder.limits(limits);
    let rgba = decoder.decode().ok()?.thumbnail(240, 160).into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        &rgba,
    ))
}

impl BinaryPreview {
    fn new(ctx: &egui::Context, path: &str, bytes: &[u8]) -> Self {
        let hash = crate::files::sha256_hex(bytes);
        Self {
            details: format!("{} bytes · SHA-256 {:.12}", bytes.len(), hash),
            texture: thumbnail(path, bytes)
                .map(|img| ctx.load_texture(path, img, egui::TextureOptions::LINEAR)),
        }
    }
}

pub struct DiffView {
    pub document: DiffDocument,
    pub source: Source,
    current: Option<usize>,
    jump: bool,
    previews: Option<[BinaryPreview; 2]>,
    pub disk: Vec<DiskRevision>,
    pub stale: bool,
    /// Only in the suggestion of a person.
    pub about: Option<About>,
}

#[derive(Default)]
pub struct Tabs {
    pub views: Vec<DiffView>,
    pub active: Option<usize>,
    pub discard: Option<usize>,
    pub focused: bool,
    pub queued: Option<(String, git::Visit)>,
}
impl Tabs {
    pub fn open(&mut self, document: DiffDocument, source: Source) {
        let existing = self.views.iter().position(|v| {
            v.document.source_ref == document.source_ref
                && v.document.relative_path == document.relative_path
        });
        if let Some(i) = existing {
            if matches!(source, Source::GitSnapshot(_)) {
                self.views[i].replace(document, vec![]);
            }
            self.active = Some(i);
            return;
        }
        let disk = match &source {
            Source::Git(r) => vec![r.disk()],
            Source::History(r) => vec![r.disk_revision()],
            _ => vec![],
        };
        self.views.push(DiffView {
            document,
            source,
            current: None,
            jump: false,
            previews: None,
            disk,
            stale: false,
            about: None,
        });
        self.active = Some(self.views.len() - 1);
        // It is opened to see what changed, and not the top of the file.
        self.views.last_mut().unwrap().edge(true);
    }

    pub fn recheck(&mut self) {
        for view in &mut self.views {
            view.recheck();
        }
    }

    pub fn request_close(&mut self, index: usize) -> bool {
        if self.views[index].has_draft() {
            self.discard = Some(index);
            return false;
        }
        true
    }

    pub fn close(&mut self, index: usize) {
        self.views.remove(index);
        self.discard = self
            .discard
            .filter(|&i| i != index)
            .map(|i| if i > index { i - 1 } else { i });
        self.active = self
            .active
            .filter(|&i| i != index)
            .map(|i| if i > index { i - 1 } else { i });
    }
    pub fn remove(&mut self, matches: impl Fn(&DiffView) -> bool) {
        for i in (0..self.views.len()).rev() {
            if matches(&self.views[i]) {
                self.close(i);
            }
        }
    }
}

impl DiffView {
    pub fn replace(&mut self, document: DiffDocument, disk: Vec<DiskRevision>) {
        self.document = document;
        self.disk = disk;
        self.stale = false;
        self.previews = None;
        self.edge(true);
    }

    pub fn recheck(&mut self) {
        self.stale |= self
            .disk
            .iter()
            .any(|r| !r.matches(&self.document.relative_path));
    }

    pub fn has_draft(&self) -> bool {
        // The conversation still has it.
        if matches!(self.source, Source::Proposal(_)) {
            return false;
        }
        self.document.whole != Resolution::Pending
            || self
                .document
                .hunks
                .iter()
                .any(|h| h.resolution != Resolution::Pending)
    }

    pub fn edge(&mut self, forward: bool) {
        let count = self.document.hunks.len();
        self.current = count
            .checked_sub(1)
            .map(|last| if forward { 0 } else { last });
        self.jump = self.current.is_some();
    }

    pub fn step(&mut self, forward: bool) -> bool {
        let current = self.current.unwrap_or(0);
        let next = if forward {
            current.checked_add(1)
        } else {
            current.checked_sub(1)
        };
        if let Some(i) = next.filter(|i| *i < self.document.hunks.len()) {
            self.current = Some(i);
            self.jump = true;
            true
        } else {
            false
        }
    }

    pub fn caption(&self) -> String {
        match &self.source {
            Source::History(r) => format!("Δ #{}", r.version.id),
            Source::Git(_) => "Δ Git".into(),
            Source::GitSnapshot(true) => "Δ Staged".into(),
            Source::GitSnapshot(false) => "Δ Changes".into(),
            Source::Session => "Δ Session".into(),
            Source::Disk => "Δ Disk".into(),
            Source::Proposal(_) => "Δ Suggestion".into(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, c: &Config, blocked: Option<&str>) -> Option<Action> {
        let id = egui::Id::new((
            "diff",
            &self.document.source_ref,
            &self.document.relative_path,
        ));
        ui.push_id(id, |ui| self.contents(ui, c, blocked)).inner
    }

    fn contents(&mut self, ui: &mut Ui, c: &Config, blocked: Option<&str>) -> Option<Action> {
        let p = theme::palette(c);
        let mut action = None;
        if self.stale {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(p.warning, tr("File changed on disk ·"));
                if widgets::tool_text(ui, c, "Reload diff").clicked() {
                    action = Some(Action::Reload);
                }
            });
        }
        let blocked = self
            .stale
            .then_some("Reload the changed file first.")
            .or(blocked)
            .or(self
                .about
                .as_ref()
                .and_then(|about| about.blocked.as_deref()));
        let doc = &mut self.document;
        let snapshot = matches!(self.source, Source::GitSnapshot(_));
        let history = matches!(self.source, Source::History(_)) || snapshot;
        let title = match self.source {
            Source::History(_) => "Version History",
            Source::Git(_) => "Git Conflict",
            Source::GitSnapshot(true) => "Staged Changes",
            Source::GitSnapshot(false) => "Changes",
            Source::Session => "Session Conflict",
            Source::Disk => "Changed on disk",
            Source::Proposal(_) => "Suggestion",
        };
        let is_proposal = matches!(self.source, Source::Proposal(_));
        let count = doc.hunks.len();
        let whole = doc.non_textual_reason.is_some();
        let total = if whole { 1 } else { count };
        let pending = doc.pending();
        let reason = doc
            .error
            .or(blocked)
            .or((pending > 0).then_some("Resolve all pending hunks before applying."));
        // Outside the project the name is the whole path.
        let name = crate::privacy::shown(&doc.relative_path);
        if let Some(about) = &self.about {
            action = about.show(ui, c).map(Action::Go).or(action);
        }
        let is_of_person = self.about.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if !is_of_person {
                ui.add(egui::Label::new(RichText::new(&name).strong()).wrap())
                    .on_hover_text(&name);
                ui.label(
                    RichText::new(format!(" {title} "))
                        .background_color(p.accent.gamma_multiply(0.16))
                        .color(p.fg),
                );
            }
            if !history && !is_proposal {
                ui.label(format!("{}/{} resolved", total - pending, total));
            }
            if !is_of_person && (count > 0 || !history) {
                for (label, forward) in [("Prev hunk", false), ("Next hunk", true)] {
                    if widgets::tool_text(ui, c, label).clicked() {
                        action = Some(Action::Step(forward));
                    }
                }
            }
            if history {
                if !snapshot
                    && ui
                        .add_enabled(
                            blocked.is_none() && doc.present[0] && !whole,
                            |ui: &mut Ui| widgets::primary(ui, c, "Restore file"),
                        )
                        .on_disabled_hover_text(
                            blocked.or(doc.non_textual_reason).unwrap_or_default(),
                        )
                        .clicked()
                {
                    action = Some(Action::Restore(None));
                }
            } else {
                if !whole && count != 0 && !is_proposal {
                    let labels = if matches!(self.source, Source::Disk) {
                        ["Use disk version for all", "Use editor version for all"]
                    } else {
                        ["Accept All Local", "Accept All Remote"]
                    };
                    for (label, value) in labels
                        .into_iter()
                        .zip([Resolution::KeepLocal, Resolution::UseRemote])
                    {
                        if widgets::tool_text(ui, c, label).clicked() {
                            doc.select_all(value);
                        }
                    }
                }
                if ui
                    .add_enabled(reason.is_none(), |ui: &mut Ui| {
                        let label = match self.source {
                            Source::Disk => "Merge and save",
                            Source::Proposal(_) => "Accept",
                            _ => "Apply & Mark Resolved",
                        };
                        widgets::primary(ui, c, label)
                    })
                    .on_disabled_hover_text(reason.unwrap_or_default())
                    .clicked()
                {
                    action = Some(Action::Apply);
                }
                if is_proposal {
                    let answers = match is_of_person {
                        true => vec![("Reject", Action::Refuse), ("Skip", Action::Go(Go::Skip))],
                        false => vec![("Discard", Action::Abort)],
                    };
                    for (label, answer) in answers {
                        if widgets::tool_text(ui, c, label).clicked() {
                            action = Some(answer);
                        }
                    }
                }
                if matches!(self.source, Source::Git(_))
                    && ui
                        .add_enabled(blocked.is_none(), |ui: &mut Ui| {
                            widgets::tool_text(ui, c, "Abort Merge")
                        })
                        .on_disabled_hover_text(blocked.unwrap_or_default())
                        .clicked()
                {
                    action = Some(Action::Abort);
                }
            }
        });
        if let Some(msg) = doc.error.or(blocked.filter(|_| !self.stale)).or(doc.notice) {
            ui.colored_label(p.warning, tr(msg));
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("body")
            .auto_shrink([false, false])
            .min_scrolled_height(0.)
            .show(ui, |ui| {
                if matches!(self.source, Source::Session) {
                    ui.weak(tr(
                        "Local = original on disk · Remote = isolated session copy",
                    ));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("− {}", doc.left_label))
                            .color(p.fg)
                            .background_color(removed(p)),
                    );
                    ui.label(
                        RichText::new(format!("+ {}", doc.right_label))
                            .color(p.fg)
                            .background_color(added(p)),
                    );
                    if doc.non_textual_reason.is_none() && count == 0 && doc.error.is_none() {
                        ui.weak(if history {
                            "No changes"
                        } else {
                            "No overlapping edits. External changes are preserved."
                        });
                    }
                });
                if let Some(msg) = doc.non_textual_reason {
                    ui.label(msg);
                    if let Some(bytes) = &doc.binary {
                        let previews = self.previews.get_or_insert_with(|| {
                            bytes
                                .each_ref()
                                .map(|data| BinaryPreview::new(ui.ctx(), &doc.relative_path, data))
                        });
                        ui.columns(2, |cols| {
                            let labels = if history {
                                [doc.left_label, doc.right_label.as_str()]
                            } else {
                                ["Local", "Remote"]
                            };
                            for ((col, label), preview) in cols.iter_mut().zip(labels).zip(previews)
                            {
                                col.strong(label);
                                col.add(egui::Label::new(&preview.details).wrap());
                                if let Some(texture) = &preview.texture {
                                    col.add(
                                        egui::Image::new(texture)
                                            .max_width(col.available_width())
                                            .max_height(160.)
                                            .maintain_aspect_ratio(true),
                                    );
                                }
                            }
                        });
                    }
                    if !history {
                        ui.horizontal_wrapped(|ui| {
                            for (i, label, choice) in [
                                (0, "Keep Local file", Resolution::KeepLocal),
                                (1, "Use Remote file", Resolution::UseRemote),
                            ] {
                                if !doc.present[i] && i == 1 && !doc.present[0] {
                                    continue;
                                }
                                let label = if doc.present[i] { label } else { "Delete file" };
                                if resolution_button(ui, c, label, &choice, &doc.whole).clicked() {
                                    doc.whole = choice;
                                }
                            }
                        });
                    }
                    return;
                }
                let mut rows = Rows::new(ui, p);
                for (index, h) in doc.hunks.iter_mut().enumerate() {
                    rows.draw(ui, &h.context, ' ', false);
                    let header = ui
                        .push_id(index, |ui| {
                            egui::Frame::new()
                                .fill(p.surface)
                                .inner_margin(4.)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        ui.monospace(format!(
                                            "@@ −{} +{} @@",
                                            h.old.start + 1,
                                            h.new.start + 1
                                        ));
                                        if snapshot || history && !doc.present[0] {
                                            return;
                                        }
                                        if history {
                                            if ui
                                                .add_enabled(blocked.is_none(), |ui: &mut Ui| {
                                                    widgets::tool_text(ui, c, "Restore hunk")
                                                })
                                                .clicked()
                                            {
                                                action = Some(Action::Restore(Some(index)));
                                            }
                                        } else {
                                            controls(ui, c, h, self.source.sides());
                                        }
                                    });
                                    if let Some(base) = &h.base {
                                        egui::CollapsingHeader::new(
                                            RichText::new(tr("Base (common ancestor)")).weak(),
                                        )
                                        .default_open(false)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(base).monospace().weak(),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    }
                                    if let Resolution::Custom(text) = &mut h.resolution {
                                        egui::ScrollArea::vertical()
                                            .id_salt("custom_scroll")
                                            .max_height(160.)
                                            .min_scrolled_height(0.)
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::TextEdit::multiline(text)
                                                        .font(egui::TextStyle::Monospace)
                                                        .desired_width(ui.available_width())
                                                        .desired_rows(2)
                                                        .id_salt("custom"),
                                                );
                                            });
                                    }
                                })
                        })
                        .response;
                    if self.jump && self.current == Some(index) {
                        header.scroll_to_me(Some(Align::Min));
                        self.jump = false;
                    }
                    rows.draw(ui, &h.left, '-', !history);
                    rows.draw(ui, &h.right, '+', !history);
                }
                rows.draw(ui, &doc.tail, ' ', false);
            });
        action
    }
}

fn resolution_button(
    ui: &mut Ui,
    c: &Config,
    label: &str,
    choice: &Resolution,
    current: &Resolution,
) -> egui::Response {
    let p = theme::palette(c);
    let tint = match choice {
        Resolution::KeepLocal => Some(p.accent),
        Resolution::UseRemote => Some(p.warning),
        _ => None,
    };
    widgets::tinted_choice_button(ui, c, label, choice == current, tint)
}

fn controls(ui: &mut Ui, c: &Config, h: &mut DiffHunk, sides: [&str; 2]) {
    for (label, choice) in [
        (sides[0], Resolution::KeepLocal),
        (sides[1], Resolution::UseRemote),
        ("Keep Both", Resolution::KeepBoth),
    ] {
        if resolution_button(ui, c, label, &choice, &h.resolution).clicked() {
            h.resolution = choice;
        }
    }
    let editing = matches!(h.resolution, Resolution::Custom(_));
    if widgets::choice_button(ui, c, "Edit Result", editing).clicked() && !editing {
        h.resolution = Resolution::Custom(h.result().unwrap_or_else(|_| h.left.clone()));
    }
    if h.resolution == Resolution::Pending {
        ui.weak(tr("Pending"));
    }
}

fn removed(p: Palette) -> Color32 {
    p.error
        .lerp_to_gamma(Color32::from_rgb(222, 65, 69), 0.55)
        .gamma_multiply(0.17)
}
fn added(p: Palette) -> Color32 {
    p.bg.lerp_to_gamma(Color32::from_rgb(41, 184, 96), 0.85)
        .gamma_multiply(0.17)
}

struct Rows {
    p: Palette,
    font: FontId,
    height: f32,
    digit: f32,
    old: usize,
    new: usize,
}
impl Rows {
    fn new(ui: &Ui, p: Palette) -> Self {
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let digit = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
        Self {
            p,
            font,
            digit,
            height: ui.text_style_height(&egui::TextStyle::Monospace).ceil() + 4.,
            old: 0,
            new: 0,
        }
    }

    fn draw(&mut self, ui: &mut Ui, text: &str, sign: char, accent: bool) {
        if text.is_empty() {
            return;
        }
        let width = ui.available_width();
        let gutter = (self.digit * 5.5).min(width * 0.19);
        let offset = 2. * gutter + 3. * self.digit;
        let body = (width - offset).max(self.digit);
        let p = self.p;
        let color = match sign {
            '-' => removed(p),
            '+' => added(p),
            _ => Color32::TRANSPARENT,
        };
        let start = ui.next_widget_position();
        let mut y = start.y;
        let clip = ui.clip_rect();
        let painter = ui.painter();
        // Reserves everything at once. Only the short lines in sight need to be laid out.
        for line in text.split_inclusive('\n') {
            let last = !line.ends_with('\n');
            let line = line.strip_suffix('\n').unwrap_or(line);
            self.old += usize::from(sign != '+');
            self.new += usize::from(sign != '-');
            let short = !last && !line.contains('\t') && (line.len() as f32) * self.digit <= body;
            if short && (y + self.height < clip.top() || y > clip.bottom()) {
                y += self.height;
                continue;
            }
            let display = if last {
                format!("{line}  ⟨no final newline⟩")
            } else {
                line.to_owned()
            };
            let galley = painter.layout(display, self.font.clone(), p.fg, body);
            let height = self.height.max(galley.size().y.ceil() + 4.);
            let rect = egui::Rect::from_min_size(egui::pos2(start.x, y), vec2(width, height));
            y += height;
            if !clip.intersects(rect) {
                continue;
            }
            painter.rect_filled(rect, 0, color);
            let x = rect.left();
            let top = rect.top() + 2.;
            painter.rect_filled(
                egui::Rect::from_min_size(rect.min, vec2(gutter * 2., height)),
                0,
                p.fg.gamma_multiply(0.05),
            );
            if accent {
                painter.vline(x + 1., rect.y_range(), (3., p.warning));
            }
            for (column, value, show) in [(1., self.old, sign != '+'), (2., self.new, sign != '-')]
            {
                let edge = x + column * gutter;
                painter.vline(edge, rect.y_range(), (1., p.border.gamma_multiply(0.6)));
                if show {
                    painter.text(
                        egui::pos2(edge - 4., top),
                        Align2::RIGHT_TOP,
                        value,
                        self.font.clone(),
                        p.muted,
                    );
                }
            }
            painter.text(
                egui::pos2(x + 2. * gutter + self.digit, top),
                Align2::LEFT_TOP,
                sign,
                self.font.clone(),
                p.fg,
            );
            painter.galley(egui::pos2(x + offset, top), galley, p.fg);
        }
        let spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.;
        ui.allocate_space(vec2(width, y - start.y));
        ui.spacing_mut().item_spacing.y = spacing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn git_snapshots_deduplicate_each_side_and_refresh() {
        let mut tabs = Tabs::default();
        let path = "ç ã é 🙂.tex";
        for (staged, after) in [(true, "first"), (false, "work"), (true, "latest")] {
            let doc = DiffDocument::history(
                path,
                format!("git-inspect:{staged}:repo"),
                b"base",
                after.as_bytes(),
            );
            tabs.open(doc, Source::GitSnapshot(staged));
        }
        assert_eq!(tabs.views.len(), 2);
        assert_eq!(tabs.active, Some(0));
        assert_eq!(tabs.views[0].document.hunks[0].right, "latest");
        assert!(tabs.request_close(0));
    }
    #[test]
    fn dedup_preserves_drafts_and_close_only_discards_memory() {
        let dir = tempfile::tempdir().unwrap();
        let path = "nested/ç ã é 🦀.tex";
        let doc = DiffDocument::session(
            path,
            dir.path().display().to_string(),
            None,
            Some(b"a"),
            Some(b"b"),
            false,
        );
        let mut tabs = Tabs::default();
        tabs.open(doc.clone(), Source::Session);
        assert!(tabs.request_close(0));
        assert!(tabs.discard.is_none());
        tabs.views[0].document.select_all(Resolution::KeepBoth);
        assert!(!tabs.request_close(0));
        assert_eq!(tabs.discard.take(), Some(0));
        tabs.active = None;
        tabs.open(doc, Source::Session);
        assert_eq!(tabs.active, Some(0));
        assert_eq!(tabs.views.len(), 1);
        assert_eq!(tabs.views[0].document.resolve().unwrap(), "a\nb");
        tabs.close(0);
        assert!(tabs.active.is_none() && tabs.views.is_empty());
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn ancestor_is_collapsed_read_only_and_raw_changes_block_apply() {
        let dir = tempfile::tempdir().unwrap();
        let name = "ç ã é 🦀.tex";
        let path = dir.path().join(name);
        let work = "before\r\n<<<<<<< HEAD\r\nç ã é 🦀\r\n||||||| base\r\nancestor-only\r\n=======\r\nremote\r\n>>>>>>> other\r\n";
        std::fs::write(&path, work).unwrap();
        let mut doc = DiffDocument::conflict(name, "test".into(), work.as_bytes(), [None; 3]);
        doc.select_all(Resolution::KeepLocal);
        let mut tabs = Tabs::default();
        tabs.open(doc, Source::Session);
        let view = &mut tabs.views[0];
        view.disk = vec![DiskRevision::new(dir.path(), Some(work.as_bytes()))];
        let ctx = egui::Context::default();
        ctx.global_style_mut(|s| s.animation_time = 0.);
        let c = Config::default();
        let render = |view: &mut DiffView, click: Option<egui::Pos2>| {
            let mut events = vec![];
            if let Some(pos) = click {
                events.push(egui::Event::PointerMoved(pos));
                for pressed in [true, false] {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            let mut applied = false;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(800., 600.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    widgets::sync_style(ui.ctx(), &c);
                    applied |= matches!(view.show(ui, &c, None), Some(Action::Apply));
                },
            );
            out.textures_delta.clear();
            let labels = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_owned(), t.pos + vec2(4., 4.)))
                    }
                    _ => None,
                })
                .collect::<std::collections::HashMap<_, _>>();
            (labels, applied)
        };
        let (closed, _) = render(view, None);
        assert!(!closed.keys().any(|s| s.contains("ancestor-only")));
        render(view, Some(closed["Base (common ancestor)"]));
        let (open, _) = render(view, None);
        assert!(open.keys().any(|s| s.contains("ancestor-only")));
        assert_eq!(view.document.resolve().unwrap(), "before\r\nç ã é 🦀\r\n");
        let style = crate::ui::styles::active(&c);
        let apply = style.button_label("Apply & Mark Resolved");
        assert!(render(view, Some(open[&apply])).1);
        for changed in [
            work.replace("ancestor-only", "new"),
            work.replace("before", "outside"),
            work.replace("\r\n", "\n"),
        ] {
            view.stale = false;
            std::fs::write(&path, changed).unwrap();
            render(view, None);
            assert!(!view.stale);
            view.recheck();
            assert!(view.stale);
            let (labels, _) = render(view, None);
            assert!(
                labels.contains_key("File changed on disk ·")
                    && labels.contains_key(&style.button_label("Reload diff"))
            );
            assert!(!render(view, Some(labels[&apply])).1);
        }
    }
    #[test]
    fn wrapped_toolbar_and_custom_editor_fit_both_styles() {
        for style in &crate::ui::styles::names() {
            let style = style.as_str();
            let c = Config {
                ui_style: style.into(),
                ..Default::default()
            };
            let mut tabs = Tabs::default();
            let mut doc = DiffDocument::session(
                "sub/main.tex",
                String::new(),
                None,
                Some(b"a"),
                Some(b"b"),
                false,
            );
            doc.select_all(Resolution::Custom("ç ã é 🦀\n".repeat(40)));
            tabs.open(doc, Source::Session);
            let ctx = egui::Context::default();
            for width in [800., 380.] {
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 600.));
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| {
                        widgets::sync_style(ui.ctx(), &c);
                        assert!(tabs.views[0].show(ui, &c, None).is_none());
                        assert!(ui.min_rect().right() <= width + 1., "{:?}", ui.min_rect());
                    },
                )
                .textures_delta
                .clear();
            }
        }
    }
}

#[test]
fn truncated_image_keeps_binary_details() {
    let ctx = egui::Context::default();
    let preview = BinaryPreview::new(&ctx, "ç ã é 😀.PNG", b"\x89PNG\r\n\x1a\n");
    assert!(preview.texture.is_none());
    assert!(
        preview
            .details
            .starts_with("8 bytes · SHA-256 4c4b6a3be131")
    );
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(400, 200)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    assert_eq!(
        thumbnail("test.png", png.get_ref()).unwrap().size,
        [240, 120]
    );
}
