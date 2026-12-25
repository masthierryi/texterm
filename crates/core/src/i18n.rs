//! Os textos da interface. O inglês fica no código; um arquivo de idioma o substitui.
//!
//! Os textos dos menus e das configurações têm nome (`interface_texts!`). Qualquer
//! outro é a própria chave: escreve-se em inglês e mostra-se com `tr`. Os idiomas de
//! `crates/core/locales` vêm com o programa, e um arquivo de mesmo nome na pasta
//! `locales` da pessoa troca textos avulsos deles.
use std::{
    collections::HashMap,
    fs,
    sync::{LazyLock, RwLock},
};

use crate::files::folders::config_dir;

/// Declara cada texto uma vez: o nome e o inglês de fábrica.
macro_rules! interface_texts {
    ($($name:ident = $english:expr;)*) => {
        #[derive(Clone)]
        pub struct Strings {
            $(pub $name: String,)*
            texts: HashMap<String, String>,
        }

        impl Default for Strings {
            fn default() -> Self {
                Self { $($name: $english.into(),)* texts: HashMap::new() }
            }
        }

        impl Strings {
            const ENGLISH: &[(&str, &str)] = &[$((stringify!($name), $english),)*];

            fn set(&mut self, name: &str, text: String) {
                match name {
                    $(stringify!($name) => self.$name = text,)*
                    _ => {}
                }
            }
        }
    };
}

impl Strings {
    /// `auto` segue o sistema.
    pub fn load(language: &str) -> Self {
        let language = if language == "auto" {
            system_language()
        } else {
            language
        };
        let mut strings = Self::default();
        let directory = config_dir().join("locales");
        write_template(&directory);
        let valid_name = !language.is_empty()
            && language
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        if !valid_name || language == "en" {
            return strings;
        }
        let shipped = SHIPPED
            .iter()
            .find(|l| l.0 == language)
            .map(|l| l.2.to_owned());
        let own = fs::read_to_string(directory.join(format!("{language}.toml"))).ok();
        for text in shipped.into_iter().chain(own) {
            strings.translate(text.parse().unwrap_or_default());
        }
        strings
    }

    /// Faz `tr` responder no idioma destes textos.
    pub fn activate(&self) {
        *TEXTS.write().unwrap() = Box::leak(Box::new(self.texts.clone()));
    }

    fn translate(&mut self, translation: toml::Table) {
        for (name, text) in translation {
            if name == "texts"
                && let toml::Value::Table(texts) = text
            {
                let texts = texts
                    .into_iter()
                    .filter_map(|(english, text)| Some((english, text.as_str()?.to_owned())));
                self.texts.extend(texts);
                continue;
            }
            // Arquivos gravados antes da mudança de nome ainda chamam o programa de
            // termtex.
            if let toml::Value::String(text) = text
                && !text.contains("termtex")
            {
                self.set(&name, text);
            }
        }
    }
}

/// Os idiomas que vêm com o programa: nome do arquivo, nome no próprio idioma, textos.
const SHIPPED: &[(&str, &str, &str)] = &[(
    "pt-BR",
    "Português (BR)",
    include_str!("../locales/pt-BR.toml"),
)];

/// O idioma chamado pelo próprio nome, ou pelo nome do arquivo.
pub fn language_name(language: &str) -> &str {
    if language == "en" {
        return "English";
    }
    let shipped = SHIPPED.iter().find(|l| l.0 == language);
    shipped.map_or(language, |l| l.1)
}

pub fn shipped_languages() -> impl Iterator<Item = &'static str> {
    std::iter::once("en").chain(SHIPPED.iter().map(|l| l.0))
}

/// O idioma do sistema entre os que vêm com o programa, para a primeira vez.
pub fn system_language() -> &'static str {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .or_else(sys_locale)
        .unwrap_or_default();
    let code = locale.get(..2).unwrap_or_default().to_lowercase();
    let mut shipped = shipped_languages();
    shipped
        .find(|l| l.starts_with(&code) && !code.is_empty())
        .unwrap_or("en")
}

#[cfg(windows)]
fn sys_locale() -> Option<String> {
    let mut name = [0u16; 85];
    let length = unsafe {
        windows_sys::Win32::Globalization::GetUserDefaultLocaleName(name.as_mut_ptr(), 85)
    };
    String::from_utf16(name.get(..(length as usize).saturating_sub(1))?).ok()
}
#[cfg(target_os = "macos")]
fn sys_locale() -> Option<String> {
    let defaults = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()?;
    String::from_utf8(defaults.stdout).ok()
}
#[cfg(not(any(windows, target_os = "macos")))]
fn sys_locale() -> Option<String> {
    None
}

type Texts = HashMap<String, String>;
static TEXTS: LazyLock<RwLock<&'static Texts>> =
    LazyLock::new(|| RwLock::new(Box::leak(Box::default())));

/// O texto no idioma em uso, ou ele mesmo se não tem tradução.
pub fn tr(english: &str) -> &str {
    let texts: &'static Texts = *TEXTS.read().unwrap();
    texts.get(english).map_or(english, String::as_str)
}

