//! The status line: what the program is doing and what is left to do.
//!
//! The idea: during a compilation, its steps appear with the time of each; outside it,
//! the line says the recipe and the result of the last one. Each item is also a button
//! for what it says. In: the progress. Out: the chosen action.
use crate::i18n::tr;
use crate::{
    config::Config,
    editor::keymap::Action::{self, *},
    format::Format,
    i18n::Strings,
    keybinds::Bindings,
};
use egui::Ui;
#[derive(Default)]
pub struct Steps {
    pub ran: Vec<String>,
    pub skipped: Vec<String>,
}
impl Steps {
    pub fn summary(&self, seconds: f64) -> String {
        let list = |items: &[String]| {
            if items.is_empty() {
                "-".to_owned()
            } else {
                items.join(", ").replace(['\r', '\n'], " ")
            }
        };
        crate::i18n::tr_message(&format!(
            "Summary: {seconds:.1} s | ran: {} | skipped: {}",
            list(&self.ran),
            list(&self.skipped)
        ))
    }
    pub fn finished(&self, seconds: f64, ok: bool) -> String {
        let n = self.ran.len();
        let k = self.skipped.len();
        if !ok {
            format!("✗ {} · {seconds:.1} s", tr("err"))
        } else if k == 0 {
            format!("✓ {seconds:.1} s")
        } else {
            format!("✓ {n}/{} ({k} {}) · {seconds:.1} s", n + k, tr("skip"))
        }
    }
}
/// How many people are in the session and how many messages wait. `true` when clicked,
/// which opens the conversation.
pub fn collaborators(ui: &mut Ui, count: Option<usize>, waiting: usize, c: &Config) -> bool {
    let Some(count) = count else {
        return false;
    };
    let p = crate::theme::palette(c);
    let full = tr("{} online").replace("{}", &count.to_string());
    let mut text = if ui.available_width() < 24. * c.ui_font_size {
        format!("{count} @")
    } else {
        full.clone()
    };
    if waiting > 0 {
        text += &format!(" · {waiting}");
    }
    let color = if waiting > 0 { p.warning } else { p.accent };
    let text = egui::RichText::new(text).color(color);
    let text = if waiting > 0 { text.strong() } else { text };
    let label = egui::Label::new(text).truncate().selectable(false);
    ui.add(label.sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{full} · {}", tr("Session chat")))
        .clicked()
}

#[test]
fn collaborators_fit_both_styles_at_800() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let ctx = egui::Context::default();
        let config = Config {
            ui_style: style.into(),
            ..Default::default()
        };
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800., 600.),
                )),
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x =
                        crate::ui::styles::active(&config).status_gap();
                    ui.add_space(684.);
                    let position = ui.label("12:4").rect;
                    let before = ui.cursor().left();
                    collaborators(ui, None, 0, &config);
                    assert_eq!(before, ui.cursor().left());
                    collaborators(ui, Some(64), 3, &config);
                    assert!(before >= position.right() && ui.min_rect().right() <= 800.);
                });
            },
        );
        out.textures_delta.clear();
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("64")))
        );
    }
}

pub fn build_label(ui: &mut Ui, status: &str) {
    let Some((mark, label)) = status
        .split_once(' ')
        .filter(|(m, _)| matches!(*m, "✓" | "●" | "✗" | "■"))
    else {
        ui.add(egui::Label::new(status).truncate());
        return;
    };
    let (r, _) = ui.allocate_exact_size(egui::vec2(11., 11.), egui::Sense::hover());
    let p = ui.painter();
    let ink = ui.visuals().text_color();
    let stroke = egui::Stroke::new(1.6, ink);
    let r = r.shrink(1.);
    match mark {
        "✓" => {
            p.line_segment([r.left_center(), r.center_bottom()], stroke);
            p.line_segment([r.center_bottom(), r.right_top()], stroke);
        }
        "✗" => {
            p.line_segment([r.left_top(), r.right_bottom()], stroke);
            p.line_segment([r.left_bottom(), r.right_top()], stroke);
        }
        "■" => {
            p.rect_filled(r, 0., ink);
        }
        _ => {
            p.circle_filled(r.center(), 4., ink);
        }
    }
    ui.add_space(6.);
    ui.add(egui::Label::new(label).truncate());
}
#[test]
fn compact_build_report() {
    let mut steps = Steps::default();
    assert_eq!(steps.finished(2.4, true), "✓ 2.4 s");
    assert_eq!(steps.finished(1.8, false), "✗ err · 1.8 s");
    steps.ran = vec!["tex".into(), "tex".into()];
    steps.skipped.push("biber (unchanged inputs)".into());
    assert_eq!(steps.finished(2.4, true), "✓ 2/3 (1 skip) · 2.4 s");
    assert_eq!(
        steps.summary(2.4),
        "Summary: 2.4 s | ran: tex, tex | skipped: biber (unchanged inputs)"
    );
}
/// How to compile, chosen beside the button.
pub enum Way {
    Recipe(String),
    /// What writes the PDF for Pandoc.
    Engine(String),
    MarkdownStyle(String),
}
/// What the compile button is going to use.
pub fn way_label(c: &Config, format: Format) -> String {
    match format {
        Format::Typst => "Typst".into(),
        Format::Markdown if c.markdown_engine == "auto" => "Pandoc".into(),
        Format::Markdown => format!("Pandoc · {}", c.markdown_engine),
        _ => c.recipe_label().into(),
    }
}
pub const MARKDOWN_STYLES: [(&str, &str); 3] = [
    ("github", "GitHub"),
    ("academic", "Academic"),
    ("plain", "Pandoc default"),
];

