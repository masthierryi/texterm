use super::widgets::row;
use crate::{
    config::Config,
    editor::keymap::Action::{self, *},
    i18n::Strings,
    keybinds::Bindings,
};
use egui::Ui;
pub fn show(
    ui: &mut Ui,
    s: &Strings,
    c: &Config,
    keys: &Bindings,
    pdf: bool,
    main: (bool, bool),
) -> (bool, Option<Action>) {
    let mut chosen = None;
    let mut open = false;
    let groups: [(&str, &[&[Action]]); 5] = [
        (
            &s.file_menu,
            &[
                &[Open, Folder],
                &[Save, SaveAs, AutoSave],
                &[Snippets, Keybinds, Themes, Recipes],
                &[Settings],
                &[Quit],
            ],
        ),
        (
            &s.edit_menu,
            &[
                &[Undo, Redo],
                &[PasteImage, SmartIndent],
                &[Bold, Italic, TextColor],
                &[EnableSnippets],
                &[SetVim(false), SetVim(true)],
            ],
        ),
        (
            &s.view_menu,
            &[
                &[ToggleMenu, MenuHint, AlwaysOnTop],
                &[Status(None), LineNumbers, ToggleRelative, Wrap],
                &[TogglePdf, Tree, Problems],
            ],
        ),
        (
            &s.latex_menu,
            &[
                &[TogglePreview],
                &[DraftRun, Compile],
                &[CompileOnSave],
                &[CleanBuild],
                &[SetMain, ClearMain],
            ],
        ),
        (
            &s.help_menu,
            &[
                &[GettingStarted],
                &[SnippetRef, KeyRef, PdfRef],
                &[Guide, About],
            ],
        ),
    ];
    egui::MenuBar::new()
        .config(
            egui::containers::menu::MenuConfig::default()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        )
        .ui(ui, |ui| {
            for (title, sections) in groups {
                open |= ui
                    .menu_button(title, |ui| {
                        let font = egui::TextStyle::Button.resolve(ui.style());
                        let measure = |label: &str| {
                            ui.painter()
                                .layout_no_wrap(
                                    label.to_owned(),
                                    font.clone(),
                                    ui.visuals().text_color(),
                                )
                                .size()
                                .x
                        };
                        let mut width = 0f32;
                        for &action in sections.iter().flat_map(|group| group.iter()) {
                            let chord = keys.active_chord(action, c.inline_preview);
                            let label = if action == ToggleMenu {
                                measure(&s.menu_mode)
                                    + measure(": ")
                                    + [&s.always, &s.hidden, &s.hover]
                                        .into_iter()
                                        .map(|v| measure(v))
                                        .fold(0., f32::max)
                            } else {
                                measure(action.label(s)).max(if action == TogglePreview {
                                    measure(&s.compiler_mode)
                                } else {
                                    0.
                                })
                            };
                            let indicator = matches!(
                                action,
                                ToggleMenu
                                    | AlwaysOnTop
                                    | MenuHint
                                    | AutoSave
                                    | CompileOnSave
                                    | Status(_)
                                    | LineNumbers
                                    | ToggleRelative
                                    | Wrap
                                    | Tree
                                    | Problems
                                    | TogglePdf
                                    | TogglePreview
                                    | EnableSnippets
                                    | SetVim(_)
                            );
                            width = width.max(
                                label
                                    + if indicator { 16. } else { 0. }
                                    + if chord.is_empty() {
                                        0.
                                    } else {
                                        measure(&chord) + 16.
                                    },
                            );
                        }
                        ui.set_width((width + 15.).ceil());
                        for (i, section) in sections.iter().enumerate() {
                            if section.contains(&SetMain) && !main.0 && !main.1 {
                                continue;
                            }
                            if i > 0 {
                                ui.separator();
                            }
                            for &a in *section {
                                if a == SetMain && !main.0 || a == ClearMain && !main.1 {
                                    continue;
                                }
                                if a == ToggleMenu {
                                    let (state, label, next) = match c.menu_bar_mode.as_str() {
                                        "always" => (Some(true), &s.always, "hidden"),
                                        "hidden" => (Some(false), &s.hidden, "hover"),
                                        _ => (None, &s.hover, "always"),
                                    };
                                    if row(
                                        ui,
                                        &format!("{}: {}", s.menu_mode, label),
                                        &keys.active_chord(a, c.inline_preview),
                                        Some(state),
                                    )
                                    .clicked()
                                    {
                                        chosen = Some(MenuMode(next));
                                    }
                                    continue;
                                }
                                let state = match a {
                                    AlwaysOnTop => Some(c.always_on_top),
                                    MenuHint => Some(c.show_menu_hint),
                                    AutoSave => Some(c.auto_save),
                                    CompileOnSave => Some(c.compile_on_save),
                                    Status(_) => Some(c.show_status_bar),
                                    LineNumbers => Some(c.line_numbers),
                                    ToggleRelative => Some(c.relative_line_numbers),
                                    Wrap => Some(c.word_wrap),
                                    Tree => Some(c.show_project_tree),
                                    Problems => Some(c.show_problems_panel),
                                    TogglePdf => Some(pdf),
                                    TogglePreview => Some(c.inline_preview),
                                    EnableSnippets => Some(c.snippets_enabled),
                                    SetVim(v) => Some(v == (c.editor_mode == "vim")),
                                    _ => None,
                                };
                                if a == TogglePreview
                                    && row(ui, &s.compiler_mode, "", Some(Some(!c.inline_preview)))
                                        .clicked()
                                    && c.inline_preview
                                {
                                    chosen = Some(a);
                                }
                                let item = row(
                                    ui,
                                    a.label(s),
                                    &keys.active_chord(a, c.inline_preview),
                                    state.map(Some),
                                );
                                if a == TogglePreview {
                                    item.clone().on_hover_text(&s.workflow_help);
                                } else if a == DraftRun {
                                    item.clone().on_hover_text(&s.draft_help);
                                }
                                if item.clicked() && (a != TogglePreview || !c.inline_preview) {
                                    chosen = Some(a);
                                    if matches!(
                                        a,
                                        Open | Folder
                                            | SaveAs
                                            | Settings
                                            | Snippets
                                            | Keybinds
                                            | Themes
                                            | Recipes
                                            | PdfRef
                                            | KeyRef
                                            | SnippetRef
                                            | GettingStarted
                                            | Guide
                                            | About
                                            | Quit
                                    ) {
                                        ui.close();
                                    }
                                }
                            }
                        }
                    })
                    .inner
                    .is_some();
            }
        });
    (open, chosen)
}