/// Onde começa a nota de uma linha de ajustes, depois de `# `. Uma opção desligada
/// (`# nome = "" # nota`) tem dois sinais, e a nota vem no último.
fn note_at(line: &str) -> Option<usize> {
    let at = line.rfind(" # ").map(|at| at + 3);
    at.or_else(|| line.starts_with("# ").then_some(2))
}

/// Um arquivo de ajustes novo, com os comentários no idioma em uso.
pub fn tr_comments(text: &str) -> String {
    let translated = |line: &str| {
        let (code, note) = line.split_at(note_at(line).unwrap_or(line.len()));
        format!("{code}{}\n", tr(note))
    };
    text.lines().map(translated).collect()
}

/// As notas sem tradução para o português. Uma linha com `=` é um exemplo.
#[cfg(any(test, feature = "testing"))]
pub fn untranslated_comments(text: &str) -> Vec<&str> {
    let portuguese: toml::Table = SHIPPED[0].2.parse().unwrap();
    let texts = portuguese["texts"].as_table().unwrap();
    let notes = text
        .lines()
        .filter_map(|line| Some(&line[note_at(line)?..]));
    let is_example = |note: &str| note.contains(" = ") || note.starts_with(['[', '-']);
    notes
        .filter(|note| !is_example(note) && !texts.contains_key(*note))
        .collect()
}

/// O `tr` das mensagens montadas com valores: `Could not read a.tex` é traduzida pela
/// entrada `Could not read {}`.
pub fn tr_message(english: &str) -> String {
    let texts: &'static Texts = *TEXTS.read().unwrap();
    translate_message(texts, english)
}

fn translate_message(texts: &Texts, english: &str) -> String {
    if let Some(text) = texts.get(english) {
        return text.clone();
    }
    let values = |pattern: &str| -> Option<Vec<String>> {
        let mut parts = pattern.split("{}");
        let mut rest = english.strip_prefix(parts.next()?)?;
        let mut values = Vec::new();
        for part in parts {
            let end = if part.is_empty() {
                rest.len()
            } else {
                rest.find(part)?
            };
            values.push(rest[..end].to_owned());
            rest = &rest[end + part.len()..];
        }
        (rest.is_empty() && !values.is_empty()).then_some(values)
    };
    let found = texts
        .iter()
        .filter(|(pattern, _)| pattern.contains("{}"))
        .filter_map(|(pattern, text)| Some((pattern.len(), text, values(pattern)?)))
        .max_by_key(|(length, _, _)| *length);
    let Some((_, text, values)) = found else {
        return english.to_owned();
    };
    let mut values = values.into_iter();
    let mut parts = text.split("{}");
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        result += &values.next().unwrap_or_default();
        result += part;
    }
    result
}

/// Mantém em dia uma lista dos textos em inglês, para quem traduz copiar.
fn write_template(directory: &std::path::Path) {
    let english: toml::Table = Strings::ENGLISH
        .iter()
        .map(|&(name, text)| (name.to_owned(), text.into()))
        .collect();
    let path = directory.join(TEMPLATE_NAME).with_extension("toml");
    let text =
        format!("# Copy to <language>.toml and translate. This file is regenerated.\n{english}");
    if fs::read_to_string(&path).is_ok_and(|current| current == text) {
        return;
    }
    // É só uma comodidade: o programa funciona sem ela.
    let _ = crate::files::write_data_file(&path, |file| {
        std::io::Write::write_all(file, text.as_bytes())
    });
}

pub const TEMPLATE_NAME: &str = "template";

pub fn message(template: &str, name: &str, value: &str) -> String {
    template.replace(&format!("{{{name}}}"), value)
}