/// The engines and the styles of Markdown.
fn markdown_rows(ui: &mut Ui, c: &Config) -> Option<Way> {
    use crate::compiler::runner::markup;
    let mut way = None;
    // Looking for programs reads many folders: once for each opening.
    let id = egui::Id::new("markdown_engines");
    let frame = ui.ctx().cumulative_frame_nr();
    let known = ui.data(|d| d.get_temp::<(u64, Vec<&'static str>)>(id));
    let found = match known.filter(|(last, _)| frame <= last + 1) {
        Some((_, found)) => found,
        None => {
            let mut c = c.clone();
            let has = |engine: &&str| {
                c.markdown_engine = (*engine).into();
                markup::pdf_engine(&c).is_some()
            };
            markup::ENGINES.into_iter().filter(has).collect()
        }
    };
    ui.data_mut(|d| d.insert_temp(id, (frame, found.clone())));
    ui.weak(tr("PDF engine"));
    for engine in ["auto"].into_iter().chain(markup::ENGINES) {
        let is_here = if engine == "auto" {
            !found.is_empty()
        } else {
            found.contains(&engine)
        };
        let name = if engine == "auto" {
            "Automatic"
        } else {
            engine
        };
        let is_current = c.markdown_engine == engine;
        let row = ui
            .add_enabled_ui(is_here, |ui| {
                super::widgets::option_row(ui, name, is_current, None, None)
            })
            .inner
            .on_disabled_hover_text(tr("Not found on this computer"));
        if row.clicked() {
            way = Some(Way::Engine(engine.into()));
        }
    }
    super::widgets::divider(ui);
    ui.weak(tr("PDF appearance"));
    for (style, name) in MARKDOWN_STYLES {
        let is_current = c.markdown_style == style;
        if super::widgets::option_row(ui, name, is_current, None, None).clicked() {
            way = Some(Way::MarkdownStyle(style.into()));
        }
    }
    if way.is_some() {
        ui.close();
    }
    way
}

/// The recipes, and compiling on save. Also gives back whether it is open.
pub fn recipe_menu(
    button: &egui::Response,
    s: &Strings,
    c: &Config,
    is_upwards: bool,
    format: Format,
) -> (Option<Action>, Option<Way>, bool) {
    let (mut chosen, mut recipe) = (None, None);
    let screen = button.ctx.content_rect();
    let room = if is_upwards {
        button.rect.top() - screen.top() - 28.
    } else {
        screen.bottom() - button.rect.bottom() - 28.
    };
    let align = if is_upwards {
        [egui::RectAlign::TOP_END, egui::RectAlign::TOP_START]
    } else {
        [egui::RectAlign::BOTTOM_END, egui::RectAlign::BOTTOM_START]
    };
    let is_open = super::widgets::dropdown(button)
        .align(align[0])
        .align_alternatives(&align[1..])
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let names = c.recipes.iter().map(|r| r.name.as_str());
            let labels = names.chain([s.compile_on_save.as_str()]);
            let width = super::widgets::rows_width(ui, labels) + 12.;
            ui.set_width(width.min(screen.width() - 32.));
            ui.set_max_height(room.max(32.));
            egui::ScrollArea::vertical()
                .max_height(room.max(32.))
                .min_scrolled_height(32.)
                .show(ui, |ui| {
                    let mut armed = c.auto_compile_on_save;
                    super::widgets::auto_compile(ui, s, &mut armed, c.auto_save);
                    if armed != c.auto_compile_on_save {
                        chosen = Some(CompileOnSave);
                    }
                    super::widgets::divider(ui);
                    match format {
                        Format::Latex => {}
                        Format::Markdown => {
                            recipe = markdown_rows(ui, c);
                            return;
                        }
                        _ => {
                            // Outside the justified layout of the menu, which spreads the
                            // words.
                            ui.vertical(|ui| {
                                ui.weak(tr("Typst requires no recipe; `typst compile` performs the complete build."))
                            });
                            return;
                        }
                    }
                    let is_auto = c.active_recipe == crate::recipes::AUTO_RECIPE;
                    let automatic = super::widgets::option_row(
                        ui,
                        "Automatic",
                        is_auto,
                        None,
                        None,
                    )
                    .on_hover_text(crate::i18n::tr(
                        "Reads the document to choose the engine and the bibliography program.",
                    ));
                    if automatic.clicked() {
                        recipe = Some(Way::Recipe(crate::recipes::AUTO_RECIPE.into()));
                        ui.close();
                    }
                    let current = c.recipe_label();
                    for entry in &c.recipes {
                        let is_current = !is_auto && entry.name == current;
                        let row =
                            super::widgets::option_row(ui, &entry.name, is_current, None, None);
                        if row.clicked() {
                            recipe = Some(Way::Recipe(entry.name.clone()));
                            ui.close();
                        }
                    }
                });
        })
        .is_some();
    (chosen, recipe, is_open)
}

