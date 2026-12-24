//! A linha de estado: o que o programa está fazendo e o que falta fazer.
//!
//! Ideia central: durante uma compilação, os passos dela aparecem com o tempo de cada
//! um; fora dela, a linha diz a receita e o resultado da última. Cada item é também um
//! botão para o que ele diz. Entra: o progresso. Sai: a ação escolhida.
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
        format!(
            "Summary: {seconds:.1} s | ran: {} | skipped: {}",
            list(&self.ran),
            list(&self.skipped)
        )
    }
    pub fn finished(&self, seconds: f64, ok: bool) -> String {
        let n = self.ran.len();
        let k = self.skipped.len();
        if !ok {
            format!("✗ err · {seconds:.1} s")
        } else if k == 0 {
            format!("✓ {seconds:.1} s")
        } else {
            format!("✓ {n}/{} ({k} skip) · {seconds:.1} s", n + k)
        }
    }
}
/// Quantas pessoas estão na sessão e quantas mensagens esperam. `true` quando clicado,
/// o que abre a conversa.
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
/// Como compilar, escolhido ao lado do botão.
pub enum Way {
    Recipe(String),
    /// O que grava o PDF para o Pandoc.
    Engine(String),
    MarkdownStyle(String),
}
/// O que o botão de compilar vai usar.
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

