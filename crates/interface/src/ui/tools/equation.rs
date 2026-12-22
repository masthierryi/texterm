//! Builds a formula from structures, with a live preview.
use super::{Answer, Desk, Insertion, Panel, formula_button, paint_formula};
use crate::{
    i18n::tr,
    symbols::search,
    ui::{dialogs::*, widgets},
};

/// A hole to fill in; Tab goes to the next one.
const HOLE: char = '□';

/// What the button shows and what it inserts.
const STRUCTURES: &[&str] = &[
    r"\frac{□}{□}",
    r"\sqrt{□}",
    r"\sqrt[□]{□}",
    r"□^{□}",
    r"□_{□}",
    r"□_{□}^{□}",
    r"\sum_{□}^{□} □",
    r"\prod_{□}^{□} □",
    r"\int_{□}^{□} □ \, d□",
    r"\iint_{□} □",
    r"\oint_{□} □",
    r"\lim_{□ \to □} □",
    r"\frac{d □}{d □}",
    r"\frac{\partial □}{\partial □}",
    r"\binom{□}{□}",
    r"\left( □ \right)",
    r"\left[ □ \right]",
    r"\left\{ □ \right\}",
    r"\left| □ \right|",
    r"\left\lVert □ \right\rVert",
    r"\hat{□}",
    r"\bar{□}",
    r"\vec{□}",
    r"\dot{□}",
    r"\overline{□}",
    r"\underbrace{□}_{□}",
    r"\begin{pmatrix} □ & □ \\ □ & □ \end{pmatrix}",
    r"\begin{bmatrix} □ & □ \\ □ & □ \end{bmatrix}",
    r"\begin{cases} □ & □ \\ □ & □ \end{cases}",
    r"\mathbf{□}",
    r"\mathbb{□}",
    r"\mathcal{□}",
    r"\text{□}",
];

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Inline,
    Display,
    Numbered,
    Aligned,
}

pub struct Equation {
    latex: String,
    place: Place,
    label: String,
    query: String,
}

impl Equation {
    pub fn open(selection: &str) -> Self {
        let selection = selection.trim();
        let mut place = Place::Numbered;
        let mut latex = selection;
        for (open, close, kind) in [
            ("$$", "$$", Place::Display),
            ("$", "$", Place::Inline),
            ("\\[", "\\]", Place::Display),
            ("\\(", "\\)", Place::Inline),
            ("\\begin{equation}", "\\end{equation}", Place::Numbered),
            ("\\begin{align}", "\\end{align}", Place::Aligned),
        ] {
            let inner = selection
                .strip_prefix(open)
                .and_then(|s| s.strip_suffix(close));
            if let Some(inner) = inner {
                (latex, place) = (inner.trim(), kind);
                break;
            }
        }
        let mut label = String::new();
        let mut latex = latex.to_owned();
        if let Some(start) = latex.find("\\label{")
            && let Some(end) = latex[start..].find('}')
        {
            label = latex[start + 7..start + end].to_owned();
            latex.replace_range(start..start + end + 1, "");
        }
        Self {
            latex: latex.trim().to_owned(),
            place,
            label,
            query: String::new(),
        }
    }

    fn insertion(&self) -> Insertion {
        let latex = self.latex.trim();
        let label = match self.label.trim() {
            "" => String::new(),
            label => format!("\\label{{{label}}}"),
        };
        let text = match self.place {
            Place::Inline => format!("${latex}$"),
            Place::Display => format!("\\[\n{latex}\n\\]"),
            Place::Numbered => format!("\\begin{{equation}}{label}\n{latex}\n\\end{{equation}}"),
            Place::Aligned => format!("\\begin{{align}}{label}\n{latex}\n\\end{{align}}"),
        };
        let mut packages = Vec::new();
        let needs_ams = [
            "\\binom", "matrix}", "{cases}", "\\text{", "\\iint", "\\lVert",
        ];
        if self.place == Place::Aligned || needs_ams.iter().any(|n| latex.contains(n)) {
            packages.push("amsmath");
        }
        if latex.contains("\\mathbb") {
            packages.push("amssymb");
        }
        Insertion {
            text,
            packages,
            ..Default::default()
        }
    }
}

/// Puts `piece` over the selection. A selected text fills its first hole.
fn insert(text: &mut String, range: std::ops::Range<usize>, piece: &str) -> std::ops::Range<usize> {
    let chars: Vec<char> = text.chars().collect();
    let range = range.start.min(chars.len())..range.end.min(chars.len());
    let selected: String = chars[range.clone()].iter().collect();
    let piece = if selected.is_empty() || selected == HOLE.to_string() {
        piece.to_owned()
    } else {
        piece.replacen(HOLE, &selected, 1)
    };
    let before: String = chars[..range.start].iter().collect();
    let after: String = chars[range.end..].iter().collect();
    *text = format!("{before}{piece}{after}");
    next_hole(text, range.start).unwrap_or_else(|| {
        let end = range.start + piece.chars().count();
        end..end
    })
}

fn next_hole(text: &str, from: usize) -> Option<std::ops::Range<usize>> {
    let holes = || {
        text.chars()
            .enumerate()
            .filter(|(_, c)| *c == HOLE)
            .map(|(i, _)| i)
    };
    let hole = holes().find(|i| *i >= from).or_else(|| holes().next())?;
    Some(hole..hole + 1)
}