/// How many of these widths, from the most to the least important, fit side by side.
pub fn fitting(room: f32, widths: &[f32]) -> usize {
    let ends = widths.iter().scan(0., |end, width| {
        *end += width;
        Some(*end)
    });
    ends.take_while(|end| *end <= room).count()
}

#[test]
fn the_least_important_leaves_first() {
    let widths = [30., 20., 0., 50.];
    for (room, kept) in [(100., 4), (99., 3), (50., 3), (49., 1), (29., 0)] {
        assert_eq!(fitting(room, &widths), kept, "{room}");
    }
}

/// A button of the terminal: a symbol of the keyboard, with its name for who points at it
/// and for a screen reader.
pub fn symbol(
    ui: &mut Ui,
    c: &Config,
    symbol: &str,
    name: &str,
    color: egui::Color32,
) -> egui::Response {
    let button = super::widgets::word(ui, c, symbol, color);
    let is_enabled = ui.is_enabled();
    button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, is_enabled, name));
    button
}

/// What the terminal offers for a document, in symbols: `[p] >> |> ^`, for the PDF, the
/// draft, compiling and the recipes, or `<*>` in Fast Mode. Laid out from right to left.
/// `has_draft` and `has_pdf` say whether these two still fit.
pub fn actions(
    ui: &mut Ui,
    s: &Strings,
    c: &Config,
    keys: &Bindings,
    running: bool,
    format: Format,
    [has_draft, has_pdf]: [bool; 2],
) -> (Option<Action>, Option<Way>, bool) {
    let p = crate::theme::palette(c);
    let tip = |action: Action, label: &str| {
        let chords = keys.active_chord(action, c.inline_preview);
        let shortcut = chords
            .split('|')
            .map(str::trim)
            .find(|part| part.starts_with('F') && part[1..].parse::<u8>().is_ok())
            .unwrap_or(&chords);
        if shortcut.is_empty() {
            label.to_owned()
        } else {
            s.action_tip
                .replace("{action}", label)
                .replace("{shortcut}", shortcut)
        }
    };
    if c.inline_preview && !running {
        let color = if c.fast_render_enabled {
            p.accent
        } else {
            p.muted
        };
        let render = symbol(ui, c, "<*>", &s.toggle_render, color)
            .on_hover_text(tip(ToggleRender, &s.toggle_render));
        return (render.clicked().then_some(ToggleRender), None, false);
    }
    let arrow = symbol(ui, c, "^", &s.run_recipe, p.muted).on_hover_text(&s.run_recipe);
    let (mut chosen, recipe, is_open) = recipe_menu(&arrow, s, c, true, format);
    // Both have two letters, so nothing moves when a build starts.
    let (mark, name) = if running {
        ("[]", tr("Stop"))
    } else {
        ("|>", Compile.label(s))
    };
    let help = if running {
        tr("Stop").to_owned()
    } else {
        let automatic = if c.auto_compile_on_save {
            format!("\n✓ {}", s.compile_on_save)
        } else {
            String::new()
        };
        let way = way_label(c, format);
        format!("{}\n{way}{automatic}", tip(Compile, Compile.label(s)))
    };
    let color = if running { p.warning } else { p.accent };
    let main = symbol(ui, c, mark, name, color).on_hover_text(help);
    if main.clicked() {
        chosen = Some(Compile);
    }
    if !c.inline_preview {
        for (action, mark, help, fits) in [
            (DraftRun, ">>", s.draft_help.as_str(), has_draft),
            (TogglePdf, "[p]", "", has_pdf),
        ] {
            if !fits {
                continue;
            }
            let button = ui
                .add_enabled_ui(action.fits(format), |ui| {
                    symbol(ui, c, mark, action.label(s), p.soft)
                })
                .inner
                .on_disabled_hover_text(action.misfit(format))
                .on_hover_text(format!("{}\n{help}", tip(action, action.label(s))).trim());
            if button.clicked() {
                chosen = Some(action);
            }
        }
    }
    (chosen, recipe, is_open)
}