pub fn status_actions(ui: &mut Ui, s: &Strings, c: &Config, keys: &Bindings) -> Option<Action> {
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
                .replace("{shortcut}", &shortcut)
        }
    };
    let palette = crate::theme::palette(c);
    let accent = palette.accent;
    let size = c.ui_font_size;
    let outline = |ui: &mut Ui, width| super::widgets::tool(ui, c, width);
    if c.inline_preview {
        let (rect, response) = outline(ui, size * 3.35);
        super::widgets::paint(
            ui,
            rect.left_center() + egui::vec2(10., 0.),
            Some(c.fast_render_enabled),
        );
        let center = rect.center() + egui::vec2(size * 0.4, 0.);
        if c.toolbar_style == "ascii" {
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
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
            let (rect, response) = outline(ui, size * 2.35);
            let point = |x, y| rect.center() + egui::vec2(x, y) * (size / 18.);
            let filled = c.toolbar_style == "filled";
            let glyph = |vertices| super::widgets::glyph(ui, vertices, accent, filled);
            if c.toolbar_style == "ascii" {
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
            } else {
                glyph(vec![point(-5., -8.), point(8., 0.), point(-5., 8.)]);
            }
            if response
                .on_hover_text(if action == DraftRun {
                    format!("{}\n{}", tip(action, action.label(s)), s.draft_help)
                } else {
                    tip(action, action.label(s))
                })
                .clicked()
            {
                chosen = Some(action);
            }
        }
    }

    chosen
}

