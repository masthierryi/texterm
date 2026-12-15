# termtex Project Rules

## Core Engineering & Workflow Rules
- **Identity & Data Paths:** The application name is `termtex`. Store user configuration under `%APPDATA%\termtex` and caches/logs/recovery/chats under `%LOCALAPPDATA%\termtex` (migrating legacy `texterm` directories automatically if `termtex` does not yet exist).
- **Language & Localization:** All Rust identifiers, comments, docstrings, config keys, build/HTTP/Git logs, and UI strings MUST be in English. Route every user-facing UI string through `src/i18n.rs` (`Strings`).
- **Implementation Discipline:** Write changes directly to disk; never leave `todo!()`, placeholder comments, or empty stubs.
- **Validation & Execution:** Validate all edits with `cargo check` (and `cargo test` whenever modifying logic, parsers, config, or compiler pipelines) before finishing. NEVER run `cargo run` or launch the GUI binary from automated agent sessions.
- **Minimal Final Output:** Keep final responses concise: list only created/modified files and build/test status.
- **Frame-Time Performance:** Never perform per-frame disk scans, heavy layout recomputation, or PDF re-rasterization during active splitter drags or window resize loops. Reuse cached state until resizing stops.
- **Startup Lazy-Loading:** Do not initialize disabled heavy subsystems (`ai_enabled`, `git_enabled`, `pdf_viewer_enabled`, `fast_mode_enabled`) on startup; prompt for restart when toggling module availability in Settings.

## UI Architecture, Styles & Component Reuse
- **Shared Widgets First:** Before any UI work, inspect `src/ui/widgets.rs`, `src/ui/styles/`, and related modules in `src/ui/`. Reuse or extend `widgets::tool`, `widgets::tool_text`, `widgets::primary`, `widgets::options_popup`, `widgets::row`, and shared helpers instead of creating one-off widget styles; these helpers delegate their painting to the active `UiStyle`.
- **Decoupled `UiStyle` vs. `Theme`:** Keep `themes/*.toml` strictly for color palettes. Isolate structural widget geometry, panel layout framing, tab shapes, button painters, dropdown/popup frames and rows, modal frames, status bar segments, Settings sections, egui visuals (corner radii, shadows, strokes), and custom SVG icons inside the `UiStyle` trait (`src/ui/styles/`). Each `UiStyle` has full structural freedom over buttons, dropdown popups, status bars, modals, and the Settings layout. Preserve user overrides (fonts, font sizes, `enable_editor_tabs`, `enable_viewer_tabs`, `window_opacity`) independently of the active `UiStyle`.
- **`TUI` style (Neovim-inspired) only:** `1 px` `theme.border` outlined boxes for `widgets::tool` / `widgets::tool_text`, `1 px` box-framed Settings sections and popups with the title embedded in the top border, `0 px` corners, no shadows, bracketed ASCII labels (`[Save]`), `[x]` / `[ ]` toggles, `> Option` full-row selection bars, and a `lualine`-style status bar (solid mode block, `1 px` segment dividers).
- **`Modern GUI` style (VS-Code-inspired):** no outlined boxes. Borderless flat buttons and icons with surface hover highlight, accent-filled primary buttons (`Save`, `Send`, `Confirm`), `4–6 px` radii, elevated shadowed popups with a checkmark on the active item, flat Settings sections separated by thin horizontal dividers, sliding pill toggles, an Activity Bar, and a borderless solid status bar.
- **Folder-Style Transparent Tabs:** Render all tab bars (Editor, PDF Viewer, Problems Panel, Unified Cheatsheets, AI Chat) with `Color32::TRANSPARENT` fill, `corner_radius` applied exclusively to top corners (`nw`, `ne`, with `sw = 0, se = 0`), 1 px borders on left, top, and right only, accent highlight on the active tab's top edge and label, and a continuous horizontal separator line underneath the tab bar. Keep `enable_editor_tabs = false` and `enable_viewer_tabs = false` as defaults, and hide `[Back to .tex]` on the status bar when `enable_editor_tabs == true`.
- **Unified Borders & Safe Geometry:** Use the standard `theme.border` stroke and clamped `border_width` (`0.5..=2.5 px`) for all pane dividers (including the Problems Panel top separator). Keep splitter lines static and visible while idle, hovered, and dragged. Compute inner widget padding dynamically (`base_padding + border_width`) so thick borders never overlap text or adjacent controls. Draw an outer `theme.border` frame around the inner workspace rect whenever `Padding > 0`.
- **Settings & Modal Framing:**
  - `Settings` (`src/ui/settings_modal.rs`): Use a VS-Code-style left vertical category rail (`General`, `Editor`, `Appearance`, `LaTeX & Build`, `PDF Viewer`, `Integrations`), a top real-time search filter, sections drawn by `UiStyle::section` (box frames in `TUI`, flat divided sections in `Modern GUI`), and 2-column grids for dense checkbox groups.
  - Popups (Git modal, Unified Cheatsheets, Getting Started): Center on screen using `theme.bg` and the frame from `UiStyle::modal_frame` (`1 px` `theme.border` box in `TUI`, borderless rounded shadowed surface in `Modern GUI`), open instantaneously (no startup delay or animation), and dismiss on `Esc` or the close button.