#[test]
fn a_build_moves_nothing_in_the_status_line() {
    let keys = Bindings::parse(crate::keybinds::template()).unwrap();
    let c = Config {
        ui_style: super::styles::TUI.into(),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let mut widths = [0.; 2];
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        for (i, running) in [false, true].into_iter().enumerate() {
            ui.horizontal(|ui| {
                actions(
                    ui,
                    &Strings::default(),
                    &c,
                    &keys,
                    running,
                    Format::Latex,
                    [true; 2],
                );
                widths[i] = ui.min_rect().width();
            });
        }
    });
    output.textures_delta.clear();
    assert!(
        widths[0] > 100. && (widths[0] - widths[1]).abs() < 0.1,
        "{widths:?}"
    );
}

#[test]
fn dropup_runs_once_above_the_status_bar() {
    use egui::{Context, Event, PointerButton, Pos2, RawInput, Rect, Shape, vec2};
    let ctx = Context::default();
    let c = Config::default();
    let s = Strings::default();
    let keys = Bindings::parse(crate::keybinds::template()).unwrap();
    let frame = |events| {
        let mut selected = None;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(720., 480.))),
                events,
                ..Default::default()
            },
            |ui| {
                egui::Panel::bottom("status")
                    .exact_size(24.)
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            selected =
                                actions(ui, &s, &c, &keys, false, Format::Latex, [true; 2]).1;
                        });
                    });
            },
        );
        output.textures_delta.clear();
        (selected, output.shapes)
    };
    let click = |pos| {
        let event = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(pos), event(true), event(false)]).0
    };
    let arrow = frame(vec![])
        .1
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == "^" => {
                Some(shape.shape.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap();
    assert!(click(arrow).is_none());
    frame(vec![]);
    let shapes = frame(vec![]).1;
    assert!(shapes.iter().any(|shape| matches!(&shape.shape, Shape::Text(t) if t.galley.text().contains(&s.compile_on_save))));
    for recipe in &c.recipes {
        let label = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text() == recipe.name => Some(t.pos + vec2(5., 6.)),
                _ => None,
            })
            .expect("Missing recipe");
        assert!(label.y < arrow.y);
        if recipe.name == "Tectonic" {
            assert!(matches!(click(label), Some(Way::Recipe(name)) if name == "Tectonic"));
        }
    }
    assert_eq!(c.selected_recipe().name, "LuaLaTeX");
}

#[test]
fn portuguese_build_report() {
    let pt = Strings::load("pt-BR");
    pt.activate();
    let steps = Steps {
        ran: vec!["pdflatex".into()],
        skipped: vec!["biber".into()],
    };
    let report = steps.summary(1.5);
    let status = steps.finished(1.5, true);
    Strings::default().activate();
    assert_eq!(
        report,
        "Resumo: 1.5 s | executados: pdflatex | omitidos: biber"
    );
    assert!(!status.contains("skip"));
}