interface_texts! {
    settings_search = "Search settings";
    project_state = "Project state";
    clear_project_state = "[Clear current project state]";
    clear_all_states = "[Clear all saved states]";
    settings_file = "Settings file";
    export_settings = "[Export Settings...]";
    import_settings = "[Import Settings...]";
    cursor_width = "Cursor width (px)";
    vim_block_note = "Applies to Standard mode and Vim Insert mode; Vim Normal and Visual modes keep a block cursor.";
    font_size = "Font size";
    ui_style = "Interface style";
    save_style = "[Save Customization as New Style...]";
    style_name = "Style name";
    style_tui = "TUI";
    style_default_font = "Style default ({font})";
    status_standard = "Standard";
    status_vim = "Vim: {mode}";
    status_normal = "Normal";
    status_insert = "Insert";
    status_visual = "Visual";
    status_replace = "Replace";
    status_command = "Command";
    status_position = "Ln {line}, Col {column}";
    mode_normal = "NORMAL";
    mode_insert = "INSERT";
    mode_visual = "VISUAL";
    mode_replace = "REPLACE";
    mode_command = "COMMAND";
    mode_standard = "STD";
    global_appearance = "Global Window & Typography";
    style_options = "Active Style Options";
    export_style_spec = "[Export Style Spec for AI]";
    style_spec_saved = "Style guide written to {path}";
    padding_border = "Padding border";
    pin_window_controls = "Always show window controls";
    match_style = "Match active style";
    icon_style_label = "Icon style";
    icons_vector = "Vector glyphs";
    icons_ascii = "Terminal badges";
    icons_symbols = "Symbols";
    icon_markdown = "M";
    icon_typst = "t";
    icon_text = "\u{2261}";
    icon_config = "\u{2254}";
    icon_code = "\u{03bb}";
    icon_archive = "\u{25a4}";
    icon_vector = "\u{25c7}";
    badge_folder_open = "[-]";
    badge_folder_closed = "[+]";
    badge_tex = "tex";
    badge_package = "sty";
    badge_bib = "bib";
    badge_pdf = "pdf";
    badge_image = "img";
    badge_vector = "svg";
    badge_markdown = "md";
    badge_typst = "typ";
    badge_text = "txt";
    badge_config = "cfg";
    badge_code = "src";
    badge_archive = "zip";
    badge_build = "obj";
    badge_other = "---";
    sidebar_width = "Sidebar width";
    panel_elevation = "Panel elevation";
    tool_minimal = "Minimal";
    window_card_title = "Window";
    window_backdrop = "Window backdrop";
    backdrop_noise = "Backdrop grain";
    tabs_card = "Tabs";
    equal_width_ch = "Equal width (ch)";
    per_project_images = "These clipboard image settings are saved per project while a folder is open.";
    appearance_tab = "Appearance";
    compile_tab = "Compilation";
    toggle_tabs = "Toggle Tabs";
    cheatsheets = "Cheatsheets";
    state_cleared = "Saved project state cleared";
    snippets_tab = "Snippets";
    keybindings_tab = "Keybindings";
    interface_pdf_tab = "Interface & PDF";
    recovery_title = "Unsaved work was found after an interrupted session.";
    restore_unsaved = "Restore Unsaved Buffers";
    discard_recovery = "Discard";
    recovery_error = "Could not update recovery snapshots. {error}";
    module_disabled = "This part of the program is asleep. Turn it on in Settings, under Modules.";
    tex_distribution = "TeX distribution";
    tex_auto = "Auto";
    tex_miktex = "MiKTeX";
    tex_live = "TeX Live";
    tex_custom = "Custom";
    tex_bin = "TeX binary directory";
    tex_bin_missing = "Choose a valid custom TeX binary directory in Settings.";
    run_recipe = "Run a recipe";
    installed_packages = "[texterm] Auto-installed MiKTeX packages: {packages}";
    editor_tabs = "Enable editor tabs";
    viewer_tabs = "Enable viewer tabs";
    tree_copy = "Copy";
    tree_paste = "Paste";
    duplicate = "Duplicate";
    tab_sizing = "Tab sizing";
    fit_text = "Fit text";
    equal_width = "Equal width";
    vim_showcmd = "Vim pending command";
    pdf_ascii = "[P]";
    invert_colors = "Invert Colors";
    path_exists = "File or Folder Already Exists";
    hide_build_files = "Hide Build/Temp Files";
    image_default_dir = "Image folder";
    image_placement = "Figure placement";
    image_default_width = "Image width factor";
    image_include_caption = "Include caption";
    image_include_label = "Include label";
    finish_image = "Press Tab to save the image or Esc to cancel before saving the document.";
    figure_caption = "Caption";
    fast_comment_opacity = "Fast Mode comment opacity";
    pdf_selection_color = "Selection highlight";
    set_main = "Set as main document";
    clear_main = "Clear the chosen main document";
    next_column = "─── next column ───";
    page_break = "─── page break ───";
    adjacent_column = "─── next column (adjacent minipage) ───";
    mini_header = "[minipage • {width}]";
    multi_header = "┌── multicols ({count} columns) ──";
    multi_end = "└── end multicols ──";
    multi_break = "─── column break (col {column}/{count}) ───";
    table_name = "Table";
    figure_name = "Figure";
    algorithm_name = "Algorithm";
    numbered_caption = "{name} {number}: {caption}";
    numbered_name = "{name} {number}";
    block_assumption = "Assumption";
    block_hypothesis = "Hypothesis";
    block_notation = "Notation";
    block_example = "Example";
    block_claim = "Claim";
    block_problem = "Problem";
    block_solution = "Solution";
    references_header = "§ References";
    bib_entry = "[{number}] {author} — {title} ({year})";
    footnote_badge = "[fn {number}]";
    todo_badge = "[TODO]";
    eq_short = "eq.";
    eq_upper = "Eq.";
    fig_short = "fig.";
    fig_upper = "Fig.";
    sec_short = "sec.";
    sec_upper = "Section";
    alg_short = "alg.";
    ref_separator = ", ";
    pdf_fit_width = "Fit to Width (F)";
    pdf_fit_page = "Fit to Page (H)";
    pdf_reset_zoom = "Reset Zoom (R)";
    pdf_match_menu = "Toggle Recolor";
    pdf_copy = "Copy";
    pdf_mode_menu = "Single / Continuous Mode";
    algo_state = "State";
    algo_return = "Return";
    algo_require = "Require";
    algo_ensure = "Ensure";
    algo_function = "Function";
    algo_endfunction = "End function";
    algo_if = "If";
    algo_elsif = "Else if";
    algo_else = "Else";
    algo_endif = "End if";
    algo_for = "For";
    algo_endfor = "End for";
    algo_while = "While";
    algo_endwhile = "End while";
    algo_repeat = "Repeat";
    algo_until = "Until";
    algo_procedure = "Procedure";
    algo_endprocedure = "End procedure";
    algo_forall = "For all";
    standard_editor = "Standard";
    vim_editor = "Vim";
    document_marker = "●";
    folding_options = "Code folding";
    fold_listings = "Code listings";
    fold_tikz = "TikZ diagrams";
    fold_math = "Display equations";
    fold_figures = "Figures and tables";
    caret_settings = "Text cursor";
    cursor_blink = "Blink";
    cursor_color = "Cursor color";
    alignment_left = "Left";
    alignment_center = "Centered";
    equation_alignment = "Equations";
    title_alignment = "Title";
    author_alignment = "Author";
    date_alignment = "Date";
    caption_alignment = "Captions";
    compiler_mode = "Compiler Mode";
    follow_theme = "Follow theme";
    pdf_strip = "Status bar color";
    fold_part = "Part";
    fold_chapter = "Chapter";
    fold_section = "Section";
    fold_subsection = "Subsection";
    fold_subsubsection = "Subsubsection";
    fold_subsubsubsection = "Subsubsubsection";
    fold_subsubsubsubsection = "Subsubsubsubsection";
    fold_comments = "Comment blocks";
    delete_images = "Discarding changes will delete {count} unsaved clipboard image(s).";
    tool_style = "Toolbar buttons";
    tool_ascii = "ASCII";
    rounding = "Corner radius";
    file_symbol = "[+f]";
    folder_symbol = "[+d]";
    reveal_symbol = "[↗]";
    run_ascii = "[>]";
    draft_ascii = "[D]";
    render_ascii = "[R]";
    previous_buffer = "Previous buffer";
    next_buffer = "Next buffer";
    pdf_viewer_tab = "PDF viewer";
    latex_mode = "Mode";
    snippet_text = "Text";
    snippet_any = "Any context";
    snippet_both = "Text and math";
    snippet_math = "Math";
    ascii_counts = "[x {errors}  ! {warnings}]";
    integrations = "Integrations";
    ai_assistant = "AI Assistant";
    ai_inline = "Enable Inline Completion";
    ai_context = "Include active file context (±60 lines around cursor)";
    ai_url = "Base URL";
    ai_model = "Model";
    ai_api_key = "API key";
    ai_reveal = "Show API key";
    ai_mask = "Hide API key";
    ai_env = "Leave blank to use the provider’s environment variable. A saved key is stored in plain text in settings.";
    ai_openai = "OpenAI";
    ai_gemini = "Gemini";
    ai_router = "OpenRouter";
    ai_local = "Local Ollama";
    ai_chat = "Chat {id}";
    ai_clear = "Clear History";
    ai_send = "Send";
    ai_insert = "Insert at Cursor";
    ai_prompt = "Ask a question or attach @filename";
    ai_disabled = "Enable AI Assistant in Settings → Integrations to send messages.";
    ai_pending = "Waiting for a response…";
    ai_tokens = "about {n} tokens";
    ai_truncated = "@{file} truncated to 4,000 characters.";
    ai_file_error = "Cannot attach @{file}. Choose a readable text file within the active project.";
    ai_storage_error = "Could not read or save chat history.";
    ai_connection_error = "Cannot reach the AI provider. Check the base URL and connection.";
    ai_status_error = "AI request failed (HTTP {status}). Check the model, API key and provider limits.";
    ai_response_error = "The AI provider returned no usable text.";
    ai_no_key = "Set an API key for this provider in Settings → Integrations.";
    ai_trigger = "Request inline completion";
    ai_accept = "Accept inline completion";
    git_title = "Git Panel";
    ai_new = "New chat";
    ai_busy_error = "AI worker stopped unexpectedly.";
    git_badge = "[{branch} *{n} ↑{ahead}]";
    git_staged = "Staged Changes";
    git_changes = "Changes";
    git_stage = "Stage All";
    git_unstage = "Unstage All";
    git_commit = "Commit ({n})";
    git_push = "Push ↑{n}";
    git_pull = "Pull";
    git_restore = "Restore to Buffer";
    git_diff = "Diff";
    git_snapshot = "Snapshot";
    git_none = "Open a project inside a Git repository to use source control.";
    git_busy = "Running Git…";
    git_error = "Git could not complete the operation.";
    git_missing = "Could not start Git. Check that Git is installed and on PATH.";
    git_unreadable = "This snapshot is binary or cannot be read as UTF-8.";
    git_file = "[{code}] {path}";
    git_deleted = "This revision deletes the file.";
    git_clean = "No changes";
    git_no_history = "No commits yet";
    git_detached = "Detached HEAD";
    git_stage_file = "Stage file";
    git_unstage_file = "Unstage file";
    git_auth_error = "Git authentication failed. Check your credentials and remote access.";
    git_remote_error = "Git could not reach the remote. Check the remote configuration and network connection.";
    git_upstream_error = "This branch has no upstream. Configure its tracking branch before pushing or pulling.";
    git_conflict_error = "Resolve conflicting changes before continuing.";
    git_identity_error = "Set your Git user name and email before committing.";
    git_push_error = "The remote rejected the push. Review incoming changes and branch permissions.";
    git_lock_error = "Git could not lock the index. Check for another Git operation in progress.";
    git_action_error = "Git {action} failed. Check the repository state and file permissions.";
    ai_privacy = "With active context off, inline completion runs only when requested. A manual request sends the nearby lines and package declarations.";
    ai_refresh = "Refresh the list of models";
    ai_quota = "Quota ↗";
    ai_free = "[Free] ({n} req)";
    ai_daily = "({n} req · {tokens} tok today)";
    ai_left = "({remaining}/{limit} req left · {tokens} tok)";
    ai_loading = "Loading models…";
    ai_custom = "Custom model";
    ai_offline = "Model list unavailable. Enter a model ID.";
    key_alternative = "/";
    window_card = "Window & Layout";
    borderless_card = "Borderless Window";
    function_card = "Function Keys";
    panel_card = "Panels & Cheatsheets";
    mode_card = "Editing & Preview Modes";
    quick_card = "Quick Start & PDF";
    zoom_card = "PDF Navigation & Zoom";
    sync_card = "PDF selection and jumps (SyncTeX)";
    hover_top = "Hover Top Edge";
    show_top = "Reveal the menu bar";
    edit_switch = "Click to switch between Vim (Normal, Insert, Visual) and Standard editing";
    preview_switch = "Click to switch between PDF compilation and in-place live preview";
    snippet_jump = "Expand a snippet or jump to the next field. Visual selections fill ${VISUAL}.";
    pan_drag = "Right-Drag";
    click_right = "Right-Click";
    pdf_pan = "Pan the page";
    quick_actions = "Open quick actions";
    scroll_key = "Scroll";
    scroll_pages = "Navigate pages";
    select_drag = "Left-Drag";
    select_pdf = "Highlight PDF text";
    copy_keys = "Ctrl+C";
    copy_pdf_text = "Copy selected PDF text";
    double_click = "Double-Click";
    sync_word = "Jump to the same word in the PDF or in the text";
    topbar_label = "Topbar";
    short_keys = "Keybindings";
    short_pdf = "Interface & PDF";
    short_snippets = "Snippets";
    build_or_render = "Full Run / Toggle Render";
    reveal_file = "Reveal in File Explorer";
    main_badge = "\u{2605}";
    folder_open = "\u{25be}";
    folder_closed = "\u{25b8}";
    icon_build = "\u{2699}";
    icon_tex = "T";
    icon_bib = "B";
    icon_image = "\u{25a7}";
    icon_pdf = "P";
    icon_style = "{}";
    icon_other = "\u{25a1}";
    step = "Step";
    program = "Program";
    remember = "Remember project state";
    menu_hint = "Show menu hint";
    hint_text = "Press [{menu}] to toggle the menu bar";
    dismiss_hint = "\u{00d7}";
    diagnostics = "Diagnostics";
    output = "Compiler Output";
    automatic = "Auto";
    tab_key = "Tab";
    motion_label = "Move by character or word";
    fold_label = "Fold or unfold sections";
    setup_dist = "Programs";
    dist_body = "LaTeX: install MiKTeX or TeX Live with LuaLaTeX and Biber; Tectonic is an optional standalone alternative. Typst: install it from typst.app/open-source. Markdown: install Pandoc from pandoc.org, plus a program that writes the PDF, which can be Typst or a TeX distribution. texterm looks on PATH and in the usual folders.";
    setup_pdf = "PDF viewer";
    pdf_body = "Set TEXTERM_PDFIUM_PATH to a trusted PDFium library matching the application architecture, place it beside the executable, or install it system-wide. Click the PDF to use viewer shortcuts. See Help → Interface & PDF Cheatsheet. Right-click to open the PDF menu.";
    setup_steps = "Recipe steps";
    step_body = "LaTeX: File → Edit Recipes defines the steps, and the default is chosen in Settings → LaTeX. %DOC% is the main file and %DOC_NO_EXT% is its name without extension. Full Run stops on failure and skips unnecessary passes. Draft Run omits graphics. Typst and Markdown need no recipe: each one has its program, set in Settings → Typst and Markdown.";
    source_code = "Source code: {url}";
    repository = "https://github.com/masthierryi/texterm";
    width_error = "Enter a positive numeric width factor, such as 0.8.";
    example = "Example";
    move_keys = "h|j|k|l|w|b|e";
    fold_keys = "za|zM|zR";
    cmd_lua = "lualatex -interaction=nonstopmode -synctex=1 %DOC%";
    cmd_biber = "biber %DOC_NO_EXT%";
    cmd_tectonic = "tectonic -X compile %DOC%";
    gutter_width = "Line Number Min Width";
    scrollbar = "Editor scrollbar";
    scroll_width = "Scrollbar width";
    themes = "Edit Themes";
    themes_error = "Could not load themes.toml: {error}";
    themes_help = "Copy a [[themes]] block and give it a unique name. Use #RRGGBB or #RRGGBBAA strings for bg, fg, surface, border, muted, line, selection, cursor, accent and syntax colors. Save to reload.";
    preamble_card = "[Preamble • {count} lines]";
    part_prefix = "¶ ";
    section_prefix = "§ ";
    subsection_prefix = "§§ ";
    subsubsection_prefix = "§§§ ";
    block_proposition = "Proposition";
    citation_pill = "[{key}]";
    equation_pill = "({key})";
    subcaption = "({letter}) {caption}";
    ordered_item = "{number}.";
    callout_title = "{kind} ({title})";
    missing_picture = "Image unavailable: {path}";
    bullet = "\u{2022}";
    block_abstract = "Abstract";
    block_theorem = "Theorem";
    block_lemma = "Lemma";
    block_definition = "Definition";
    block_corollary = "Corollary";
    block_remark = "Remark";
    block_proof = "Proof";
    menu_mode = "Menu Bar Mode";
    unfold_all = "Unfold All";
    fold_all = "Fold All";
    fold = "Fold";
    keys_error = "Could not load keybindings: {error}";
    keys_help = "Use [global] for window actions, [format] for formatting (LaTeX, Typst or Markdown, as the file), [editor] for editing shortcuts and [pdf_viewer] for PDF shortcuts. Separate alternatives with a vertical bar. Assign a quoted chord such as save = \"Ctrl+S\". Use Ctrl, Shift or Alt with a key. Save to apply changes.";
    plus_symbol = "+";
    close_symbol = "×";
    max_symbol = "□";
    min_symbol = "−";
    edit_recipes = "Edit Recipes";
    last_used = "Last Used";
    default_recipe = "Default Compile Recipe";
    recipes_error = "Could not load recipes.toml: {error}";
    recipes_help = "Give each recipe its own section, name, and steps. Use optimized or draft in options, or omit options to run every step. Quote arguments containing spaces. %DOC% includes the filename extension and %DOC_NO_EXT% omits it. Save to reload.";
    always_on_top = "Always on Top";
    always_on_top_indicator = "Always on Top indicator";
    pin_indicator_glow = "Contrast glow / shadow";
    pin_indicator_circle = "Circle";
    pin_symbol = "↑";
    toggle_render = "Toggle Render";
    action_tip = "{action} ({shortcut})";
    symbols = "Symbols";
    mac = "Traffic lights";
    dots = "Minimal dots";
    controls = "Window controls";
    discovery = "Window & Discovery";
    behavior = "Editor & Behavior";
    typography = "Typography";
    appearance = "Appearance & Theme";
    compile_mode = "[COMPILE]";
    fast = "[FAST]";
    need_path = "Save the document or open a project first.";
    image_exists = "Image Already Exists";
    new_image_name = "Save as New Name";
    overwrite = "Overwrite";
    image_cleanup_error = "Could not remove an unused image: {error}";
    rename_image = "Rename (Enter)";
    cancel_image = "Cancel (Esc)";
    no_image = "Could not paste the image: {error}";
    unsaved = "Save or close the affected document first.";
    duplicate_file = "This file is already open in another buffer.";
    project_error = "Project operation failed: {error}";
    apply = "Apply";
    name = "Name";
    quick = "Go to Anything";
    finder_hint = "Files, commands, sections and labels";
    finder_filters = "> commands   # sections   @ labels   : line";
    finder_empty = "Nothing found.";
    delete_confirm = "Move {path} to the project’s .texterm-trash folder?";
    delete = "Delete";
    rename = "Rename";
    new_folder = "New Folder";
    new_file = "New File";
    collapsed = "+";
    expanded = "−";
    folded = "[... {count} lines folded]";
    about_body = "A minimalist editor for LaTeX, Typst and Markdown.\nWrite, compile, and preview PDFs in one window.";
    about = "About texterm";
    guide = "Compilers and installation";
    key_ref = "Keybindings Cheatsheet";
    snippet_ref = "Snippets Cheatsheet";
    help_menu = "Help";
    compiler_menu = "Compiler";
    project = "Project";
    tree = "Project Tree";
    wrap = "Word Wrap";
    show_column_guide = "Show Column Guide";
    column_guide_position = "Guide Column";
    column_guide_width = "Guide Width (px)";
    vim_choice = "Editor Mode: Vim";
    normal_choice = "Editor Mode: Normal";
    image = "Paste Image from Clipboard";
    redo = "Redo";
    undo = "Undo";
    edit_keys = "Edit Keybindings";
    edit_snippets = "Edit Snippets";
    auto_prune_build_cache = "Auto-prune build cache (50 days / 600 MB)";
    draft_show_images = "Show images";
    draft_show_tikz = "Show TikZ figures";
    draft_show_tables = "Show tables";
    draft_show_listings = "Show code listings";
    draft_resolve_references = "Resolve references and citations";
    draft_options = "Draft Run (F6) Options";
    cache_options = "Build Cache & Optimizations";
    cache_badge = "[?]";
    cache_info = "texterm keeps what compilers leave behind (auxiliary files, .fmt preambles, TikZ PDFs and versions of the PDF) in texterm/build under your user cache directory, so your project folder stays clean.";
    clear_caches = "Clear All Build Caches";
    cache_usage = "Total build cache";
    cache_unit = "MB";
    cache_error = "Build cache error";
    precompile_preamble = "Precompile Preamble (.fmt cache)";
    tikz_externalize = "Externalize TikZ (enables shell escape)";
    tikz_active = "[texterm] TikZ externalization active (cache: tikz/)";
    skipped_biber = "[texterm] Skipped biber (bibliography unchanged)";
    missing_pdf = "The compiler produced no PDF.";
    draft_engine = "The selected recipe needs a LaTeX engine for Draft Run.";
    format_ready = "[texterm] Precompiled preamble -> {file}";
    format_unsupported = "The recipe or document has no supported preamble.";
    format_rejected = "This preamble previously failed to load or dump.";
    format_load = "The cached build failed or produced no PDF.";
    format_load_failed = "[texterm] .fmt load failed ({summary}) — see {file}. Falling back to normal compilation.";
    format_log_failed = "[texterm] .fmt load failed ({summary}). Could not save {file} ({error}). Falling back to normal compilation.";
    format_dump = "The engine could not dump this preamble.";
    copy_all = "Copy All";
    copy_log = "Copy Log";
    format_fallback = "[texterm] {reason} Using normal compilation.";
    compile_on_save = "Auto-compile (on save)";
    auto_save = "Auto-Save";
    save_as = "Save As...";
    folder = "Open Folder (Project)";
    clean = "No problems found.";
    warning = "Warning";
    error = "Error";
    compiler_source = "[Compiler]";
    lint = "[Linter]";
    location = "Line:Col";
    source = "Source";
    severity = "Severity";
    problems = "Problems Panel";
    reload_viewer = "Reload / Reset Viewer";
    match_theme = "Match theme";
    match_canvas = "Match canvas";
    pdf_opacity = "Page and canvas background opacity";
    draft_help = "Customize draft content and reference passes in Settings > LaTeX.";
    theme = "Theme";
    editor_font = "Editor font";
    gui_font = "Interface font";
    padding = "Padding";
    border = "Border width";
    status = "Status Bar";
    relative = "Relative Line Numbers";
    bottom = "Bottom shortcut hint";
    language = "Language";
    background = "Background";
    foreground = "Foreground";
    accent = "Accent";
    reset = "Reset";
    indent = "Indent width";
    compiler = "Compiler Command";
    args = "Compiler Arguments";
    general = "General";
    editor_tab = "Editor";
    images = "Paste image from clipboard";
    render = "Render";
    window_move_keys = "Alt+Left-Drag";
    window_resize_keys = "Alt+Right-Drag";
    window_move_action = "Move window";
    window_resize_action = "Resize window";
    pdf_ref = "Interface & PDF Cheatsheet";
    pdf_layout = "Page layout";
    pdf_single = "Single";
    pdf_continuous = "Continuous";
    pdf_border = "Show page border";
    pdf_match = "Match page background";
    canvas = "Canvas";
    pdf_colors = "Page colors";
    recolor = "Recolor PDF";
    pdf_scroll_up = "Scroll up / previous page";
    pdf_scroll_down = "Scroll down / next page";
    pdf_previous = "Previous page";
    pdf_next = "Next page";
    pdf_first = "First page";
    pdf_last = "Last page";
    zoom_in = "Zoom in";
    zoom_out = "Zoom out";
    fit_width = "Fit to width";
    fit_page = "Fit to page";
    reset_zoom = "Reset zoom to 100%";
    pdf_switch = "Switch page layout";
    pdf_wheel = "Zoom at pointer";
    pdf_display = "Display";
    menu = "Menu bar";
    mode = "Editor mode";
    hints = "Show hints on startup";
    find = "Find";
    replace = "Replace";
    next_match = "Next";
    replace_all = "Replace all";
    unclosed = "Unclosed {token}";
    orphan = "Unexpected {token}";
    mismatch = "Expected {expected}, found {token}";
    add = "Add";
    remove = "Remove";
    hover = "Hover";
    always = "Always";
    hidden = "Hidden";
    comment = "Line Comment";
    move_up = "Move lines up";
    move_down = "Move lines down";
    app_title = "texterm";
    untitled = "Untitled";
    file_menu = "File";
    edit_menu = "Edit";
    view_menu = "View";
    open = "Open File...";
    save = "Save";
    draft_run = "Draft Run";
    clean_build = "Clear current project cache";
    cache_cleaned = "Build cache cleared.";
    cache_busy = "Wait for the current build to finish before clearing the cache.";
    step_skipped = "Skipped unnecessary pass";
    workflow_help = "Turn off Fast Mode to use Compile Mode.";
    compile = "Full Run";
    toggle_pdf = "PDF Viewer";
    toggle_preview = "Fast Mode";
    open_settings = "Settings";
    toggle_menu = "menu bar";
    bold = "Bold";
    italic = "Italic";
    textcolor = "Text Color";
    smart_indent = "Smart Indent";
    quit = "Quit";
    back_to_document = "Back to the document";
    line_numbers = "Line Numbers";
    standard_mode = "[STD]";
    vim_badge = "[VIM]";
    snippet_uncategorized = "Uncategorized";
    snippet_context_comment = "Comment";
    snippet_context_env = "Env: {environment}";
    command_prompt = ":";
    search_prompt = "/";
    position = "{line}:{column}";
    dirty_marker = "●";
    help_button = "[?]";
    snippets_help = concat!(
        "One table for each format: [tex], [typ] and [md]. In each line, \"on\" is what is typed and \"to\" is what appears: ",
        "$1 and $2 are the fields that Tab visits, $0 is the end and ${VISUAL} is the selected text. ",
        "The first lines of the file explain the options.",
    );
    hints_title = "Getting Started";
    pdf_external = "Open PDF in the system viewer";
    pdf_missing = "File not found on disk";
    pdf_error = "Could not display the file: {error}";
    pdf_page = "Page {page} / {pages}";
    close = "Close";
    error_title = "texterm message";
    config_error = "Could not load settings: {error}";
    watch_error = "Could not watch settings: {error}";
    open_error = "Could not open the file: {error}";
    save_error = "Could not save the file: {error}";
    compiler_error = "Could not run the compiler: {error}";
    compiler_failed = "Compilation failed: {error}";
    save_cancelled = "Save the document before compiling.";
    unknown_command = "Unknown Vim command: {command}";
    search_miss = "No match for {query}";
    disk_changed = "File changed on disk";
    disk_conflict_title = "File changed on disk";
    disk_conflict_body = "Another program changed {file} after you opened it. Saving now would erase that version.";
    unsaved_title = "Unsaved changes";
    unsaved_body = "Save changes before continuing?";
    discard = "Discard changes";
    cancel = "Cancel";
    document_file_type = "Documents (LaTeX, Typst, Markdown)";
}

