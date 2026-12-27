//! O menu do programa.
//!
//! Ideia central: o menu é uma tabela de `Action`; o nome, o ícone, o atalho e se está
//! disponível vêm da própria ação, e o que é de um módulo que dorme não aparece. Entra:
//! a configuração e o formato do documento. Sai: a ação escolhida.
use super::widgets::{icon_row, row, row_width};
use crate::i18n::tr;
use crate::ui::collaboration::Dialog;
use crate::{
    config::{Config, PageView},
    editor::keymap::{
        Action::{self, *},
        Tool,
    },
    format::Format,
    i18n::Strings,
    keybinds::Bindings,
    modules::Module,
};
use egui::Ui;
#[derive(Clone, Copy)]
pub enum ToolAction {
    Open(Dialog),
    CollaborationSettings,
    CopyInvite,
    Chat,
    Stop,
    Exit,
    Sync,
    Completion,
    Context,
}

/// O ícone de uma ação nos menus. As que ligam e desligam algo não têm: a
/// coluna é da marca.
pub fn icon_of(action: Action) -> Option<&'static str> {
    Some(match action {
        Open => "file",
        Folder => "folder",
        Action::NewProject | New => "plus",
        Save => "save",
        SaveAs => "copy",
        SaveVersion => "reference",
        VersionHistory => "history",
        Settings => "settings",
        Keybinds => "keyboard",
        Themes | ChooseTheme => "palette",
        Recipes => "sliders",
        Snippets => "code",
        Dictionary => "spelling",
        Quit => "exit",
        Undo => "undo",
        Redo => "redo",
        Bold => "bold",
        Italic => "italic",
        PasteImage => "image",
        Action::Tool(Tool::Symbols) => "symbols",
        Action::Tool(Tool::Equation) => "equation",
        Action::Tool(Tool::Table) => "table",
        Action::Tool(Tool::References) => "reference",
        Compile => "play",
        DraftRun => "draft",
        CleanAuxRebuild => "restart",
        CleanBuild => "trash",
        PdfWindow => "external",
        GettingStarted | Guide => "book",
        KeyRef | SnippetRef | PdfRef | Cheatsheets => "list",
        About => "info",
        Git => "branch",
        Ai => "ai",
        Palette | Quick => "search",
        _ => return None,
    })
}

const OPEN_FIRST: &str = "open_first_menu";

/// O próximo quadro que mostrar o menu abre o primeiro grupo dele.
pub fn open_first(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(OPEN_FIRST.into(), true));
}

