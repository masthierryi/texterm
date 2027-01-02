//! The windows of the Insert menu.
//!
//! The idea: each one is a file that implements `Panel` and a line in `open`. The window
//! does not know the document: it receives what it may read in `Desk` and gives back an
//! `Answer`, and the program is who inserts. In: `Desk`. Out: `Answer`.
mod equation;
mod grid;
pub mod helper;
mod references;
pub mod reopen;
mod symbols;
mod table;
mod table_code;
pub mod templates;

use crate::{
    bibtex::Entry, config::Config, editor::keymap::Tool, format::Format, i18n::Strings,
    preview::math::MathCache,
};

/// The code to put at the cursor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Insertion {
    pub text: String,
    /// How many characters from the beginning of `text` to where the cursor should stop.
    pub cursor: Option<usize>,
    /// Added to the preamble when it is missing. The writing helper only tells them.
    pub packages: Vec<&'static str>,
    /// Typst packages to import once in the document.
    pub imports: Vec<&'static str>,
    /// It goes between `$` outside mathematics.
    pub is_math: bool,
    /// Optional template using the snippet engine's field syntax.
    pub template: Option<String>,
    /// The format of the writing helper, which may differ from the open file. The other
    /// tools leave it empty.
    pub format: Option<Format>,
    /// Markdown renderer required by this example, if any.
    pub renderer: &'static str,
}

impl Insertion {
    /// What the writing helper places above its code when it is copied or inserted.
    pub fn dependency_notes(&self) -> String {
        let mut notes = String::new();
        match self.format {
            None => {}
            Some(Format::Latex | Format::Plain) => {
                for package in &self.packages {
                    notes += &format!("% \\usepackage{{{package}}} % add this to the preamble\n");
                }
            }
            Some(Format::Typst) => {
                for package in &self.imports {
                    notes +=
                        &format!("// #import \"{package}\" // add this to the document preamble\n");
                }
            }
            Some(Format::Markdown) => match self.renderer {
                "math" => notes += "<!-- Requires Markdown math support. -->\n",
                "pandoc" => notes += "<!-- Requires Pandoc Markdown extensions. -->\n",
                _ => {}
            },
        }
        notes
    }
}

pub enum Answer {
    Close,
    Insert(Insertion),
    /// Inserts and leaves the window open.
    InsertAnother(Insertion),
    /// Writes the reference in the project and cites it.
    Cite(Entry),
    /// The `.bib` files changed: reads them again and leaves the window open.
    Reread,
    /// Says what went wrong and leaves the window open.
    Failed(String),
}

/// What a window may read while it is drawn.
pub struct Desk<'a> {
    pub config: &'a mut Config,
    pub strings: &'a Strings,
    pub math: &'a mut MathCache,
    /// The references of the `.bib` files of the project.
    pub references: &'a [Entry],
    /// The folder of the project, when one is open.
    pub root: Option<&'a std::path::Path>,
}

pub trait Panel {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer>;
}

/// `selection` is the selected text, which the table and formula windows open.
pub fn open(tool: Tool, selection: &str, format: Format) -> Box<dyn Panel> {
    match tool {
        Tool::Symbols => Box::new(symbols::Symbols::new(format)),
        Tool::Equation => Box::new(equation::Equation::open(selection, format)),
        Tool::Table => Box::new(table::Table::open(selection, format)),
        Tool::References => Box::new(references::References::default()),
    }
}

/// Everything these windows write in Typst, read by Typst itself.
#[test]
#[ignore = "Requires Typst"]
fn typst_reads_what_the_windows_write() {
    let mut text = String::from("#set page(height: auto)\n");
    for symbol in crate::symbols::SYMBOLS.iter() {
        let code = symbols::insertion(symbol, Format::Typst).text;
        text += &format!(
            "{code} ${code} x$ ${}$\n",
            crate::typst_math::from_latex(symbol.command)
        );
    }
    for piece in equation::STRUCTURES {
        let latex = piece.replace('□', "x");
        let equation = equation::Equation::open(&latex, Format::Typst);
        text += &format!("\n{}\n", equation.insertion().text);
    }
    for code in table::Table::samples() {
        text += &format!("\n{code}\n");
    }
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.typ");
    std::fs::write(&main, &text).unwrap();
    let mut typst = std::process::Command::new("typst");
    let done = typst.arg("compile").arg(&main).output().unwrap();
    let errors = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success() && errors.is_empty(), "{errors}");
    if let Some(keep) = std::env::var_os("TEXTERM_KEEP") {
        let pdf = main.with_extension("pdf");
        std::fs::copy(pdf, std::path::Path::new(&keep).join("windows.pdf")).unwrap();
    }
}

/// What the terminal writes in the place of an icon.
fn sign(icon: &str) -> &'static str {
    match icon {
        "undo" => "<-",
        "redo" => "->",
        "align_left" => "|--",
        "align_center" => "-|-",
        "align_right" => "--|",
        "merge" => ">-<",
        "split" => "<|>",
        "add_row" | "delete_row" => "==",
        "add_column" | "delete_column" => "||",
        "palette" => "##",
        "more" => "...",
        _ => "",
    }
}

/// `== + Row` in the terminal, and only the name in the other styles.
fn signed(config: &Config, sign: &str, name: &str) -> String {
    let name = crate::i18n::tr(name);
    if sign.is_empty() || !crate::ui::styles::active(config).is_terminal() {
        return name.into();
    }
    format!("{sign} {name}")
}

/// A button that says what it does: an icon where the style draws icons, and a sign with
/// the name in the terminal style.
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
    if !styles::active(config).is_terminal() {
        shell::icon_button(ui, config, icon, tip, is_on)
    } else {
        let label = signed(config, sign(icon), name);
        widgets::choice_button(ui, config, &label, is_on).on_hover_text(tip)
    }
}

/// Draws a formula in the middle of `area`, smaller when it does not fit. False when the
/// formula is not valid.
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

/// The formula in the largest size that fits, or `hint` when there is none yet.
fn formula_area(ui: &mut egui::Ui, desk: &mut Desk<'_>, latex: &str, hint: &str) {
    let screen = ui.ctx().content_rect().height();
    let size = egui::vec2(ui.available_width(), (screen * 0.26).clamp(110., 220.));
    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter()
        .rect_filled(area, 4., ui.visuals().extreme_bg_color);
    let is_empty = latex.trim().is_empty();
    let size = desk.config.ui_font_size * 2.6;
    if !is_empty && paint_formula(ui, desk.math, area.shrink(10.), latex, size, true) {
        return;
    }
    let (text, color) = if is_empty {
        (hint, ui.visuals().weak_text_color())
    } else {
        let text = crate::i18n::tr("Incomplete formula");
        (text, ui.visuals().warn_fg_color)
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let middle = egui::Align2::CENTER_CENTER;
    ui.painter().text(area.center(), middle, text, font, color);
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
