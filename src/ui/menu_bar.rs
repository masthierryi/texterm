use super::widgets::{row, row_width};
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
    running: bool,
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
                &[SaveVersion, VersionHistory],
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
                &[ToggleMenu, AlwaysOnTop],
                &[Status(None), LineNumbers, ToggleRelative, Wrap],
                &[TogglePdf, Tree, Problems, LiveStrip],
                &[Ai, Git],
            ],
        ),
        (
            &s.latex_menu,
            &[
                &[TogglePreview],
                &[DraftRun, Compile],
                &[CompileOnSave],
                &[CleanAuxRebuild, CleanBuild],
                &[SetMain, ClearMain],
                &[ReportBadJump],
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
            let font = egui::TextStyle::Button.resolve(ui.style());
            let width = groups
                .iter()
                .map(|(title, _)| {
                    ui.painter()
                        .layout_no_wrap((*title).into(), font.clone(), ui.visuals().text_color())
                        .size()
                        .x
                })
                .fold(0.0, f32::max)
                .ceil()
                + 2. * ui.spacing().button_padding.x;
            ui.spacing_mut().item_spacing.x = 4.;
            for (title, sections) in groups {
                let button = egui::Button::new(title)
                    .min_size(egui::vec2(width, ui.spacing().interact_size.y));
                open |= egui::containers::menu::MenuButton::from_button(button)
                    .ui(ui, |ui| {
                        // Rows are contiguous grid lines; the popup is as wide as
                        // its widest label plus shortcut, so they never collide.
                        ui.spacing_mut().item_spacing.y = 0.;
                        let mut width = 0f32;
                        for &action in sections.iter().flat_map(|group| group.iter()) {
                            let chord = keys.active_chord(action, c.inline_preview);
                            let labels: Vec<String> = match action {
                                ToggleMenu => [&s.always, &s.hidden, &s.hover]
                                    .into_iter()
                                    .map(|v| format!("{}: {v}", s.menu_mode))
                                    .collect(),
                                TogglePreview => {
                                    vec![action.label(s).to_owned(), s.compiler_mode.clone()]
                                }
                                _ => vec![action.label(s).to_owned()],
                            };
                            for label in &labels {
                                width = width.max(row_width(ui, label, &chord));
                            }
                        }
                        ui.set_width(width);
                        for (i, section) in sections.iter().enumerate() {
                            if section.contains(&SetMain) && !main.0 && !main.1 {
                                continue;
                            }
                            if i > 0 {
                                ui.separator();
                            }
                            for &a in *section {
                                if running && a == DraftRun {
                                    continue;
                                }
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
                                    AutoSave => Some(c.auto_save),
                                    CompileOnSave => Some(c.compile_on_save),
                                    Status(_) => Some(c.show_status_bar),
                                    LineNumbers => Some(c.line_numbers),
                                    ToggleRelative => Some(c.relative_line_numbers),
                                    Wrap => Some(c.word_wrap),
                                    Tree => Some(c.show_project_tree),
                                    Problems => Some(c.show_problems_panel),
                                    LiveStrip => Some(c.live_preview_strip),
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
                                let chord = keys.active_chord(a, c.inline_preview);
                                let item = row(
                                    ui,
                                    if running && a == Compile {
                                        "■ Stop"
                                    } else {
                                        a.label(s)
                                    },
                                    if running && a == Compile { "" } else { &chord },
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
                                        Ai | Git
                                            | Open
                                            | Folder
                                            | SaveAs
                                            | SaveVersion
                                            | VersionHistory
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
                    .1
                    .is_some();
            }
        });
    (open, chosen)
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
                result = show(ui, &s, c, &keys, false, false, (false, false));
                ui.horizontal(|ui| {
                    if let Some(a) = super::status_bar::actions(ui, &s, c, &keys, false).0 {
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
    assert_eq!(buttons.len(), 5);
    assert_eq!(click(buttons[4], &c).1, Some(TogglePdf));
    assert_eq!(click(buttons[2], &c).1, Some(DraftRun));
    assert_eq!(click(buttons[1], &c).1, Some(Compile));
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
        (&String::from("Clean aux rebuild"), CleanAuxRebuild),
        (&String::from("Report bad jump"), ReportBadJump),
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
        .fade_in(false)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0., 10.))
        .order(egui::Order::Middle)
        .movable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(ui.visuals().window_fill)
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
