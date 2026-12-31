//! The menu of the program.
//!
//! The idea: the menu is a table of `Action`; the name, the icon, the shortcut and
//! whether it is available come from the action itself, and what belongs to a sleeping
//! module does not appear. In: the settings and the format of the document. Out: the
//! chosen action.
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
#[derive(Clone)]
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
    Recent(std::path::PathBuf),
}

/// The icon of an action in the menus. The ones that turn something on and off have none:
/// the column belongs to the mark.
pub fn icon_of(action: Action) -> Option<&'static str> {
    Some(match action {
        Open => "file",
        Folder => "folder",
        Action::NewProject | New | TempFile => "plus",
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
        Extract => "new_file",
        Suggest => "chat",
        Suggestions => "list",
        ImportDocument => "download",
        ExportDocument | DrawOutside => "external",
        _ => return None,
    })
}

const OPEN_FIRST: &str = "open_first_menu";

/// The next frame that shows the menu opens its first group.
pub fn open_first(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(OPEN_FIRST.into(), true));
}

fn session_items(running: bool, guest: bool) -> &'static [(&'static str, ToolAction)] {
    use ToolAction::*;
    if guest {
        &[("Session chat", Chat), ("Exit Session", Exit)]
    } else if running {
        &[
            ("Host / Collaboration Settings", CollaborationSettings),
            ("Copy Invite Link", CopyInvite),
            ("Session chat", Chat),
            ("End session", Stop),
        ]
    } else {
        &[
            ("Host / Collaboration Settings", CollaborationSettings),
            ("Join Hosted Project...", Open(Dialog::Join)),
        ]
    }
}

const RECENT: &str = "Recent projects";

/// The line that opens the list of the projects opened last, and the chosen one.
fn recent_projects(ui: &mut Ui) -> Option<std::path::PathBuf> {
    let mut recent = crate::recent::load();
    // The rest is on the welcome page, which has a filter.
    recent.truncate(12);
    if recent.is_empty() {
        return None;
    }
    let line = icon_row(ui, Some("history"), RECENT, "›", None);
    let mut chosen = None;
    egui::containers::menu::SubMenu::new().show(ui, &line, |ui| {
        super::widgets::dropdown_spacing(ui);
        let name = |path: &std::path::Path| {
            let name = path.file_name().unwrap_or(path.as_os_str());
            name.to_string_lossy().into_owned()
        };
        let names: Vec<_> = recent.iter().map(|own| name(&own.path)).collect();
        let width = super::widgets::rows_width(ui, names.iter().map(String::as_str));
        ui.set_width(super::widgets::list_width(ui, width));
        for (own, name) in recent.iter().zip(&names) {
            let hint = crate::privacy::shown(&own.path);
            if row(ui, name, "", None).on_hover_text(hint).clicked() {
                chosen = Some(own.path.clone());
                ui.close();
            }
        }
    });
    chosen
}

/// The most the names of the menus take side by side.
pub fn width(ui: &Ui, s: &Strings) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let names = [
        &s.file_menu,
        &s.edit_menu,
        tr("Insert"),
        &s.view_menu,
        &s.compiler_menu,
        tr("Tools"),
        &s.help_menu,
    ];
    // `MenuBar` has its own padding, not the one of `ui`.
    let mut style = ui.style().as_ref().clone();
    egui::containers::menu::menu_style(&mut style);
    let padding = 2. * style.spacing.button_padding.x + GAP;
    let widths = names.map(|name| {
        let text = ui.painter();
        let text = text.layout_no_wrap(name.to_owned(), font.clone(), egui::Color32::WHITE);
        text.size().x + padding
    });
    widths.iter().sum()
}