#[test]
fn view_stays_open_across_mode_changes() {
    use egui::{Context, Event, PointerButton, Pos2, RawInput};
    let ctx = Context::default();
    let keys = Bindings::parse(crate::keybinds::TEMPLATE).unwrap();
    let s = Strings::default();
    let mut c = Config::default();
    let frame = |events, c: &Config| {
        let mut result = (false, None);
        let mut out = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                result = show(ui, &s, c, &keys, false, (false, false));
                ui.horizontal(|ui| {
                    if let Some(a) = status_actions(ui, &s, c, &keys) {
                        result.1 = Some(a);
                    }
                });
            },
        );
        out.textures_delta.clear();
        (result, out)
    };
    let locate = |out: &egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with(label) => {
                    Some(t.pos + egui::vec2(4., 5.))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"))
    };
    let click = |pos: Pos2, c: &Config| {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(
            vec![Event::PointerMoved(pos), button(true), button(false)],
            c,
        )
        .0
    };
    let icons = |out: &egui::FullOutput| {
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Path(path) if matches!(path.points.len(), 3 | 5) && path.closed => {
                    Some(s.shape.visual_bounding_rect().center())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    c.inline_preview = true;
    c.toolbar_style = "ascii".into();
    let fast = frame(vec![], &c).1;
    assert!(icons(&fast).is_empty());
    assert_eq!(
        click(locate(&fast, &s.render_ascii), &c).1,
        Some(ToggleRender)
    );
    c.inline_preview = false;
    c.toolbar_style = "filled".into();
    let (_, out) = frame(vec![], &c);
    let buttons = icons(&out);
    assert_eq!(buttons.len(), 4);
    assert_eq!(click(buttons[3], &c).1, Some(TogglePdf));
    assert_eq!(click(buttons[1], &c).1, Some(DraftRun));
    assert_eq!(click(buttons[0], &c).1, Some(Compile));
    click(locate(&out, &s.view_menu), &c);
    for next in ["always", "hidden", "hover"] {
        frame(vec![], &c);
        let ((open, _), out) = frame(vec![], &c);
        assert!(open);
        let (_, action) = click(locate(&out, &s.menu_mode), &c);
        assert!(matches!(action,Some(MenuMode(value)) if value==next));
        c.menu_bar_mode = next.into();
    }
    assert!(frame(vec![], &c).0.0);
    for (label, expected) in [
        (&s.always_on_top, AlwaysOnTop),
        (&s.menu_hint, MenuHint),
        (&s.status, Status(None)),
        (&s.line_numbers, LineNumbers),
        (&s.relative, ToggleRelative),
        (&s.toggle_pdf, TogglePdf),
        (&s.tree, Tree),
        (&s.problems, Problems),
    ] {
        let ((open, _), out) = frame(vec![], &c);
        assert!(open);
        assert_eq!(click(locate(&out, label), &c).1, Some(expected));
    }
    let ((open, _), out) = frame(vec![], &c);
    assert!(open);
    assert!(!out.shapes.iter().any(
        |shape| matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()==s.toggle_preview)
    ));
    let latex = locate(&out, &s.latex_menu);
    egui::Popup::close_all(&ctx);
    frame(vec![], &c);
    click(latex, &c);
    frame(vec![], &c);
    for (label, action) in [
        (&s.toggle_preview, TogglePreview),
        (&s.draft_run, DraftRun),
        (&s.compile, Compile),
        (&s.clean_build, CleanBuild),
    ] {
        let ((open, _), out) = frame(vec![], &c);
        assert!(open);
        assert_eq!(click(locate(&out, label), &c).1, Some(action));
        if action == TogglePreview {
            c.inline_preview = !c.inline_preview;
        }
    }
}

pub fn hint(ctx: &egui::Context, s: &Strings, chord: &str, config: &Config) -> bool {
    egui::Area::new("menu_hint".into())
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0., 10.))
        .order(egui::Order::Middle)
        .movable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(ui.visuals().panel_fill.gamma_multiply(0.9))
                .corner_radius(14)
                .inner_margin(egui::Margin::symmetric(10, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.weak(s.hint_text.replace("{menu}", chord));
                        super::widgets::tool_text(ui, config, &s.dismiss_hint).clicked()
                    })
                    .inner
                })
                .inner
        })
        .inner
}