impl Panel for Equation {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        let config = desk.config.clone();
        let id = egui::Id::new("equation_text");
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        let end = self.latex.chars().count();
        let cursor = state.cursor.char_range().map_or(end..end, |range| {
            let [a, b] = [range.primary.index.0, range.secondary.index.0];
            a.min(b)..a.max(b)
        });
        let mut goal = None;
        if ctx.memory(|m| m.has_focus(id))
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            goal = next_hole(&self.latex, cursor.end);
        }
        let modal = modal_shell(ctx, &config, "equation", tr("Equation"), |ui| {
            let (area, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 110.), egui::Sense::hover());
            ui.painter()
                .rect_filled(area, 3., ui.visuals().extreme_bg_color);
            if self.latex.trim().is_empty() {
                let font = egui::TextStyle::Body.resolve(ui.style());
                let color = ui.visuals().weak_text_color();
                let hint = tr("Pick a structure or type LaTeX below");
                ui.painter().text(
                    area.center(),
                    egui::Align2::CENTER_CENTER,
                    hint,
                    font,
                    color,
                );
            } else {
                let latex = if self.place == Place::Aligned {
                    format!("\\begin{{aligned}}{}\\end{{aligned}}", self.latex)
                } else {
                    self.latex.clone()
                };
                let size = config.ui_font_size * 1.7;
                if !paint_formula(ui, desk.math, area.shrink(8.), &latex, size, true) {
                    let color = ui.visuals().warn_fg_color;
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let text = tr("The formula is not complete yet");
                    ui.painter().text(
                        area.center(),
                        egui::Align2::CENTER_CENTER,
                        text,
                        font,
                        color,
                    );
                }
            }
            ui.add(
                egui::TextEdit::multiline(&mut self.latex)
                    .id(id)
                    .code_editor()
                    .lock_focus(true)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            ui.weak(tr("Tab goes to the next □"));
            let side = config.ui_font_size * 2.9;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(2., 2.);
                for piece in STRUCTURES {
                    // Letter styles are told apart by a letter.
                    let is_style = piece.starts_with(r"\math") || piece.starts_with(r"\text");
                    let sample = if is_style { "A" } else { r"\square " };
                    let shown = piece.replace(HOLE, sample);
                    let button = formula_button(ui, desk.math, &shown, side).on_hover_text(*piece);
                    if button.clicked() {
                        goal = Some(insert(&mut self.latex, cursor.clone(), piece));
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(tr("Symbol"))
                        .desired_width(110.),
                );
                ui.spacing_mut().item_spacing.x = 2.;
                let side = config.ui_font_size * 2.2;
                let room = (ui.available_width() / (side + 2.)) as usize;
                for symbol in search(&self.query).into_iter().take(room) {
                    let shown = symbol.character.to_string();
                    let button = formula_button(ui, desk.math, &shown, side);
                    if button.on_hover_text(symbol.command).clicked() {
                        let piece = format!("{} ", symbol.command);
                        goal = Some(insert(&mut self.latex, cursor.clone(), &piece));
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (place, name) in [
                    (Place::Inline, "Inline"),
                    (Place::Display, "Display"),
                    (Place::Numbered, "Numbered"),
                    (Place::Aligned, "Aligned"),
                ] {
                    if widgets::choice_button(ui, &config, name, self.place == place).clicked() {
                        self.place = place;
                    }
                }
                if matches!(self.place, Place::Numbered | Place::Aligned) {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.label)
                            .hint_text("eq:…")
                            .desired_width(110.),
                    );
                }
            });
            Footer {
                primary: "Insert",
                cancel: &desk.strings.cancel,
                blocked: self.latex.trim().is_empty(),
                ..Default::default()
            }
            .modal_footer(ui, &config)
        });
        if let Some(range) = goal {
            use egui::text::{CCursor, CCursorRange};
            let range = CCursorRange::two(CCursor::new(range.start), CCursor::new(range.end));
            state.cursor.set_char_range(Some(range));
            state.store(ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
        }
        match modal.inner {
            Some(Choice::Primary) => Some(Answer::Insert(self.insertion())),
            Some(_) => Some(Answer::Close),
            None => modal.should_close().then_some(Answer::Close),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structures_fill_holes_and_wrap_the_selection() {
        let mut text = "ção".to_owned();
        let hole = insert(&mut text, 0..3, r"\frac{□}{□}");
        assert_eq!(text, r"\frac{ção}{□}");
        let hole = insert(&mut text, hole, r"\sqrt{□}");
        assert_eq!((text.as_str(), hole), (r"\frac{ção}{\sqrt{□}}", 17..18));
    }

    #[test]
    fn a_selected_equation_opens_and_returns_the_same() {
        let text = "\\begin{equation}\\label{eq:a}\nx = \\binom{n}{k}\n\\end{equation}";
        let equation = Equation::open(text);
        assert_eq!(
            (equation.latex.as_str(), equation.label.as_str()),
            ("x = \\binom{n}{k}", "eq:a")
        );
        let insertion = equation.insertion();
        assert_eq!(
            (insertion.text.as_str(), insertion.packages),
            (text, vec!["amsmath"])
        );
        assert_eq!(Equation::open("$x^2$").insertion().text, "$x^2$");
    }

    #[test]
    fn every_structure_can_be_drawn() {
        let mut math = crate::preview::math::MathCache::default();
        for piece in STRUCTURES {
            let shown = piece.replace(HOLE, r"\square ");
            assert!(
                math.get(&shown, true, 16., egui::Color32::WHITE, 1.)
                    .is_some(),
                "{piece}"
            );
        }
    }
}
