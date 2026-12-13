use crate::editor::buffer::{BufferKind, DocumentBuffer};
use regex::Regex;
use std::sync::LazyLock;
static MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\(begin|end)\{(equation|align|alignat|gather|multline|math|displaymath|flalign|eqnarray)(\*?)\}|\\[^\r\n]|%[^\r\n]*|\${1,2}").unwrap()
});
fn expression(body: &str, display: bool) -> Option<(String, bool)> {
    if body.is_empty() {
        return None;
    }
    let body = if body.contains(r"\\") || body.contains('&') {
        format!(r"\begin{{aligned}}{body}\end{{aligned}}")
    } else {
        body.into()
    };
    Some((body, display))
}
pub fn active(b: &DocumentBuffer, enabled: bool) -> Option<(String, bool)> {
    if !enabled || b.kind != BufferKind::Tex {
        return None;
    }
    let text = b.rope.to_string();
    let cursor = b.rope.char_to_byte(b.cursor);
    let mut current: Option<(usize, String, bool)> = None;
    for c in MARK.captures_iter(&text) {
        let m = c.get(0).unwrap();
        let token = m.as_str();
        if let Some((start, close, display)) = &current {
            if token == close {
                if *start <= cursor && cursor <= m.start() {
                    let body = text[*start..m.start()].trim();
                    return expression(body, *display);
                }
                current = None;
            }
            continue;
        }
        if m.start() >= cursor {
            break;
        }
        let close = match token {
            "$" | "$$" => token.to_owned(),
            r"\[" => r"\]".into(),
            r"\(" => r"\)".into(),
            _ if token.starts_with(r"\begin") => token.replacen("begin", "end", 1),
            _ => continue,
        };
        current = Some((
            m.end(),
            close,
            !matches!(token, "$" | r"\(" | r"\begin{math}"),
        ));
    }
    None
}
#[test]
fn preview_is_local() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Tex,
        "$x$ rest \\begin{align*}\na&=b\n\\end{align*}",
    );
    b.cursor = 2;
    assert!(active(&b, true).is_some());
    b.cursor = 5;
    assert!(active(&b, true).is_none());
    b.cursor = 26;
    assert!(active(&b, true).is_some());
    assert!(active(&b, false).is_none());
}