/// Os motores e os estilos do Markdown.
fn markdown_rows(ui: &mut Ui, c: &Config) -> Option<Way> {
    use crate::compiler::runner::markup;
    let mut way = None;
    // Procurar programas lê muitas pastas: uma vez a cada abertura.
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
    ui.weak(tr("Style of the document"));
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

/// As receitas, e compilar ao salvar. Devolve também se está aberto.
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
            egui::ScrollArea::vertical()
                .max_height(room.clamp(32., 360.))
                .min_scrolled_height(room.clamp(32., 360.))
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
                            // Fora da disposição justificada do menu, que espalha as palavras.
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

pub fn actions(
    ui: &mut Ui,
    s: &Strings,
    c: &Config,
    keys: &Bindings,
    running: bool,
    format: Format,
) -> (Option<Action>, Option<Way>, bool) {
    let mut dropup_open = false;
    let mut recipe = None;
    let mut chosen = None;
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
    let palette = crate::theme::palette(c);
    let accent = palette.accent;
    let size = c.ui_font_size;
    let modern = !super::styles::active(c).terminal_labels();
    let tool_width = |width: f32| (if modern { size * 1.65 } else { width }) - 2.;
    let outline = |ui: &mut Ui, width: f32| super::widgets::tool(ui, c, tool_width(width));
    if c.inline_preview && !running {
        let terminal = super::styles::active(c).terminal_labels();
        let width = if terminal {
            // `[x]` e depois o nome, ou um ícone da largura de duas células.
            let label = if c.toolbar_style == "ascii" {
                s.render_ascii.chars().count()
            } else {
                2
            };
            size * 0.62 * (4 + label) as f32 + 16.
        } else {
            size * 3.35
        };
        let (rect, response) = super::widgets::tool(ui, c, width - 2.);
        let end = super::widgets::paint(
            ui,
            rect.left_center() + egui::vec2(10., 0.),
            Some(c.fast_render_enabled),
        );
        let center = egui::pos2(end + 4. + size * 0.4, rect.center().y);
        if c.toolbar_style == "ascii" {
            ui.painter().text(
                egui::pos2(end + 4., rect.center().y),
                egui::Align2::LEFT_CENTER,
                &s.render_ascii,
                egui::FontId::monospace(size),
                accent,
            );
        } else {
            let p = |x, y| center + egui::vec2(x, y) * (size / 18.);
            let filled = c.toolbar_style == "filled";
            let glyph = |points| super::widgets::glyph(ui, points, accent, filled);
            if filled {
                glyph(vec![p(-7., -8.), p(7., -8.), p(7., -5.), p(-1., -5.)]);
                glyph(vec![p(-7., -8.), p(-1., -5.), p(3., 0.), p(-1., 0.)]);
                glyph(vec![p(-1., 0.), p(3., 0.), p(-1., 5.), p(-7., 8.)]);
                glyph(vec![p(-7., 8.), p(-1., 5.), p(7., 5.), p(7., 8.)]);
            } else {
                glyph(vec![
                    p(-7., -8.),
                    p(7., -8.),
                    p(7., -5.),
                    p(-1., -5.),
                    p(3., 0.),
                    p(-1., 5.),
                    p(7., 5.),
                    p(7., 8.),
                    p(-7., 8.),
                    p(-1., 0.),
                ]);
            }
        }
        if response
            .on_hover_text(tip(ToggleRender, &s.toggle_render))
            .clicked()
        {
            chosen = Some(ToggleRender);
        }
    } else {
        for action in [Compile, DraftRun, TogglePdf] {
            if c.inline_preview && action != Compile {
                continue;
            }
            let (rect, response) = if action == Compile && running {
                // Casa com os controles juntos de compilar e receita, que não têm espaço entre
                // si.
                let width = tool_width(size * 2.05)
                    + tool_width(size * 1.35)
                    + super::styles::active(c).icon_padding();
                super::widgets::tool(ui, c, width)
            } else if action == Compile {
                let spacing = ui.spacing().item_spacing.x;
                ui.spacing_mut().item_spacing.x = 0.;
                let (run, arrow) = if ui.layout().main_dir() == egui::Direction::RightToLeft {
                    let arrow = outline(ui, size * 1.35);
                    ui.spacing_mut().item_spacing.x = spacing;
                    (outline(ui, size * 2.05), arrow)
                } else {
                    let run = outline(ui, size * 2.05);
                    ui.spacing_mut().item_spacing.x = spacing;
                    (run, outline(ui, size * 1.35))
                };
                let center = arrow.0.center();
                let offset = |x, y| center + egui::vec2(x, y) * size;
                super::widgets::glyph(
                    ui,
                    vec![offset(-0.28, -0.13), offset(0.28, -0.13), offset(0., 0.18)],
                    accent,
                    true,
                );
                let button = arrow.1.on_hover_text(&s.run_recipe);
                (chosen, recipe, dropup_open) = recipe_menu(&button, s, c, true, format);
                run
            } else {
                let is_enabled = action.fits(format);
                ui.add_enabled_ui(is_enabled, |ui| outline(ui, size * 2.35))
                    .inner
            };
            let accent = if action.fits(format) {
                accent
            } else {
                accent.gamma_multiply(0.35)
            };
            let point = |x, y| rect.center() + egui::vec2(x, y) * (size / 18.);
            let filled = c.toolbar_style == "filled";
            let glyph = |vertices| super::widgets::glyph(ui, vertices, accent, filled);
            if c.toolbar_style == "ascii" && !(running && action == Compile) {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    if action == TogglePdf {
                        &s.pdf_ascii
                    } else if action == DraftRun {
                        &s.draft_ascii
                    } else {
                        &s.run_ascii
                    },
                    egui::FontId::monospace(size),
                    accent,
                );
            } else if action == TogglePdf {
                glyph(vec![
                    point(-6., -8.),
                    point(2., -8.),
                    point(6., -4.),
                    point(6., 8.),
                    point(-6., 8.),
                ]);
                let ink = if filled { palette.bg } else { accent };
                for y in [-1., 3.] {
                    ui.painter()
                        .line_segment([point(-3., y), point(3., y)], (1.2, ink));
                }
            } else if action == DraftRun && !filled {
                glyph(vec![
                    point(3., -9.),
                    point(-6., 1.),
                    point(-0.5, 1.),
                    point(-3., 9.),
                    point(6., -1.),
                    point(0.5, -1.),
                ]);
            } else if action == DraftRun {
                glyph(vec![point(3., -9.), point(-6., 1.), point(1., 1.)]);
                glyph(vec![point(-1., -1.), point(6., -1.), point(-3., 9.)]);
            } else if running {
                glyph(vec![
                    point(-6., -6.),
                    point(6., -6.),
                    point(6., 6.),
                    point(-6., 6.),
                ]);
            } else {
                glyph(vec![point(-5., -8.), point(8., 0.), point(-5., 8.)]);
            }
            if response
                .on_disabled_hover_text(action.misfit(format))
                .on_hover_text(if action == DraftRun {
                    format!("{}\n{}", tip(action, action.label(s)), s.draft_help)
                } else if action == Compile && running {
                    "Stop".to_owned()
                } else if action == Compile {
                    format!(
                        "{}\n{}{}",
                        tip(action, action.label(s)),
                        way_label(c, format),
                        if c.auto_compile_on_save {
                            format!("\n✓ {}", s.compile_on_save)
                        } else {
                            String::new()
                        }
                    )
                } else {
                    tip(action, action.label(s))
                })
                .clicked()
            {
                chosen = Some(action);
            }
        }
    }

    (chosen, recipe, dropup_open)
}

#[test]
fn stop_matches_armed_compile_and_arrow_at_800() {
    let keys = Bindings::parse(crate::keybinds::template()).unwrap();
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let c = Config {
            ui_style: style.into(),
            auto_compile_on_save: true,
            inline_preview: false,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut widths = [0.; 2];
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800., 600.),
                )),
                ..Default::default()
            },
            |ui| {
                for (i, running) in [false, true].into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = super::styles::active(&c).status_gap();
                        let before = ui.cursor().left();
                        actions(ui, &Strings::default(), &c, &keys, running, Format::Latex);
                        widths[i] = ui.cursor().left() - before;
                    });
                }
            },
        );
        output.textures_delta.clear();
        assert!((widths[0] - widths[1]).abs() < 0.1, "{style}: {widths:?}");
    }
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
                            selected = actions(ui, &s, &c, &keys, false, Format::Latex).1;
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
            Shape::Path(path)
                if path.points.len() == 3
                    && path.closed
                    && shape.shape.visual_bounding_rect().height() < 9. =>
            {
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
