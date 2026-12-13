use crate::{
    config,
    editor::keymap::{Action, matches_chord},
};
use notify::Watcher;
use std::{collections::HashMap, fs, io, path::PathBuf, sync::mpsc};
pub const TEMPLATE: &str = r#"# Join modifiers and a key with plus signs. Save to reload shortcuts.
# Use an empty string to disable a shortcut.

[ui]
# F4, F11 and F12 are unbound. F5 switches actions in Fast Mode.
toggle_menu = "F10"
open_snippets = "F2"
open_keybinds = "F1"
open_settings = "Ctrl+,"
toggle_pdf = "Ctrl+\\ | F8"
toggle_problems = "Ctrl+Shift+M | F7"
toggle_project_tree = "Ctrl+Shift+E | F9"
quick_open = "Ctrl+P"
compile = "Ctrl+Enter | F5"
draft_run = "F6"
toggle_render = "F5"
save = "Ctrl+S"
save_as = "Ctrl+Shift+S"
open_file = "Ctrl+O"
open_folder = "Ctrl+Alt+O"
toggle_preview = "Ctrl+Shift+P"
close_buffer = "Ctrl+W"

[editor]
bold = "Ctrl+B"
italic = "Ctrl+I"
textcolor = "Ctrl+Shift+C"
toggle_comment = "Ctrl+/"
smart_indent = "Ctrl+Shift+I"
paste_image = "Ctrl+Alt+V"
toggle_fold = "Ctrl+Alt+["
fold_all = "Ctrl+Shift+["
unfold_all = "Ctrl+Shift+]"
find = "Ctrl+F"
undo = "Ctrl+Z"
redo = "Ctrl+Y"
move_up = "Alt+Up"
move_down = "Alt+Down"

[pdf_viewer]
previous_page = "Left | PageUp"
scroll_up = "K"
next_page = "Right | PageDown"
scroll_down = "J"
first_page = "gg"
last_page = "Shift+G"
zoom_in = "Plus | Equals"
zoom_out = "Minus"
fit_width = "F"
fit_page = "H"
reset_zoom = "R"
toggle_recolor = "I"
toggle_mode = "M"
cheatsheet = "F3 | ?"
zoom_wheel = "Ctrl+Wheel"
"#;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfAction {
    Previous,
    Next,
    ScrollUp,
    ScrollDown,
    First,
    Last,
    ZoomIn,
    ZoomOut,
    Width,
    Page,
    Reset,
    Recolor,
    Mode,
    Help,
    Wheel,
}
impl PdfAction {
    pub fn label(self, s: &crate::i18n::Strings) -> &str {
        match self {
            Self::ScrollUp => &s.pdf_scroll_up,
            Self::ScrollDown => &s.pdf_scroll_down,
            Self::Previous => &s.pdf_previous,
            Self::Next => &s.pdf_next,
            Self::First => &s.pdf_first,
            Self::Last => &s.pdf_last,
            Self::ZoomIn => &s.zoom_in,
            Self::ZoomOut => &s.zoom_out,
            Self::Width => &s.fit_width,
            Self::Page => &s.fit_page,
            Self::Reset => &s.reset_zoom,
            Self::Recolor => &s.recolor,
            Self::Mode => &s.pdf_switch,
            Self::Help => &s.pdf_ref,
            Self::Wheel => &s.pdf_wheel,
        }
    }
}
const PDF_ACTIONS: &[(PdfAction, &str)] = &[
    (PdfAction::ScrollUp, "scroll_up"),
    (PdfAction::ScrollDown, "scroll_down"),
    (PdfAction::Previous, "previous_page"),
    (PdfAction::Next, "next_page"),
    (PdfAction::First, "first_page"),
    (PdfAction::Last, "last_page"),
    (PdfAction::ZoomIn, "zoom_in"),
    (PdfAction::ZoomOut, "zoom_out"),
    (PdfAction::Width, "fit_width"),
    (PdfAction::Page, "fit_page"),
    (PdfAction::Reset, "reset_zoom"),
    (PdfAction::Recolor, "toggle_recolor"),
    (PdfAction::Mode, "toggle_mode"),
    (PdfAction::Help, "cheatsheet"),
    (PdfAction::Wheel, "zoom_wheel"),
];