fn session_items(running: bool, guest: bool) -> &'static [(&'static str, ToolAction)] {
    if guest {
        &[
            ("Session chat", ToolAction::Chat),
            ("Exit Session", ToolAction::Exit),
        ]
    } else if running {
        &[
            (
                "Host / Collaboration Settings",
                ToolAction::CollaborationSettings,
            ),
            ("Copy Invite Link", ToolAction::CopyInvite),
            ("Session chat", ToolAction::Chat),
            ("Stop Server", ToolAction::Stop),
        ]
    } else {
        &[
            (
                "Host / Collaboration Settings",
                ToolAction::CollaborationSettings,
            ),
            ("Join Hosted Project...", ToolAction::Open(Dialog::Join)),
        ]
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    s: &Strings,
    c: &Config,
    keys: &Bindings,
    sync_block: Option<&str>,
    running: bool,
    pdf: bool,
    main: (bool, bool),
    collab: &crate::ui::collaboration::Collaboration,
    format: Format,
) -> (bool, Option<Action>, Option<ToolAction>) {
    let mut session = None;
    let mut chosen = None;
    let mut open = false;
    let all: [(&str, &[&[Action]]); 7] = [
        (
            &s.file_menu,
            &[
                &[Open, Folder, Action::NewProject],
                &[Save, SaveAs, AutoSave],
                &[SaveVersion, VersionHistory],
                &[Snippets, Dictionary, Keybinds, Themes, Recipes],
                &[Settings],
                &[Quit],
            ],
        ),
        (
            &s.edit_menu,
            &[
                &[Undo, Redo],
                &[SmartIndent],
                &[Bold, Italic, TextColor],
                &[SpellCheck, GrammarCheck],
                &[SetVim(false), SetVim(true)],
            ],
        ),
        (
            tr("Insert"),
            &[
                &[
                    Action::Tool(Tool::Symbols),
                    Action::Tool(Tool::Equation),
                    Action::Tool(Tool::Table),
                ],
                &[Action::Tool(Tool::References)],
                &[PasteImage],
            ],
        ),
        (
            &s.view_menu,
            &[
                &[ToggleMenu, AlwaysOnTop],
                &[Status(None), LineNumbers, ToggleRelative, Wrap],
                &[TogglePdf, PdfWindow, Tree, Problems, LiveStrip],
            ],
        ),
        (
            &s.compiler_menu,
            &[
                &[TogglePreview],
                &[Sheet(PageView::Single), Sheet(PageView::Beside)],
                &[DraftRun, Compile],
                &[CompileOnSave],
                &[CleanAuxRebuild, CleanBuild],
                &[SetMain, ClearMain],
            ],
        ),
        (tr("Tools"), &[]),
        (
            &s.help_menu,
            &[
                &[GettingStarted],
                &[SnippetRef, KeyRef, PdfRef],
                &[Guide, About],
            ],
        ),
    ];
    // O que dorme sai do menu, e um menu que fica vazio sai da barra.
    let tools = tr("Tools");
    let has = |module| c.has(module);
    let has_tools = has(Module::Git) || has(Module::Ai) || has(Module::Collab) || collab.running();
    let awake = |section: &&[Action]| -> Vec<Action> {
        section
            .iter()
            .copied()
            .filter(|action| action.is_awake(c.modules))
            .collect()
    };
    let groups: Vec<(&str, Vec<Vec<Action>>)> = all
        .iter()
        .map(|(title, sections)| {
            let sections = sections
                .iter()
                .map(awake)
                .filter(|section| !section.is_empty());
            (*title, sections.collect::<Vec<_>>())
        })
        .filter(|(title, sections)| !sections.is_empty() || *title == tools && has_tools)
        .collect();
    egui::MenuBar::new()
        .config(
            egui::containers::menu::MenuConfig::default()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        )
        .ui(ui, |ui| {
            // Usa a largura natural dos nomes, e o menu a mais cabe em janelas
            // estreitas.
            ui.spacing_mut().item_spacing.x = 4.;

            let ids: Vec<_> = groups
                .iter()
                .map(|(title, _)| ui.make_persistent_id(("top_menu", title)))
                .collect();
            let current = ids
                .iter()
                .position(|id| egui::Popup::is_id_open(ui.ctx(), *id));
            let blocks = super::styles::active(c).blocks();
            let buttons: Vec<_> = groups
                .iter()
                .enumerate()
                .map(|(i, (title, _))| {
                    let mut button = egui::Button::new(*title);
                    if blocks {
                        let palette = crate::theme::palette(c);
                        button = button
                            .fill(palette.panel.gamma_multiply(0.48))
                            .stroke((1., super::styles::blocks::INK));
                    }
                    if current == Some(i) {
                        button = button.fill(ui.visuals().widgets.hovered.weak_bg_fill);
                    }
                    ui.add(button)
                })
                .collect();
            if ui
                .data_mut(|d| d.remove_temp::<bool>(OPEN_FIRST.into()))
                .is_some()
            {
                egui::Popup::open_id(ui.ctx(), ids[0]);
            }
            let hovered = buttons.iter().position(|r| r.hovered());
            if let Some(next) = hover_switch(current, hovered)
                && !buttons[next].clicked()
            {
                egui::Popup::open_id(ui.ctx(), ids[next]);
            }
            for ((_, sections), (id, button)) in
                groups.into_iter().zip(ids.into_iter().zip(&buttons))
            {
                open |= super::widgets::dropdown(button)
                    .id(id)
                    .show(|ui| {
                        super::widgets::dropdown_spacing(ui);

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
                        if sections.is_empty() {
                            let (git, ai) = (has(Module::Git), has(Module::Ai));
                            let collaboration = has(Module::Collab);
                            let panel = keys.active_chord(Git, c.inline_preview);
                            let assistant = keys.active_chord(Ai, c.inline_preview);
                            let items = session_items(collab.running(), collab.guest());
                            let width = row_width(ui, "Host / Collaboration Settings", "")
                                .max(row_width(ui, "AI Assistant", &assistant))
                                .max(row_width(ui, "Git Panel", &panel));
                            ui.set_width(width);
                            if git {
                                super::widgets::group_name(ui, "Git");
                                if icon_row(ui, Some("branch"), "Git Panel", &panel, None).clicked()
                                {
                                    chosen = Some(Git);
                                }
                                if ui
                                    .add_enabled_ui(sync_block.is_none(), |ui| {
                                        row(ui, "Git Sync", "", None)
                                    })
                                    .inner
                                    .on_disabled_hover_text(sync_block.unwrap_or_default())
                                    .clicked()
                                {
                                    session = Some(ToolAction::Sync);
                                }
                            }
                            if collaboration || collab.running() {
                                if git {
                                    super::widgets::divider(ui);
                                }
                                super::widgets::group_name(ui, "Collaboration");
                                for &(label, action) in items {
                                    if matches!(
                                        action,
                                        ToolAction::Open(_) | ToolAction::CollaborationSettings
                                    ) && !collaboration
                                    {
                                        continue;
                                    }
                                    if matches!(action, ToolAction::CopyInvite)
                                        && collab.invite().is_none()
                                    {
                                        continue;
                                    }
                                    if row(ui, label, "", None).clicked() {
                                        session = Some(action);
                                    }
                                }
                            }
                            if ai {
                                if git || collaboration || collab.running() {
                                    super::widgets::divider(ui);
                                }
                                super::widgets::group_name(ui, "AI");
                                if icon_row(ui, Some("ai"), "AI Assistant", &assistant, None)
                                    .clicked()
                                {
                                    chosen = Some(Ai);
                                }
                                for (label, enabled, action) in [
                                    (
                                        "AI completion",
                                        c.ghost_text_enabled,
                                        ToolAction::Completion,
                                    ),
                                    (
                                        "Include active context",
                                        c.ai_include_active_context,
                                        ToolAction::Context,
                                    ),
                                ] {
                                    if row(ui, label, "", Some(Some(enabled))).clicked() {
                                        session = Some(action);
                                    }
                                }
                            }
                            if chosen.is_some() || session.is_some_and(tool_closes) {
                                ui.close();
                            }
                            return;
                        }
                        ui.set_width(width);
                        for (i, section) in sections.iter().enumerate() {
                            if section.contains(&SetMain) && !main.0 && !main.1 {
                                continue;
                            }
                            if i > 0 {
                                super::widgets::divider(ui);
                            }
                            for &a in section {
                                if running && a == DraftRun {
                                    continue;
                                }
                                if a == SetMain && !main.0 || a == ClearMain && !main.1 {
                                    continue;
                                }
                                if a == ToggleMenu {
                                    let (state, label, next) = match super::styles::menu_mode(c) {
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
                                    CompileOnSave => Some(c.auto_compile_on_save),
                                    Status(_) => Some(c.show_status_bar),
                                    LineNumbers => Some(c.line_numbers),
                                    ToggleRelative => Some(c.relative_line_numbers),
                                    Wrap => Some(c.word_wrap),
                                    Tree => Some(c.show_project_tree),
                                    Problems => Some(c.show_problems_panel),
                                    LiveStrip => Some(c.live_preview_strip),
                                    Sheet(view) => Some(c.inline_preview && c.page_view == view),
                                    PdfWindow => Some(c.pdf_window),
                                    TogglePdf => Some(pdf),
                                    TogglePreview => Some(c.inline_preview),
                                    SpellCheck => Some(c.spell_check),
                                    GrammarCheck => Some(c.grammar_check),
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
                                let item = ui
                                    .add_enabled_ui(a.fits(format), |ui| {
                                        icon_row(
                                            ui,
                                            if blocks {
                                                match a {
                                                    Compile => Some("run"),
                                                    TogglePreview => Some("bolt"),
                                                    Sheet(PageView::Single) => Some("eye"),
                                                    Sheet(PageView::Beside) => Some("book"),
                                                    CompileOnSave => Some("switch"),
                                                    _ => icon_of(a),
                                                }
                                            } else {
                                                icon_of(a)
                                            },
                                            if running && a == Compile {
                                                "■ Stop"
                                            } else {
                                                a.label(s)
                                            },
                                            if running && a == Compile { "" } else { &chord },
                                            state.map(Some),
                                        )
                                    })
                                    .inner;
                                if !a.fits(format) {
                                    item.on_disabled_hover_text(a.misfit(format));
                                    continue;
                                }
                                if a == TogglePreview {
                                    item.clone().on_hover_text(&s.workflow_help);
                                } else if a == DraftRun {
                                    item.clone().on_hover_text(&s.draft_help);
                                }
                                if item.clicked() && (a != TogglePreview || !c.inline_preview) {
                                    chosen = Some(a);
                                    if closes(a) {
                                        ui.close();
                                    }
                                }
                            }
                        }
                    })
                    .is_some();
            }
            let mut empty = ui.available_rect_before_wrap();
            let controls = super::window_controls::width(c);
            empty.max.x = empty
                .right()
                .min(ui.ctx().viewport_rect().right() - controls);
            if empty.is_positive() && !open {
                let drag = ui.interact(empty, ui.id().with("menu_drag"), egui::Sense::drag());
                if drag.drag_started_by(egui::PointerButton::Primary) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
            }
        });
    (open, chosen, session)
}

#[test]
fn collab_menu_order_and_session_items() {
    let labels = |running, guest| {
        session_items(running, guest)
            .iter()
            .map(|i| i.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(false, false),
        ["Host / Collaboration Settings", "Join Hosted Project..."]
    );
    assert_eq!(
        labels(true, false),
        [
            "Host / Collaboration Settings",
            "Copy Invite Link",
            "Session chat",
            "Stop Server"
        ]
    );
    assert_eq!(labels(true, true), ["Session chat", "Exit Session"]);
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let ctx = egui::Context::default();
        let c = Config {
            ui_style: style.into(),
            ..Default::default()
        };
        let s = Strings::default();
        crate::ui::styles::apply(&ctx, &c, super::styles::active(&c).default_ui_font().1);
        let keys = Bindings::parse(crate::keybinds::template()).unwrap();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(480., 240.),
                )),
                ..Default::default()
            },
            |ui| {
                show(
                    ui,
                    &s,
                    &c,
                    &keys,
                    None,
                    false,
                    false,
                    (false, false),
                    &Default::default(),
                    Format::Latex,
                );
            },
        );
        out.textures_delta.clear();
        let titles: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t) => {
                    assert!(t.pos.x + t.galley.size().x <= 480.);
                    Some(t.galley.text())
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            titles,
            [
                &s.file_menu,
                &s.edit_menu,
                "Insert",
                &s.view_menu,
                &s.compiler_menu,
                "Tools",
                &s.help_menu
            ]
        );
    }
}

