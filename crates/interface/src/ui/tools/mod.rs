//! The windows of the Insert menu. Each one is a file here that implements
//! `Panel` and a line in `open`.
mod equation;
mod grid;
mod references;
mod symbols;
mod table;
mod templates;

use crate::{
    bibtex::Entry, config::Config, editor::keymap::Tool, i18n::Strings, preview::math::MathCache,
};
pub use templates::Template;

/// LaTeX to put at the cursor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Insertion {
    pub text: String,
    /// Characters from the start of `text` where the cursor should stop.
    pub cursor: Option<usize>,
    /// Added to the preamble when missing.
    pub packages: Vec<&'static str>,
    /// Wrapped in `$` outside of math.
    pub is_math: bool,
}

pub enum Answer {
    Close,
    Insert(Insertion),
    /// Inserts and leaves the window open.
    InsertAnother(Insertion),
    /// Saves the reference in the project and cites it.
    Cite(Entry),
    Create(Template),
}

/// What a window may read while it draws.
pub struct Desk<'a> {
    pub config: &'a mut Config,
    pub strings: &'a Strings,
    pub math: &'a mut MathCache,
    /// References of the project's `.bib` files.
    pub references: &'a [Entry],
}

pub trait Panel {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer>;
}

/// `selection` is the selected text, which the table and equation editors open.
pub fn open(tool: Tool, selection: &str) -> Box<dyn Panel> {
    match tool {
        Tool::Symbols => Box::new(symbols::Symbols::default()),
        Tool::Equation => Box::new(equation::Equation::open(selection)),
        Tool::Table => Box::new(table::Table::open(selection)),
        Tool::References => Box::new(references::References::default()),
        Tool::Templates => Box::new(templates::Templates::default()),
    }
}

/// A button that says what it does: an icon where the style draws icons, and
/// its name in the terminal style.
fn tool_button(
    ui: &mut egui::Ui,
    config: &Config,
    icon: &str,
    name: &str,
    tip: &str,
    is_on: bool,
) -> egui::Response {
    use crate::ui::{shell, styles, widgets};
    let tip = crate::i18n::tr(tip);
    if styles::active(config).has_shell() {
        shell::icon_button(ui, config, icon, tip, is_on)
    } else {
        widgets::choice_button(ui, config, name, is_on).on_hover_text(tip)
    }
}

/// Draws a formula in the middle of `area`, smaller when it does not fit.
/// Returns false when the formula is not valid.
pub fn paint_formula(
    ui: &egui::Ui,
    math: &mut MathCache,
    area: egui::Rect,
    latex: &str,
    size: f32,
    display: bool,
) -> bool {
    let color = ui.visuals().text_color();
    let ppp = ui.ctx().pixels_per_point();
    let Some(mut formula) = math.get(latex, display, size, color, ppp) else {
        return false;
    };
    let scale = (area.size() / formula.size).min_elem();
    if scale < 1.
        && let Some(smaller) = math.get(latex, display, (size * scale).max(4.), color, ppp)
    {
        formula = smaller;
    }
    let origin = area.center() - formula.size * 0.5;
    for shape in &formula.shapes {
        let mut shape = shape.clone();
        shape.translate(origin.to_vec2());
        ui.painter().with_clip_rect(area.expand(2.)).add(shape);
    }
    true
}

/// A square button with a formula, for symbols and structures.
fn formula_button(
    ui: &mut egui::Ui,
    math: &mut MathCache,
    latex: &str,
    side: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
    let visuals = ui.style().interact(&response);
    ui.painter().rect(
        rect.shrink(1.),
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    if !paint_formula(ui, math, rect.shrink(side * 0.14), latex, side * 0.42, true) {
        let font = egui::FontId::proportional(side * 0.4);
        let color = ui.visuals().text_color();
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            latex,
            font,
            color,
        );
    }
    response
}