const ACTIONS: &[(&str, &str, Action)] = &[
    ("ui", "toggle_menu", Action::ToggleMenu),
    ("ui", "open_snippets", Action::SnippetRef),
    ("ui", "open_keybinds", Action::KeyRef),
    ("ui", "open_settings", Action::Settings),
    ("ui", "toggle_pdf", Action::TogglePdf),
    ("ui", "toggle_problems", Action::Problems),
    ("ui", "toggle_project_tree", Action::Tree),
    ("ui", "quick_open", Action::Quick),
    ("ui", "compile", Action::Compile),
    ("ui", "draft_run", Action::DraftRun),
    ("ui", "toggle_render", Action::ToggleRender),
    ("ui", "save", Action::Save),
    ("ui", "save_as", Action::SaveAs),
    ("ui", "open_file", Action::Open),
    ("ui", "open_folder", Action::Folder),
    ("ui", "toggle_preview", Action::TogglePreview),
    ("ui", "close_buffer", Action::CloseBuffer),
    ("editor", "bold", Action::Bold),
    ("editor", "italic", Action::Italic),
    ("editor", "textcolor", Action::TextColor),
    ("editor", "toggle_comment", Action::Comment),
    ("editor", "smart_indent", Action::SmartIndent),
    ("editor", "paste_image", Action::PasteImage),
    ("editor", "toggle_fold", Action::ToggleFold),
    ("editor", "fold_all", Action::FoldAll),
    ("editor", "unfold_all", Action::UnfoldAll),
    ("editor", "find", Action::Find),
    ("editor", "undo", Action::Undo),
    ("editor", "redo", Action::Redo),
    ("editor", "move_up", Action::MoveUp),
    ("editor", "move_down", Action::MoveDown),
];
pub fn path() -> PathBuf {
    config::config_dir().join("keybinds.toml")
}
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Tables {
    ui: HashMap<String, String>,
    editor: HashMap<String, String>,
    pdf_viewer: HashMap<String, String>,
}
pub struct Bindings {
    pdf: HashMap<String, String>,
    entries: Vec<(Action, String)>,
}
impl Bindings {
    pub fn parse(text: &str) -> io::Result<Self> {
        let custom: Tables = toml::from_str(text).map_err(io::Error::other)?;
        let mut defaults: Tables = toml::from_str(TEMPLATE).unwrap();
        defaults.ui.extend(custom.ui);
        defaults.editor.extend(custom.editor);
        defaults.pdf_viewer.extend(custom.pdf_viewer);
        Ok(Self {
            pdf: defaults.pdf_viewer,
            entries: ACTIONS
                .iter()
                .map(|&(group, key, action)| {
                    let table = if group == "ui" {
                        &defaults.ui
                    } else {
                        &defaults.editor
                    };
                    (action, table[key].clone())
                })
                .collect(),
        })
    }
    pub fn pdf_chords(&self, action: PdfAction) -> &str {
        PDF_ACTIONS
            .iter()
            .find(|(a, _)| *a == action)
            .map_or("", |(_, key)| self.pdf[*key].as_str())
    }
    pub fn pdf_shortcut(
        &self,
        event: &egui::Event,
        focused: bool,
        sequence: &mut Option<f64>,
        now: f64,
    ) -> Option<PdfAction> {
        use egui::{Event, Key};
        let Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat,
            ..
        } = event
        else {
            return None;
        };
        let previous = sequence.take();
        for &(action, name) in PDF_ACTIONS {
            if action == PdfAction::Wheel
                || (*repeat
                    && !matches!(
                        action,
                        PdfAction::ScrollUp
                            | PdfAction::ScrollDown
                            | PdfAction::Next
                            | PdfAction::Previous
                            | PdfAction::ZoomIn
                            | PdfAction::ZoomOut
                    ))
            {
                continue;
            }
            for chord in self.pdf[name].split('|').map(str::trim) {
                if !focused && (action != PdfAction::Help || chord == "?" || chord == "gg") {
                    continue;
                }
                if chord == "gg" && matches_chord("G", *key, *modifiers) {
                    if previous.is_some_and(|t| now - t < 0.75) {
                        return Some(action);
                    }
                    *sequence = Some(now);
                    return None;
                }
                let symbol = match chord {
                    "?" => {
                        matches!(key, Key::Questionmark) || (*key == Key::Slash && modifiers.shift)
                    }
                    "Plus" | "+" => *key == Key::Plus || (*key == Key::Equals && modifiers.shift),
                    _ => false,
                };
                if matches_chord(chord, *key, *modifiers)
                    || symbol && !modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd
                {
                    return Some(action);
                }
            }
        }
        None
    }
    pub fn zoom_wheel(&self, modifiers: egui::Modifiers) -> bool {
        self.pdf_chords(PdfAction::Wheel).split('|').any(|chord| {
            let mut parts = chord.rsplit('+').map(str::trim);
            parts
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("wheel"))
                && crate::editor::keymap::matches_modifiers(parts, modifiers)
        })
    }
    pub fn chord(&self, action: Action) -> &str {
        if action == Action::PdfRef {
            return self
                .pdf_chords(PdfAction::Help)
                .split('|')
                .next()
                .unwrap_or("")
                .trim();
        }
        self.entries
            .iter()
            .find(|e| e.0 == action)
            .map_or("", |e| &e.1)
    }
    fn enabled(action: Action, part: &str, fast: bool) -> bool {
        if fast {
            !matches!(part, "F6" | "F7" | "F8") && (part != "F5" || action == Action::ToggleRender)
        } else {
            action != Action::ToggleRender
        }
    }
    pub fn active_chord(&self, action: Action, fast: bool) -> String {
        self.chord(action)
            .split('|')
            .map(str::trim)
            .filter(|part| Self::enabled(action, part, fast))
            .collect::<Vec<_>>()
            .join(" | ")
    }
    pub fn shortcut(&self, event: &egui::Event, vim_normal: bool) -> Option<Action> {
        self.mode_shortcut(event, vim_normal, false)
    }
    pub fn mode_shortcut(
        &self,
        event: &egui::Event,
        vim_normal: bool,
        fast: bool,
    ) -> Option<Action> {
        let egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            repeat: false,
            ..
        } = event
        else {
            return None;
        };
        if vim_normal
            && !modifiers.ctrl
            && !modifiers.alt
            && key.symbol_or_name().chars().count() == 1
        {
            return None;
        }
        let key = match key {
            egui::Key::OpenCurlyBracket => egui::Key::OpenBracket,
            egui::Key::CloseCurlyBracket => egui::Key::CloseBracket,
            _ => *key,
        };
        self.entries.iter().find_map(|(a, chord)| {
            chord
                .split('|')
                .any(|part| {
                    Self::enabled(*a, part.trim(), fast)
                        && matches_chord(part.trim(), key, *modifiers)
                })
                .then_some(*a)
        })
    }
}
fn upgrade(existing: &str) -> io::Result<String> {
    let mut doc = existing
        .parse::<toml_edit::DocumentMut>()
        .map_err(io::Error::other)?;
    let defaults = TEMPLATE.parse::<toml_edit::DocumentMut>().unwrap();
    if !doc.contains_key("pdf_viewer") {
        doc["pdf_viewer"] = defaults["pdf_viewer"].clone();
    }
    if let Some(table) = doc["pdf_viewer"].as_table_like_mut() {
        for (page, scroll, key) in [
            ("previous_page", "scroll_up", "K"),
            ("next_page", "scroll_down", "J"),
        ] {
            if !table.contains_key(scroll) {
                let default = defaults["pdf_viewer"][page].as_str().unwrap();
                let old = format!("{default} | {key}");
                let existing = table.get(page).and_then(|v| v.as_str());
                let migrate = existing == Some(old.as_str());
                let enabled = migrate || existing.is_none();
                if migrate {
                    table.insert(page, toml_edit::value(default));
                }
                table.insert(scroll, toml_edit::value(if enabled { key } else { "" }));
            }
        }
    }
    if !doc.contains_key("ui") {
        doc["ui"] = defaults["ui"].clone();
    }
    if let Some(table) = doc["ui"].as_table_like_mut() {
        let migrate = !table.contains_key("draft_run") && !table.contains_key("toggle_render");
        for key in [
            "toggle_pdf",
            "compile",
            "draft_run",
            "toggle_preview",
            "toggle_render",
            "toggle_project_tree",
            "toggle_problems",
        ] {
            let default = defaults["ui"][key].as_str().unwrap();
            let old = default.split_once(" | ").map(|(first, _)| first);
            let previous = match key {
                "toggle_pdf" => r"Ctrl+\ | F4",
                "toggle_problems" => "Ctrl+Shift+M | F11",
                "toggle_preview" => "Ctrl+Shift+P | F7",
                "toggle_render" => "F8",
                _ => default,
            };
            if !table.contains_key(key)
                || previous != default && table.get(key).and_then(|v| v.as_str()) == Some(previous)
                || migrate && old.is_some() && table.get(key).and_then(|v| v.as_str()) == old
            {
                table.insert(key, toml_edit::value(default));
            }
        }
    }
    let updated = doc.to_string();
    Ok(updated)
}
pub fn initialize() -> io::Result<()> {
    if path().exists() {
        let existing = fs::read_to_string(path())?;
        let updated = upgrade(&existing)?;
        if updated != existing {
            config::write_file(&path(), |file| {
                std::io::Write::write_all(file, updated.as_bytes())
            })?;
        }
        return Ok(());
    }
    let mut template = TEMPLATE.to_string();
    if let Ok(text) = fs::read_to_string(config::config_path())
        && let Ok(table) = text.parse::<toml::Table>()
        && let Some(old) = table.get("keybinds").and_then(|v| v.as_table())
    {
        let mut doc = template.parse::<toml_edit::DocumentMut>().unwrap();
        for &(group, key, _) in ACTIONS {
            let legacy = if key == "open_file" { "open" } else { key };
            if let Some(value) = old.get(legacy).and_then(|v| v.as_str()) {
                if matches!(
                    (key, value),
                    ("toggle_pdf", "Ctrl+P")
                        | ("toggle_menu", "Ctrl+Shift+M")
                        | ("open_snippets", "Ctrl+Shift+S")
                        | ("open_keybinds", "Ctrl+K")
                ) {
                    continue;
                }
                doc[group][key] = toml_edit::value(value);
            }
        }
        template = doc.to_string();
    }
    config::write_file(&path(), |f| {
        std::io::Write::write_all(f, template.as_bytes())
    })
}
pub struct Watch {
    _watch: notify::RecommendedWatcher,
    rx: mpsc::Receiver<()>,
}
impl Watch {
    pub fn new(ctx: egui::Context) -> notify::Result<Self> {
        Self::file(ctx, path())
    }
    pub fn file(ctx: egui::Context, target: PathBuf) -> notify::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let mut watch =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(e) = event
                    && !e.kind.is_access()
                    && e.paths.iter().any(|p| p.file_name() == target.file_name())
                {
                    let _ = tx.send(());
                    ctx.request_repaint();
                }
            })?;
        watch.watch(&config::config_dir(), notify::RecursiveMode::NonRecursive)?;
        Ok(Self { _watch: watch, rx })
    }
    pub fn changed(&self) -> bool {
        self.rx.try_iter().count() > 0
    }
}