#[test]
fn view_stays_open_across_mode_changes() {
    use egui::{Context, Event, PointerButton, Pos2, RawInput};
    let ctx = Context::default();
    let keys = Bindings::parse(crate::keybinds::template()).unwrap();
    let s = Strings::default();
    let mut c = Config {
        ui_style: "tui".into(),
        menu_bar_mode: "hover".into(),
        ..Default::default()
    };
    let frame = |events, c: &Config| {
        let mut result = (false, None);
        let mut out = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let (open, chosen, _) = show(
                    ui,
                    &s,
                    c,
                    &keys,
                    None,
                    false,
                    false,
                    (false, false),
                    &Default::default(),
                    Format::Latex,
                );
                result = (open, chosen);
                ui.horizontal(|ui| {
                    if let Some(a) =
                        super::status_bar::actions(ui, &s, c, &keys, false, Format::Latex).0
                    {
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
    let latex = locate(&out, &s.compiler_menu);
    assert!(frame(vec![Event::PointerMoved(latex)], &c).0.0);
    locate(&frame(vec![], &c).1, &s.draft_run);
    click(egui::pos2(700., 500.), &c);
    assert!(!frame(vec![], &c).0.0);
    click(latex, &c);
    frame(vec![], &c);
    for (label, action) in [
        (&s.toggle_preview, TogglePreview),
        (&s.draft_run, DraftRun),
        (&s.compile, Compile),
        (&s.clean_build, CleanBuild),
        (&String::from("Clean aux rebuild"), CleanAuxRebuild),
    ] {
        let ((open, _), out) = frame(vec![], &c);
        assert!(open);
        assert_eq!(click(locate(&out, label), &c).1, Some(action));
        if action == TogglePreview {
            c.inline_preview = !c.inline_preview;
            assert!(frame(vec![], &c).0.0);
        } else {
            assert!(!frame(vec![], &c).0.0);
            click(latex, &c);
            frame(vec![], &c);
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

fn hover_switch(current: Option<usize>, hovered: Option<usize>) -> Option<usize> {
    hovered.filter(|i| current.is_some_and(|old| old != *i))
}
fn tool_closes(action: ToolAction) -> bool {
    !matches!(action, ToolAction::Completion | ToolAction::Context)
}
fn closes(a: Action) -> bool {
    !matches!(
        a,
        AutoSave
            | SpellCheck
            | GrammarCheck
            | SetVim(_)
            | ToggleMenu
            | MenuMode(_)
            | AlwaysOnTop
            | Status(_)
            | LineNumbers
            | ToggleRelative
            | Wrap
            | TogglePdf
            | Tree
            | Problems
            | LiveStrip
            | Sheet(_)
            | TogglePreview
            | CompileOnSave
    )
}
#[test]
fn dropdown_transitions() {
    assert_eq!(hover_switch(None, Some(1)), None);
    assert_eq!(hover_switch(Some(1), None), None);
    assert_eq!(hover_switch(Some(1), Some(1)), None);
    assert_eq!(hover_switch(Some(1), Some(0)), Some(0));
    for a in [
        Save,
        Open,
        Folder,
        SaveAs,
        SaveVersion,
        VersionHistory,
        Settings,
        Quit,
        Undo,
        Redo,
        PasteImage,
        SmartIndent,
        Bold,
        Italic,
        TextColor,
        Compile,
        DraftRun,
        CleanAuxRebuild,
        CleanBuild,
        SetMain,
        ClearMain,
        Git,
        Ai,
        GettingStarted,
        SnippetRef,
        KeyRef,
        PdfRef,
        Guide,
        About,
        Snippets,
        Dictionary,
        Keybinds,
        Themes,
        Recipes,
    ] {
        assert!(closes(a));
    }
    for a in [
        AutoSave,
        SpellCheck,
        GrammarCheck,
        SetVim(true),
        SetVim(false),
        ToggleMenu,
        MenuMode("hover"),
        AlwaysOnTop,
        Status(None),
        LineNumbers,
        ToggleRelative,
        Wrap,
        TogglePdf,
        Tree,
        Problems,
        LiveStrip,
        TogglePreview,
        CompileOnSave,
    ] {
        assert!(!closes(a));
    }
    assert!(!tool_closes(ToolAction::Completion) && !tool_closes(ToolAction::Context));
    assert!(tool_closes(ToolAction::Sync) && tool_closes(ToolAction::CollaborationSettings));
}