use super::parser::{InlineSpan, Kind, TabularRow, inline};
use crate::{i18n::Strings, theme::Palette};
use egui::{Color32 as C, FontId, Rect, RichText, Stroke, TextFormat, Ui, text::LayoutJob, vec2};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};
#[derive(Default)]
pub struct Preview {
    parser: super::parser::Parser,
    images: HashMap<PathBuf, egui::TextureHandle>,
    dimensions: Option<(f32, FontId, FontId, Option<PathBuf>, Option<PathBuf>)>,
    heights: HashMap<usize, (Arc<Kind>, f32)>,
}
pub struct Card {
    pub start: usize,
    pub end: usize,
    pub height: f32,
    kind: Arc<Kind>,
}
pub struct Style<'a> {
    pub palette: Palette,
    pub font: FontId,
    pub gui: FontId,
    pub strings: &'a Strings,
    pub root: Option<&'a Path>,
    pub parent: Option<PathBuf>,
}
fn append(job: &mut LayoutJob, spans: &[InlineSpan], fmt: &TextFormat, style: &Style) {
    let p = style.palette;
    for span in spans {
        let mut f = fmt.clone();
        match span {
            InlineSpan::Text(s) => job.append(s, 0., f),
            InlineSpan::Styled(cmd, body) => {
                match cmd.as_str() {
                    "textbf" => {
                        f.font_id.size *= 1.08;
                        f.color = p.fg;
                        f.extra_letter_spacing = 0.45;
                    }
                    "textit" | "emph" => f.italics = true,
                    "texttt" => {
                        f.font_id = style.font.clone();
                        f.background = p.surface;
                    }
                    "underline" => f.underline = Stroke::new(1., f.color),
                    _ => {
                        f.color = match cmd.strip_prefix("color:").unwrap_or("") {
                            "red" => p.error,
                            "blue" => p.command,
                            "green" => p.environment,
                            "orange" => p.warning,
                            "purple" => p.keyword,
                            "black" => C::BLACK,
                            "white" => C::WHITE,
                            _ => p.accent,
                        }
                    }
                }
                append(job, body, &f, style);
            }
            InlineSpan::Pill(s) => {
                f.background = p.selection;
                f.color = p.accent;
                job.append(&format!(" {s} "), 0., f);
            }
            InlineSpan::Math(s) => {
                f.color = p.math;
                f.font_id = style.font.clone();
                job.append(s, 0., f);
            }
            InlineSpan::Link(url, label) => {
                f.color = p.accent;
                f.underline = Stroke::new(1., p.accent);
                job.append(if label.is_empty() { url } else { label }, 0., f);
            }
        }
    }
}
fn code_job(code: &str, style: &Style) -> LayoutJob {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"//.*|#.*|%.*|--.*|"[^"]*"|'[^']*'|\b(?:if|else|for|while|in|let|var|fn|def|function|end|class|return|use|import|from|int|float|void|const|pub|struct|true|false|async|match|break|continue)\b"#).unwrap()
    });
    let p = style.palette;
    let mut job = LayoutJob::default();
    let mut prev = 0;
    let fmt = |color| TextFormat {
        font_id: style.font.clone(),
        color,
        ..Default::default()
    };
    for token in TOKEN.find_iter(code) {
        job.append(&code[prev..token.start()], 0., fmt(p.fg));
        let color = match token.as_str().as_bytes()[0] {
            b'"' | b'\'' => p.string,
            b'/' | b'#' | b'%' | b'-' => p.comment,
            _ => p.keyword,
        };
        job.append(token.as_str(), 0., fmt(color));
        prev = token.end();
    }
    job.append(&code[prev..], 0., fmt(p.fg));
    job
}
fn texture(
    ui: &Ui,
    cache: &mut HashMap<PathBuf, egui::TextureHandle>,
    style: &Style,
    file: &str,
) -> Option<egui::TextureHandle> {
    let relative = Path::new(file);
    if relative.is_absolute() || file.starts_with(['\\', '/']) || file.contains(':') {
        return None;
    }
    for base in [style.root, style.parent.as_deref()].into_iter().flatten() {
        for ext in ["", "png", "jpg", "jpeg"] {
            if !ext.is_empty() && relative.extension().is_some() {
                break;
            }
            let mut path = base.join(relative);
            if !ext.is_empty() {
                path.set_extension(ext);
            }
            if let Some(handle) = cache.get(&path) {
                return Some(handle.clone());
            }
            if let Ok(image) = image::open(&path) {
                let image = image.thumbnail(1200, 900).to_rgba8();
                let handle = ui.ctx().load_texture(
                    path.to_string_lossy(),
                    egui::ColorImage::from_rgba_unmultiplied(
                        [image.width() as usize, image.height() as usize],
                        image.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                );
                cache.insert(path, handle.clone());
                return Some(handle);
            }
        }
    }
    None
}
impl Preview {
    pub fn math(&mut self, b: &DocumentBuffer, enabled: bool) -> Option<(String, bool)> {
        if !enabled || b.kind != BufferKind::Tex {
            return None;
        }
        let line = b.line();
        let blocks = self.parser.parse(&b.rope);
        let index = blocks.partition_point(|block| block.end_line < line);
        if let Some(block) = blocks.get(index).filter(|block| block.start_line <= line) {
            match &*block.kind {
                Kind::ListingBlock { .. } | Kind::TikzPlaceholder { .. } => return None,
                Kind::DisplayMath { latex } => {
                    let start = b.rope.line_to_char(block.start_line);
                    let text = b.rope.slice(start..b.line_end(block.end_line)).to_string();
                    let source = text.trim_start();
                    let offset = text.len() - source.len();
                    let (open, close) = if source.starts_with(r"\begin{") {
                        (source.find('}')? + 1, source.rfind(r"\end{")?)
                    } else if source.starts_with("$$") {
                        (2, source.rfind("$$")?)
                    } else {
                        (2, source.rfind(r"\]")?)
                    };
                    let cursor = b.rope.char_to_byte(b.cursor) - b.rope.char_to_byte(start);
                    if (offset + open..=offset + close).contains(&cursor) {
                        return expression(latex, true);
                    }
                    return None;
                }
                _ => {}
            }
        }
        active(b, true)
    }

    pub fn render(
        &mut self,
        ui: &mut Ui,
        card: &Card,
        style: &Style,
        rect: Rect,
        measure: bool,
    ) -> f32 {
        let p = style.palette;
        let s = style.strings;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("preview", card.start, measure))
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        if measure {
            child.set_invisible();
        } else {
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
        }
        child.style_mut().interaction.selectable_labels = false;
        child.style_mut().override_font_id = Some(style.gui.clone());
        let kind = &*card.kind;
        let mut frame = egui::Frame::new().inner_margin(6);
        if matches!(
            kind,
            Kind::ListingBlock { .. }
                | Kind::TikzPlaceholder { .. }
                | Kind::CalloutBlock { .. }
                | Kind::TabularBlock { .. }
        ) {
            frame = frame
                .fill(p.surface)
                .stroke(Stroke::new(1., p.border))
                .corner_radius(5);
        }
        let job = |spans: &[InlineSpan], scale: f32, color: C| {
            let mut job = LayoutJob::default();
            let mut font = style.gui.clone();
            font.size = style.font.size * scale;
            append(
                &mut job,
                spans,
                &TextFormat {
                    font_id: font,
                    color,
                    ..Default::default()
                },
                style,
            );
            job
        };
        frame.show(&mut child, |ui| {
            ui.set_min_width(ui.available_width());
            match kind {
                Kind::TitleBlock {
                    title,
                    author,
                    date,
                } => {
                    ui.vertical_centered(|ui| {
                        for (field, size) in [(title, 1.85), (author, 1.2), (date, 0.95)] {
                            if let Some(value) = field {
                                ui.label(job(&inline(value), size, p.fg));
                            }
                        }
                    });
                }
                Kind::Section { level, title } => {
                    ui.label(job(&inline(title), 1.85 - *level as f32 * 0.16, p.accent));
                }
                Kind::TextParagraph { spans } => {
                    ui.label(job(spans, 1., p.fg));
                }
                Kind::ListBlock { ordered, items } => {
                    for (index, item) in items.iter().enumerate() {
                        ui.horizontal_top(|ui| {
                            ui.colored_label(
                                p.accent,
                                if *ordered {
                                    format!("{}.", index + 1)
                                } else {
                                    s.bullet.clone()
                                },
                            );
                            ui.label(job(item, 1., p.fg));
                        });
                    }
                }
                Kind::TikzPlaceholder { line_count } => {
                    ui.colored_label(
                        p.accent,
                        s.tikz_card.replace("{count}", &line_count.to_string()),
                    );
                }
                Kind::CalloutBlock { kind, title, body } => {
                    let label = match kind.trim_end_matches('*') {
                        "abstract" => &s.block_abstract,
                        "lemma" => &s.block_lemma,
                        "definition" => &s.block_definition,
                        "corollary" => &s.block_corollary,
                        "remark" => &s.block_remark,
                        "proof" => &s.block_proof,
                        _ => &s.block_theorem,
                    };
                    let title = title
                        .as_ref()
                        .map_or_else(|| label.clone(), |t| format!("{label} ({t})"));
                    ui.label(RichText::new(title).strong().color(p.accent));
                    ui.label(job(body, 1., p.fg));
                    let bounds = ui.min_rect().translate(vec2(-4., 0.));
                    ui.painter().line_segment(
                        [bounds.left_top(), bounds.left_bottom()],
                        Stroke::new(3., p.accent),
                    );
                }
                Kind::ListingBlock {
                    language,
                    caption,
                    code,
                } => {
                    if let Some(lang) = language {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(lang)
                                    .background_color(p.selection)
                                    .color(p.accent),
                            );
                        });
                    }
                    for (n, line) in code.lines().enumerate() {
                        ui.horizontal_top(|ui| {
                            ui.label(
                                RichText::new(format!("{:>3}", n + 1))
                                    .font(style.font.clone())
                                    .color(p.muted),
                            );
                            ui.label(code_job(line, style));
                        });
                    }
                    if let Some(label) = caption {
                        ui.vertical_centered(|ui| {
                            ui.label(job(&inline(label), 0.95, p.fg));
                        });
                    }
                }
                Kind::TabularBlock { alignments, rows } => {
                    let columns = rows
                        .iter()
                        .map(|row| match row {
                            TabularRow::Cells(c) => c.len(),
                            _ => 0,
                        })
                        .max()
                        .unwrap_or(1)
                        .clamp(1, 64);
                    for row in rows {
                        match row {
                            TabularRow::Rule(rule) => {
                                let (r, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 3.),
                                    egui::Sense::hover(),
                                );
                                ui.painter().line_segment(
                                    [r.left_center(), r.right_center()],
                                    Stroke::new(
                                        if matches!(rule.as_str(), r"\toprule" | r"\bottomrule") {
                                            1.8
                                        } else {
                                            0.8
                                        },
                                        p.muted,
                                    ),
                                );
                            }
                            TabularRow::Cells(cells) => {
                                for chunk in cells.chunks(columns) {
                                    ui.columns(columns, |cols| {
                                        for (i, cell) in chunk.iter().enumerate() {
                                            let align = match alignments.get(i) {
                                                Some('c') => egui::Align::Center,
                                                Some('r') => egui::Align::Max,
                                                _ => egui::Align::Min,
                                            };
                                            cols[i].with_layout(
                                                egui::Layout::top_down(align),
                                                |ui| {
                                                    ui.label(job(cell, 1., p.fg));
                                                },
                                            );
                                        }
                                    });
                                }
                            }
                        }
                    }
                }
                Kind::FigureBlock {
                    images: items,
                    caption,
                } => {
                    for (r, row) in items.chunks(3).enumerate() {
                        ui.columns(row.len(), |cols| {
                            for (i, item) in row.iter().enumerate() {
                                cols[i].vertical_centered(|ui| {
                                    if let Some(handle) =
                                        texture(ui, &mut self.images, style, &item.path)
                                    {
                                        let size = handle.size_vec2();
                                        let scale = (ui.available_width().max(1.) / size.x)
                                            .min(220. / size.y);
                                        ui.image((handle.id(), size * scale));
                                    } else {
                                        ui.weak(s.missing_picture.replace("{path}", &item.path));
                                    }
                                    if item.sub {
                                        let label = format!(
                                            "({}) {}",
                                            (b'a' + ((3 * r + i) % 26) as u8) as char,
                                            item.caption.as_deref().unwrap_or("")
                                        );
                                        ui.label(job(&inline(&label), 0.93, p.fg));
                                    }
                                });
                            }
                        });
                    }
                    if let Some(label) = caption {
                        ui.vertical_centered(|ui| {
                            ui.label(job(&inline(label), 1., p.fg));
                        });
                    }
                }
                Kind::DisplayMath { .. } => {}
            }
        });
        child.min_rect().height() + 5.
    }
    pub fn cards(
        &mut self,
        b: &DocumentBuffer,
        view: &crate::editor::folding::Projection,
        style: &Style,
        width: f32,
    ) -> Vec<Card> {
        if b.kind != BufferKind::Tex {
            return vec![];
        }
        let dimensions = (
            width,
            style.font.clone(),
            style.gui.clone(),
            style.parent.clone(),
            style.root.map(Path::to_path_buf),
        );
        if self.dimensions.as_ref() != Some(&dimensions) {
            self.dimensions = Some(dimensions);
            self.heights.clear();
        }
        let mut cards = vec![];
        let selection = b.selected();
        let first = b.rope.char_to_line(selection.start);
        let last = b.rope.char_to_line(selection.end);
        for block in self.parser.parse(&b.rope) {
            let start = block.start_line;
            let end = block.end_line;
            if start <= last && end >= first
                || b.collapsed.range(start..=end).next().is_some()
                || view.hidden(b.rope.line_to_char(start))
                || view.hidden(b.line_end(end))
            {
                continue;
            }
            if matches!(&*block.kind, Kind::DisplayMath { .. }) {
                continue;
            }
            cards.push(Card {
                start,
                end,
                height: 0.,
                kind: block.kind.clone(),
            });
        }
        self.heights
            .retain(|_, (kind, _)| Arc::strong_count(kind) > 1);
        cards
    }
    pub fn measure_card(&mut self, ui: &mut Ui, card: &mut Card, style: &Style, width: f32) {
        let key = Arc::as_ptr(&card.kind) as usize;
        card.height = if let Some((_, height)) = self.heights.get(&key) {
            *height
        } else {
            let height = self
                .render(
                    ui,
                    card,
                    style,
                    Rect::from_min_size(ui.cursor().min, vec2(width, 10000.)),
                    true,
                )
                .max(style.font.size + 4.);
            self.heights.insert(key, (card.kind.clone(), height));
            height
        };
    }
}

#[test]
fn display_preview_requires_cursor_between_delimiters() {
    let mut preview = Preview::default();
    for (open, close) in [
        ("$$", "$$"),
        (r"\[", r"\]"),
        (r"\begin{equation*}", r"\end{equation*}"),
        (r"\begin{multline}", r"\end{multline}"),
    ] {
        let mut b = DocumentBuffer::new(
            None,
            BufferKind::Tex,
            &format!("{open}\nx+y\n{close}\nnext"),
        );
        assert!(preview.math(&b, true).is_none());
        b.move_to(open.len() + 2, false);
        assert_eq!(preview.math(&b, true), Some(("x+y".into(), true)));
        assert!(preview.math(&b, false).is_none());
        b.move_to(b.len(), false);
        assert!(preview.math(&b, true).is_none());
    }
}