- **Windows Glass & Transparency:** Support `Solid`, `Acrylic`, and `Mica` backdrops via Windows DWM APIs (`DWMWA_SYSTEMBACKDROP_TYPE` / `SetWindowCompositionAttribute`), using `window_opacity` as tint strength and rendering optional procedural grain/noise. Sync PDF Viewer canvas opacity and page recolor/alpha (`Match interface opacity`) with `window_opacity`.

## Keybinding Contracts
- `F4`: Quick-toggle tabs (`Toggle Tabs`); when tabs are disabled in Settings, allow overriding `F4` with a predefined fallback action dropdown in `Settings -> Appearance` (overriding `keybinds.toml`).
- `F5` / `Ctrl+Enter`: Full Run (or active recipe selected via the status-bar split-run dropup `[▶ | ▾]`).
- `F6`: Draft Run (respecting granular draft toggles: images, TikZ, tables, `lstlisting`, reference resolution).
- `F7`: Toggle Problems Panel (`LaTeX Diagnostics` and `Compiler Output & Errors`).
- `F8`: Toggle PDF Viewer.
- `F9`: Toggle terminal-style AI Assistant right column (`[Project Tree] | [Editor] | [PDF Viewer] | [AI Chat]`).
- `F10`: Open centered two-column Git Source Control & Version History modal (also opened by clicking the status-bar `[branch *N ↑M]` badge).
- `F11`: Open unified tabbed Cheatsheets modal (`Snippets`, `Keybindings`, `Interface & PDF`).

## LaTeX Build Pipeline & Caching (`src/compiler/runner.rs`)
- **Out-of-Source Build Isolation:** Never leave `.aux`, `.log`, `.bcf`, `.bbl`, `.toc`, `.fls`, `.synctex.gz`, `.fmt`, or `tikz/` artifacts inside the user's project directory. Write all build artifacts to `%LOCALAPPDATA%\termtex\build\<project_hash>\` and copy only `<main>.pdf` back to the project folder.
- **Pre-Compiled Preamble (`.fmt`):**
  - Load formats via `%&preamble_<hash>` on line 1 of `body_<hash>.tex` + `TEXFORMATS` injection (never `-fmt=` CLI paths, which MiKTeX rejects for local cache directories).
  - Delete temporary `preamble_<hash>.tex` immediately after `preamble_<hash>.fmt` compiles successfully.
  - On `.fmt` load failure, copy `<main>.log` to `fmt_load_error.log` and extract `! ...` error lines before falling back to normal compilation.
  - Engine rules: `pdflatex` freezes 100% of the preamble; `lualatex` splits before Lua-VM packages (`fontspec`, `unicode-math`, `polyglossia`, `microtype`, `babel`, `luacode`, `luatexbase`, `pgfplots`, `tikz`); `xelatex` splits before `fontspec`/`polyglossia`.
- **TikZ Externalization & MiKTeX Auto-Install:** Inject `\AddToHook{package/tikz/after}{...}` with `--shell-escape --enable-write18`, caching `*-figureN.pdf` under `<cache_dir>/tikz/`. Pass `--enable-installer` for MiKTeX and log any auto-installed packages explicitly in `Compiler Output`. Support `lualatex`, `pdflatex`, `xelatex`, and dedicated `tectonic` CLI flags (`-X compile ... -o <cache_dir>`).
- **Background Cache Pruning:** When `auto_prune_build_cache == true`, prune `%LOCALAPPDATA%\termtex\build\*` directories older than 50 days or exceeding 600 MB total on a detached startup thread.

## Editor, Fast Mode & Crash Recovery
- **Fast Mode & Live Strip:** Support rendering math, headings, `\tableofcontents`, nested lists, tables, `\fbox`, `\today`, and spacing commands (`\vspace`, `\hspace`, `\vfill`, `\hfill`, `\quad`) with granular per-construct toggles. Display an auto-fitted bottom equation/table preview strip above the status bar whenever the cursor enters a math span or table environment (unless disabled via `View`).
- **Crash Recovery:** Periodically snapshot dirty buffers and install a `std::panic::set_hook` emergency flush to `%LOCALAPPDATA%\termtex\recovery\`, cleaning snapshots on normal save/exit and offering recovery on startup if files remain.

## External Integrations (`src/integrations/`)
- **AI Assistant:** Use synchronous HTTP (`ureq`) on background `std::thread` workers targeting OpenAI-compatible `/chat/completions` and `/models` endpoints (stripping leading `models/` prefixes for Gemini). Enforce `max_history_turns = 6`, optional zero-context mode (`ai_include_active_context = false`), canonical-path-sandboxed `@filename` attachments (`canonical.starts_with(&canonical_root)`), sticky model persistence, per-model daily token tracking (`%LOCALAPPDATA%\termtex\ai_usage.json`), and confirmation dialogs before closing/clearing non-empty chats. Ghost-text copilot (`Alt+\` trigger, `Alt+L` accept) must never intercept `Tab` or `Right Arrow`.
- **Git Integration:** Spawn `git` CLI commands on background threads with `CREATE_NO_WINDOW` (`0x08000000`) on Windows, parse `git status --porcelain=v1 -uall`, keep `Commit` and `Push`/`Pull` separated, display unified diffs, and restore historical file snapshots non-destructively into the editor buffer.