/// Between the names of two menus.
const GAP: f32 = 4.;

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
                &[New, TempFile, Open, Folder, Action::NewProject],
                &[Save, SaveAs, AutoSave],
                &[SaveVersion, VersionHistory],
                &[ImportDocument, ExportDocument],
                &[Snippets, Dictionary, Keybinds, Themes, Recipes],
                &[Settings],
                &[Quit],
            ],
        ),
        (
            &s.edit_menu,
            &[
                &[Undo, Redo],
                &[SmartIndent, Extract],
                &[Suggest, Suggestions],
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
                &[PasteImage, DrawOutside],
            ],
        ),
        (
            &s.view_menu,
            &[
                &[ToggleMenu, AlwaysOnTop],
                &[Status(None), LineNumbers, ToggleRelative, Wrap],
                &[TogglePdf, PdfWindow, Tree, Outline, Problems, LiveStrip],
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
    // What sleeps leaves the menu, and a menu that becomes empty leaves the bar.
    let tools = tr("Tools");
    let has = |module| c.has(module);
    let has_tools = has(Module::Git) || has(Module::Ai) || has(Module::Collab) || collab.running();
    let awake = |section: &&[Action]| -> Vec<Action> {
        section
            .iter()
            .copied()
            .filter(|&a| {
                a.is_awake(c.modules)
                    && !(a == ToggleMenu && super::styles::active(c).code())
                    && !(running && a == DraftRun
                        || a == SetMain && !main.0
                        || a == ClearMain && !main.1)
            })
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
    let blocks = super::styles::active(c).blocks();
    let mut draw_menu = |ui: &mut Ui, sections: &[Vec<Action>]| {
        let chord = |a| {
            if running && a == Compile {
                String::new()
            } else {
                keys.active_chord(a, c.inline_preview)
            }
        };
        let (mark, mode, next) = match super::styles::menu_mode(c) {
            "always" => (Some(true), &s.always, "hidden"),
            "hidden" => (Some(false), &s.hidden, "hover"),
            _ => (None, &s.hover, "always"),
        };
        let menu_label = format!("{}: {mode}", s.menu_mode);
        let label = |a: Action| match a {
            ToggleMenu => menu_label.as_str(),
            Compile if running => "■ Stop",
            _ => a.label(s),
        };
        let mut width = 0f32;
        for &a in sections.iter().flatten() {
            width = width.max(row_width(ui, label(a), &chord(a)));
            if a == TogglePreview {
                width = width.max(row_width(ui, &s.compiler_mode, ""));
            }
            if a == Action::NewProject {
                width = width.max(row_width(ui, RECENT, "›"));
            }
        }
        if sections.is_empty() {
            let (git, ai) = (has(Module::Git), has(Module::Ai));
            let collaboration = has(Module::Collab);
            let panel = chord(Git);
            let assistant = chord(Ai);
            let items = session_items(collab.running(), collab.guest())
                .iter()
                .filter(|(_, a)| match a {
                    ToolAction::Open(_) | ToolAction::CollaborationSettings => collaboration,
                    ToolAction::CopyInvite => collab.invite().is_some(),
                    _ => true,
                })
                .cloned();
            use ToolAction::{Completion, Context};
            let context = c.ai_include_active_context;
            let options = [
                ("AI completion", c.ghost_text_enabled, Completion),
                ("Include active context", context, Context),
            ];
            if git {
                width = row_width(ui, "Git Panel", &panel).max(row_width(ui, "Git Sync", ""));
            }
            for (name, _) in items.clone() {
                width = width.max(row_width(ui, name, ""));
            }
            if ai {
                width = width.max(row_width(ui, "AI Assistant", &assistant));
                for (name, ..) in &options {
                    width = width.max(row_width(ui, name, ""));
                }
            }
            ui.set_width(width);
            if git {
                super::widgets::group_name(ui, "Git");
                if icon_row(ui, Some("branch"), "Git Panel", &panel, None).clicked() {
                    chosen = Some(Git);
                }
                if ui
                    .add_enabled_ui(sync_block.is_none(), |ui| row(ui, "Git Sync", "", None))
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
                for (label, action) in items {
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
                if icon_row(ui, Some("ai"), "AI Assistant", &assistant, None).clicked() {
                    chosen = Some(Ai);
                }
                for (label, enabled, action) in options {
                    if row(ui, label, "", Some(Some(enabled))).clicked() {
                        session = Some(action);
                    }
                }
            }
            if chosen.is_some() || session.as_ref().is_some_and(tool_closes) {
                ui.close();
            }
            return;
        }
        ui.set_width(width);
        for (i, section) in sections.iter().enumerate() {
            if i > 0 {
                super::widgets::divider(ui);
            }
            for &a in section {
                if a == ToggleMenu {
                    if row(ui, &menu_label, &chord(a), Some(mark)).clicked() {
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
                    Outline => Some(c.show_outline),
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
                    && row(ui, &s.compiler_mode, "", Some(Some(!c.inline_preview))).clicked()
                    && c.inline_preview
                {
                    chosen = Some(a);
                }
                let icon = match (blocks, a) {
                    (true, Compile) => Some("run"),
                    (true, TogglePreview) => Some("bolt"),
                    (true, Sheet(PageView::Single)) => Some("eye"),
                    (true, Sheet(PageView::Beside)) => Some("book"),
                    (true, CompileOnSave) => Some("switch"),
                    _ => icon_of(a),
                };
                let key = chord(a);
                let item = ui
                    .add_enabled_ui(a.fits(format), |ui| {
                        icon_row(ui, icon, label(a), &key, state.map(Some))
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
                if a == Action::NewProject
                    && let Some(path) = recent_projects(ui)
                {
                    session = Some(ToolAction::Recent(path));
                }
            }
        }
    };
    egui::MenuBar::new()
        .config(
            egui::containers::menu::MenuConfig::default()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        )
        .ui(ui, |ui| {
            // Uses the natural width of the names, and the extra menu fits narrow
            // windows.
            ui.spacing_mut().item_spacing.x = GAP;

            let ids: Vec<_> = groups
                .iter()
                .map(|(title, _)| ui.make_persistent_id(("top_menu", title)))
                .collect();
            let current = ids
                .iter()
                .position(|id| egui::Popup::is_id_open(ui.ctx(), *id));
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

                        let room = (ui.ctx().content_rect().bottom() - button.rect.bottom() - 24.)
                            .max(32.);
                        ui.set_max_height(room);
                        egui::ScrollArea::vertical()
                            .max_height(room)
                            .min_scrolled_height(32.)
                            .show(ui, |ui| draw_menu(ui, &sections));
                    })
                    .is_some();
            }
            let mut empty = ui.available_rect_before_wrap();
            let controls = super::window_controls::room(c, "right");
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
fn layout_regression_short_menu() {
    let keys = Bindings::parse(crate::keybinds::template()).unwrap();
    for id in crate::ui::styles::names() {
        let ctx = egui::Context::default();
        let c = Config {
            ui_style: id.clone(),
            ..Default::default()
        };
        crate::ui::styles::apply(&ctx, &c, super::styles::active(&c).default_ui_font().1);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960., 540.));
        open_first(&ctx);
        let mut last = None;
        let mut reached = false;
        for frame in 0..9 {
            let mut events = vec![egui::Event::PointerMoved(egui::pos2(70., 110.))];
            if frame >= 3 {
                events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Page,
                    delta: egui::vec2(0., -1.),
                    phase: egui::TouchPhase::Move,
                    modifiers: Default::default(),
                });
            }
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    show(
                        ui,
                        &Strings::default(),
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
            let strings = Strings::default();
            reached |= out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==Quit.label(&strings) && s.clip_rect.contains_rect(s.shape.visual_bounding_rect()) && screen.contains_rect(s.shape.visual_bounding_rect())));
            last = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.pos.y > 40. => {
                        Some((t.pos.y + t.galley.size().y).min(s.clip_rect.bottom()))
                    }
                    _ => None,
                })
                .reduce(f32::max);
        }
        assert!(reached, "Last File item unreachable in {id}");
        assert!(last.is_some_and(|y| y < 535.), "{id} {last:?}");
    }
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
            "End session"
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
        tui_menu_bar_mode: "hover".into(),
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
    c.inline_preview = true;
    let fast = frame(vec![], &c).1;
    assert_eq!(click(locate(&fast, "render"), &c).1, Some(ToggleRender));
    c.inline_preview = false;
    let (_, out) = frame(vec![], &c);
    for (word, action) in [
        ("pdf", TogglePdf),
        ("draft", DraftRun),
        ("compile", Compile),
    ] {
        assert_eq!(click(locate(&out, word), &c).1, Some(action));
    }
    click(locate(&out, &s.view_menu), &c);
    for next in ["always", "hidden", "hover"] {
        frame(vec![], &c);
        let ((open, _), out) = frame(vec![], &c);
        assert!(open);
        let (_, action) = click(locate(&out, &s.menu_mode), &c);
        assert!(matches!(action,Some(MenuMode(value)) if value==next));
        super::styles::set_menu_mode(&mut c, next);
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
fn tool_closes(action: &ToolAction) -> bool {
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
        ImportDocument,
        ExportDocument,
        DrawOutside,
        Suggest,
        Suggestions,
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
    assert!(!tool_closes(&ToolAction::Completion) && !tool_closes(&ToolAction::Context));
    assert!(tool_closes(&ToolAction::Sync) && tool_closes(&ToolAction::CollaborationSettings));
}
