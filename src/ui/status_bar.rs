use crate::{
    config::Config,
    editor::keymap::Action::{self, *},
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
pub(crate) fn collaborators(ui: &mut Ui, count: Option<usize>, c: &Config) {
    if let Some(count) = count {
        let full = format!("{count} online");
        let compact = if ui.available_width() < 24. * c.ui_font_size {
            format!("●{count}")
        } else {
            full.clone()
        };
        ui.add(
            egui::Label::new(egui::RichText::new(compact).color(crate::theme::palette(c).accent))
                .truncate()
                .selectable(false),
        )
        .on_hover_text(full);
    }
}

#[test]
fn collaborators_fit_both_styles_at_800() {
    for style in ["tui", "modern_gui"] {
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
                    collaborators(ui, None, &config);
                    assert_eq!(before, ui.cursor().left());
                    collaborators(ui, Some(64), &config);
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
pub fn actions(
    ui: &mut Ui,
    s: &Strings,
    c: &Config,
    keys: &Bindings,
    running: bool,
) -> (Option<Action>, Option<String>, bool) {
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
    let outline = |ui: &mut Ui, width: f32| {
        let width = if modern { size * 1.65 } else { width };
        super::widgets::tool(ui, c, width - 2.)
    };
    if c.inline_preview {
        let terminal = super::styles::active(c).terminal_labels();
        let width = if terminal && c.toolbar_style == "ascii" {
            // `[x] [R]`: the text indicator plus the label, cell by cell.
            size * 0.62 * (4 + s.render_ascii.chars().count()) as f32 + 16.
        } else {
            size * 3.35
        };
        let (rect, response) = outline(ui, width);
        let end = super::widgets::paint(
            ui,
            rect.left_center() + egui::vec2(10., 0.),
            Some(c.fast_render_enabled),
        );
        let center = rect.center() + egui::vec2(size * 0.4, 0.);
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
            let (rect, response) = if action == Compile && running {
                // Match the combined run and recipe controls, including their gap.
                let width = if modern {
                    size * 1.65 * 2. - 4.
                        + super::styles::active(c).icon_padding()
                        + ui.spacing().item_spacing.x
                } else {
                    size * 3.4 - 4.
                        + super::styles::active(c).icon_padding()
                        + ui.spacing().item_spacing.x
                };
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
                let height =
                    (button.rect.top() - ui.ctx().content_rect().top() - 28.).clamp(32., 360.);
                dropup_open = egui::Popup::menu(&button)
                    .align(egui::RectAlign::TOP_END)
                    .align_alternatives(&[egui::RectAlign::TOP_START])
                    .frame(super::styles::active(c).popup_frame(ui.style(), palette))
                    .show(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        let width = super::widgets::rows_width(
                            ui,
                            c.recipes.iter().map(|r| r.name.as_str()),
                        ) + 12.;
                        ui.set_width(width.min(ui.ctx().content_rect().width() - 32.));
                        let current = c.selected_recipe().name.clone();
                        egui::ScrollArea::vertical()
                            .max_height(height)
                            .show(ui, |ui| {
                                for entry in &c.recipes {
                                    let selected = entry.name == current;
                                    if super::widgets::option_row(
                                        ui,
                                        &entry.name,
                                        selected,
                                        None,
                                        None,
                                    )
                                    .clicked()
                                    {
                                        recipe = Some(entry.name.clone());
                                        ui.close();
                                    }
                                }
                            });
                    })
                    .is_some();
                run
            } else {
                outline(ui, size * 2.35)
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
                .on_hover_text(if action == DraftRun {
                    format!("{}\n{}", tip(action, action.label(s)), s.draft_help)
                } else if action == Compile && running {
                    "Stop".to_owned()
                } else if action == Compile {
                    format!(
                        "{}\n{}",
                        tip(action, action.label(s)),
                        c.selected_recipe().name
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
fn dropup_runs_once_above_the_status_bar() {
    use egui::{Context, Event, PointerButton, Pos2, RawInput, Rect, Shape, vec2};
    let ctx = Context::default();
    let c = Config::default();
    let s = Strings::default();
    let keys = Bindings::parse(crate::keybinds::TEMPLATE).unwrap();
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
                            selected = actions(ui, &s, &c, &keys, false).1;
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
            assert_eq!(click(label).as_deref(), Some("Tectonic"));
        }
    }
    assert_eq!(c.selected_recipe().name, "LuaLaTeX");
}