#[test]
fn default_chords_and_custom_overrides() {
    use egui::{Event, Key, Modifiers};
    let keys = Bindings::parse(TEMPLATE).unwrap();
    let event = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    for (key, modifiers, action) in [
        (Key::V, Modifiers::CTRL | Modifiers::ALT, Action::PasteImage),
        (
            Key::C,
            Modifiers::CTRL | Modifiers::SHIFT,
            Action::TextColor,
        ),
        (
            Key::OpenBracket,
            Modifiers::CTRL | Modifiers::SHIFT,
            Action::FoldAll,
        ),
        (Key::Backslash, Modifiers::CTRL, Action::TogglePdf),
        (Key::F1, Modifiers::NONE, Action::KeyRef),
        (Key::P, Modifiers::CTRL, Action::Quick),
    ] {
        assert_eq!(keys.shortcut(&event(key, modifiers), false), Some(action));
    }
    let keys = Bindings::parse("[ui]\nsave='Alt+S'\n[editor]\nfind='g'").unwrap();
    assert_eq!(
        keys.shortcut(&event(Key::S, Modifiers::ALT), false),
        Some(Action::Save)
    );
    assert_eq!(keys.shortcut(&event(Key::G, Modifiers::NONE), true), None);
}

#[test]
fn pdf_shortcuts_are_scoped_and_configurable() {
    use egui::{Event, Key, Modifiers};
    let keys = Bindings::parse("[pdf_viewer]\nfit_width='Alt+W'\nzoom_wheel='Alt+Wheel'").unwrap();
    let mut sequence = None;
    let mut press = |key, modifiers, focused| {
        keys.pdf_shortcut(
            &Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
            focused,
            &mut sequence,
            1.,
        )
    };
    assert_eq!(press(Key::J, Modifiers::NONE, false), None);
    assert_eq!(
        press(Key::J, Modifiers::NONE, true),
        Some(PdfAction::ScrollDown)
    );
    assert_eq!(press(Key::F, Modifiers::NONE, true), None);
    assert_eq!(press(Key::W, Modifiers::ALT, true), Some(PdfAction::Width));
    assert_eq!(press(Key::G, Modifiers::NONE, true), None);
    assert_eq!(press(Key::G, Modifiers::NONE, true), Some(PdfAction::First));
    assert_eq!(press(Key::G, Modifiers::SHIFT, true), Some(PdfAction::Last));
    assert!(keys.zoom_wheel(Modifiers::ALT));
    assert!(!keys.zoom_wheel(Modifiers::CTRL));
}