#[test]
fn translations_may_name_the_app_and_unknown_keys_are_ignored() {
    let mut strings = Strings::default();
    let english_cancel = strings.cancel.clone();
    strings.translate(
        r#"
        error_title = "Mensagem do texterm"
        cancel = "termtex antigo"
        removed_long_ago = "texto"
        "#
        .parse()
        .unwrap(),
    );
    assert_eq!(strings.error_title, "Mensagem do texterm");
    assert_eq!(strings.cancel, english_cancel);
}

#[test]
fn messages_with_values_are_translated_by_their_pattern() {
    let texts = Texts::from([
        (
            "Could not read {}: {}".into(),
            "Não foi possível ler {}: {}".into(),
        ),
        ("Saved".into(), "Salvo".into()),
    ]);
    let translate = |text| translate_message(&texts, text);
    assert_eq!(
        translate("Could not read ação 😀.tex: denied"),
        "Não foi possível ler ação 😀.tex: denied"
    );
    assert_eq!(translate("Saved"), "Salvo");
    assert_eq!(translate("Something else"), "Something else");
}

#[test]
fn shipped_languages_are_complete() {
    for (language, _, text) in SHIPPED {
        let table: toml::Table = text.parse().unwrap();
        let same: Vec<&str> = table["same"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n.as_str())
            .collect();
        // Símbolos e abreviações não precisam de tradução.
        let is_word = |text: &str| {
            text.split(|c: char| !c.is_alphabetic())
                .any(|w| w.len() > 3)
        };
        let missing: Vec<_> = Strings::ENGLISH
            .iter()
            .filter(|(name, english)| {
                is_word(english) && !table.contains_key(*name) && !same.contains(name)
            })
            .map(|(name, _)| *name)
            .collect();
        assert!(missing.is_empty(), "{language} lacks {missing:?}");
        for (name, english) in Strings::ENGLISH {
            let values = |text: &str| -> Vec<String> {
                let mut names: Vec<String> = text
                    .split('{')
                    .skip(1)
                    .filter_map(|part| Some(part.split_once('}')?.0.to_owned()))
                    .filter(|name| name.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
                    .collect();
                names.sort();
                names
            };
            let Some(translated) = table.get(*name).and_then(toml::Value::as_str) else {
                continue;
            };
            assert_eq!(values(english), values(translated), "{language}: {name}");
        }
        for name in table
            .keys()
            .filter(|name| *name != "texts" && *name != "same")
        {
            let known = Strings::ENGLISH.iter().any(|(known, _)| known == name);
            assert!(known, "{language} translates {name}, which is gone");
        }
    }
}

/// Quem abre um arquivo de ajustes lê os comentários no idioma da interface.
#[test]
fn settings_files_explain_themselves_in_portuguese() {
    let recipes = crate::recipes::recipe_template(&crate::recipes::recipe_presets());
    for file in [crate::config::template(), recipes, crate::theme::template()] {
        assert_eq!(untranslated_comments(&file), [""; 0]);
        let table = |text: &str| text.parse::<toml::Table>().unwrap();
        assert_eq!(table(&file), table(&tr_comments(&file)));
    }
    assert_eq!(note_at("a = \"#fff\""), None);
    assert_eq!(note_at("# a = \"\" # nota 🙂"), Some(11));
}

#[test]
fn every_translated_call_has_a_portuguese_text() {
    let texts = |file: &str| {
        file.parse::<toml::Table>().unwrap()["texts"]
            .as_table()
            .unwrap()
            .clone()
    };
    let portuguese = texts(SHIPPED[0].2);
    let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")];
    let mut missing = Vec::new();
    while let Some(folder) = folders.pop() {
        for path in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            if path.is_dir() {
                if !matches!(
                    name.as_str(),
                    "target" | "data" | "locales" | "vendor" | ".git"
                ) {
                    folders.push(path);
                }
            } else if name.ends_with(".rs") && name != "i18n.rs" {
                let code = fs::read_to_string(path).unwrap();
                for (at, _) in code.match_indices("tr(\"") {
                    let is_name = |c: char| c.is_alphanumeric() || c == '_';
                    let Some((english, _)) = code[at + 4..].split_once("\")") else {
                        continue;
                    };
                    if !code[..at].ends_with(is_name)
                        && !english.contains('"')
                        && !portuguese.contains_key(english)
                    {
                        missing.push(format!("{name}: {english}"));
                    }
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}
