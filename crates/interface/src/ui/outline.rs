//! The outline of the document: its titles, across all the files it is made of.
//!
//! The idea: a flat list, indented by depth, where the section of the cursor is lit and
//! kept in sight. A click goes there. In: the headings that `survey` found and where the
//! cursor is. Out: the chosen one.
use super::{shell, styles, widgets};
use crate::{config::Config, i18n::tr, survey::Heading, theme};
use egui::{Sense, Ui, pos2, vec2};
use std::path::Path;

pub enum Pick {
    Go(usize),
    Close,
}

/// The last title of the file that starts at or before `line`.
fn current(outline: &[Heading], here: Option<&Path>, line: usize) -> Option<usize> {
    let is_before =
        |heading: &Heading| Some(heading.path.as_path()) == here && heading.line <= line;
    outline.iter().rposition(is_before)
}

pub fn panel(
    ui: &mut Ui,
    c: &Config,
    outline: &[Heading],
    here: Option<&Path>,
    line: usize,
) -> Option<Pick> {
    let p = theme::palette(c);
    let style = styles::active(c);
    let mut pick = None;
    let mut close = |ui: &mut Ui| {
        if shell::head_button(ui, c, "close", "Close", false).clicked() {
            pick = Some(Pick::Close);
        }
    };
    if !style.is_terminal() {
        shell::pane_title(ui, c, tr("Outline"), close);
    } else {
        ui.horizontal(|ui| {
            widgets::word(ui, c, tr("outline"), p.accent);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close(ui)
            });
        });
    }
    if outline.is_empty() {
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(12.);
            ui.weak(tr("The titles of the document are listed here."));
        });
        return pick;
    }
    let top = outline
        .iter()
        .map(|heading| heading.depth)
        .min()
        .unwrap_or(0);
    let now = current(outline, here, line);
    let seen = ui.id().with("seen");
    let is_new = ui.data(|d| d.get_temp::<Option<usize>>(seen)) != Some(now);
    ui.data_mut(|d| d.insert_temp(seen, now));
    let height = widgets::row_height(ui);
    ui.spacing_mut().item_spacing.y = 0.;
    let scroll = egui::ScrollArea::vertical().auto_shrink(false);
    scroll.show(ui, |ui| {
        for (index, heading) in outline.iter().enumerate() {
            let size = vec2(ui.available_width(), height);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let is_on = now == Some(index);
            if is_on && is_new {
                ui.scroll_to_rect(rect, None);
            }
            if !ui.is_rect_visible(rect) {
                continue;
            }
            style.paint_tree_row(ui.painter(), rect, p, 0, None, is_on || response.hovered());
            let depth = heading.depth - top;
            let left = rect.left() + 14. + depth as f32 * 13.;
            let color = if is_on || depth == 0 { p.fg } else { p.soft };
            let kind = if depth == 0 {
                egui::TextStyle::Button
            } else {
                egui::TextStyle::Body
            };
            let font = kind.resolve(ui.style());
            let mut job =
                egui::text::LayoutJob::simple_singleline(heading.title.clone(), font, color);
            let room = (rect.right() - left - 8.).max(0.);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            let text = ui.painter().layout_job(job);
            let at = pos2(left, rect.center().y - text.size().y / 2.);
            ui.painter().galley(at, text, color);
            response.widget_info(|| {
                let kind = egui::WidgetType::Button;
                egui::WidgetInfo::selected(kind, true, is_on, &heading.title)
            });
            let file = heading.path.file_name().unwrap_or_default();
            let tip = format!("{}:{}", file.to_string_lossy(), heading.line + 1);
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.on_hover_text(tip).clicked() {
                pick = Some(Pick::Go(index));
            }
        }
    });
    pick
}

#[test]
fn the_section_of_the_cursor_is_the_last_one_before_it() {
    let heading = |path: &str, line| Heading {
        path: path.into(),
        line,
        depth: 1,
        title: "ação".into(),
    };
    let outline = [
        heading("a", 2),
        heading("b", 0),
        heading("b", 9),
        heading("a", 7),
    ];
    let at = |path: &str, line| current(&outline, Some(Path::new(path)), line);
    assert_eq!(at("a", 1), None);
    assert_eq!((at("a", 6), at("a", 7)), (Some(0), Some(3)));
    assert_eq!((at("b", 8), at("c", 8)), (Some(1), None));
}