#[test]
fn function_keys_and_alternatives_are_editable() {
    use Action::*;
    use egui::{Event, Key, Modifiers};
    let bindings = Bindings::parse("").unwrap();
    let press = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    for (key, a) in [
        (Key::F1, KeyRef),
        (Key::F2, SnippetRef),
        (Key::F5, Compile),
        (Key::F6, DraftRun),
        (Key::F7, Problems),
        (Key::F8, TogglePdf),
        (Key::F9, Tree),
        (Key::F10, ToggleMenu),
    ] {
        assert_eq!(
            bindings.shortcut(&press(key, Modifiers::NONE), false),
            Some(a)
        );
    }
    assert_eq!(
        bindings.pdf_shortcut(&press(Key::F3, Modifiers::NONE), false, &mut None, 0.),
        Some(PdfAction::Help)
    );
    assert_eq!(
        bindings.shortcut(&press(Key::Enter, Modifiers::CTRL), false),
        Some(Compile)
    );
    assert_eq!(
        bindings.shortcut(&press(Key::F12, Modifiers::NONE), false),
        None
    );
    for key in [Key::F4, Key::F11, Key::F12] {
        assert_eq!(bindings.shortcut(&press(key, Modifiers::NONE), false), None);
    }
    for key in [Key::F4, Key::F6, Key::F7, Key::F8, Key::F11, Key::F12] {
        assert_eq!(
            bindings.mode_shortcut(&press(key, Modifiers::NONE), false, true),
            None
        );
    }
    assert_eq!(
        bindings.mode_shortcut(&press(Key::F5, Modifiers::NONE), false, true),
        Some(ToggleRender)
    );
    let custom = Bindings::parse("[ui]\ncompile='Alt+Enter | F6'\ndraft_run=''").unwrap();
    assert_eq!(
        custom.shortcut(&press(Key::F5, Modifiers::NONE), false),
        None
    );
    assert_eq!(
        custom.shortcut(&press(Key::F6, Modifiers::NONE), false),
        Some(Compile)
    );
}

#[test]
fn upgrades_old_defaults_without_overwriting_custom_shortcuts() {
    let old = "[ui]\ncompile='Ctrl+Enter'\ntoggle_pdf='Alt+Q'\ntoggle_project_tree=''\n[pdf_viewer]\nnext_page='Right | PageDown | J'\n";
    let upgraded = upgrade(old).unwrap();
    let bindings = Bindings::parse(&upgraded).unwrap();
    assert_eq!(bindings.chord(Action::Compile), "Ctrl+Enter | F5");
    assert_eq!(bindings.chord(Action::TogglePdf), "Alt+Q");
    assert_eq!(bindings.chord(Action::Tree), "");
    assert_eq!(bindings.pdf_chords(PdfAction::Next), "Right | PageDown");
    let customized = upgraded.replace("Ctrl+Enter | F5", "Ctrl+Enter");
    assert_eq!(upgrade(&customized).unwrap(), customized);
}
