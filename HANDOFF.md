# Project Handoff — termtex

## Environment & Build Rules
- Target platform: Windows 10/11 desktop app (`eframe`/`egui`).
- When running inside WSL, ALWAYS validate using native Windows `cargo.exe check` and `cargo.exe test` from a `/mnt/c/...` directory so `#[cfg(windows)]` code (`build.rs`, `winresource`, DWM Acrylic/Mica) compiles and links properly.
- NEVER run `cargo run` or launch the GUI binary.

## Already Completed on Disk (Preserve)
- `Cargo.toml`, `Cargo.lock`: Added `resvg` and Windows DWM dependencies.
- `src/config.rs`: Added `UiStyle`, `window_backdrop` (`Solid`/`Acrylic`/`Mica`), `backdrop_noise`, `cursor_width`, equal-width tab sizing (`ch`), `F4` fallback action, `enable_editor_tabs = false`, `enable_viewer_tabs = false`, default image width `0.5`, and `border_width` clamped to `0.5..=2.5`.
- `src/project.rs`: Added per-project clipboard image preferences and saved-state clearing helpers.
- `src/snippets/engine.rs`: Updated image width test expectations to `0.5`.

## Task Batch A — Finish UI Redesign & Keybindings ✅ COMPLETED
1. ✅ **Decoupled `UiStyle` + SVG Loader (`src/ui/styles/`):** `UiStyle` trait with `tui.rs` (TUI) and `modern_gui.rs` (Modern GUI); themes stay color-only; `resvg` SVG icons; `[Save Customization as New Style...]`.
2. ✅ **Option A Settings Redesign (`src/ui/settings_modal.rs`, `src/i18n.rs`):** category rail, live search, section cards, 2-column toggle grids, settings import/export, project-state clearing, searchable language/font dropdowns, cursor width.
3. ✅ **Transparent Folder Tabs, Safe Borders & PDF Opacity:** transparent top-rounded tabs with bottom separator, `Equal width` in `ch`, dynamic padding, outer frame when `Padding > 0`, PDF opacity synced with `window_opacity`.
4. ✅ **True Acrylic / Mica Glass (`src/main.rs`, `src/app.rs`, `src/ui/styles/backdrop.rs`):** transparent viewport + zero clear color; root fill is `theme.bg × window_opacity`; `DwmExtendFrameIntoClientArea(-1)`; `DWMWA_SYSTEMBACKDROP_TYPE` on build ≥ 22621 (`RtlGetVersion`), `SetWindowCompositionAttribute` accent policy (ABGR tint) on Windows 10; never `LWA_ALPHA`; additive grain drawn above the backdrop and below widgets.
5. ✅ **Per-Style `.toml` Options (`%APPDATA%\termtex\styles\<id>.toml`):** each style declares `schema() -> &[StyleParamSpec]` (`Slider`/`Toggle`/`Select`) plus fixed `defaults()`; options are mirrored into `Config` at runtime, migrated from `config.toml` on first start, kept aside per style while the Settings draft switches styles (`Config::style_drafts`) and written on Save (`styles::commit`). TUI: `border_width`, `workspace_padding`, `padding_border`, `toolbar_buttons`, `tab_sizing`/`tab_width_ch`. Modern GUI: `corner_radius`, `show_activity_bar`, `sidebar_width`, `panel_elevation`, `tab_sizing`/`tab_width_ch`, `scrollbar_behavior`, `scrollbar_width`. Custom styles store `base_style` (`tui`/`modern_gui`/`skinned`), options, optional `icons_dir` (SVG) and `assets_dir` (`button.png` 9-slice). Legacy `ui_style = "modern"` maps to `modern_gui`.
6. ✅ **Settings -> Appearance split:** "Global Window & Typography" (style selector, save/export, theme & colors, backdrop, opacity, grain, window controls, tabs, F4 fallback, interface font/size) and "Active Style Options" rendered from the active style's schema. `[Export Style Spec for AI]` writes `styles/STYLE_SPEC.md` and `styles/_template.toml`.
7. ✅ **TUI vs. VS Code-like Modern GUI:** style-owned button captions (`[Save]` vs `Save`), status badges (bracketed monospace vs pills), toggles (`[x]`/`[ ]` vs sliding switch), Settings cards (1 px box vs filled surface), Modern activity bar (Explorer, Git `F10`, AI `F9`, Settings gear at the bottom; SVG override from `icons_dir`) and elevation veil over activity bar, sidebar and status bar. TUI forces 0 px corners and no elevation.
8. ✅ **Function-key toggles (`src/app.rs`):** `F4`, `F9`, `F10`, `F11` (and their chords) are handled at the top of `handle_input`, removed from the input before modals or text fields see them, and acted on only in the first egui pass, so a second press always closes the panel or modal.

9. ✅ **Fresh-install save fix:** `config::write_data_file` creates missing parent folders for app data (styles, config, keybinds, project states, recovery) so the first style switch no longer fails with `os error 3`; user documents keep `write_file`, which never creates folders.
10. ✅ **Distinct widget implementations per style:** `UiStyle` now owns egui visuals (radii, shadows, outlines), button kinds (`Icon` / `Secondary` / `Primary` via `widgets::primary`), list rows (`widgets::row`, `widgets::option_row`), dropdowns (`widgets::options_popup`, keyboard + mouse), modal and popup frames, Settings sections, the status bar mode block and segment dividers.
    - `TUI` (Neovim): 0 px corners, no shadows, 1 px box frames with titles in the top border, `> Option` inverse accent rows, `[Save]` bracketed outlined buttons, `[x]` toggles, `lualine` status bar (solid `NORMAL`/`INSERT`/`VISUAL`/`STD` block, 1 px dividers).
    - `Modern GUI` (VS Code): no outlines; accent-filled primary buttons (`Save`, `Send`, unsaved-changes `Save`), flat secondary buttons, transparent icon buttons with hover highlight, shadowed rounded popups with a checkmark on the active item, flat Settings sections split by thin dividers, filled inputs with an accent focus ring, borderless status bar items, activity bar hover highlight.

### Known follow-ups
- Status bar / project tree toolbar glyphs are still drawn in `status_bar.rs`, `project_tree.rs` and `widgets::diagnostics` from `toolbar_style` (now a style-owned option); move them behind `UiStyle` if a skinned style needs custom glyphs.
- Legacy folder-based custom styles (`styles/<name>/style.toml` from the previous commit) are not migrated.

## Task Batch B — Fast Mode, Live Math/Table Strip & AI Chat Polish (Run After `/clear`)
1. **Expanded Fast Mode (`src/editor/`, `src/config.rs`, `src/ui/settings_modal.rs`):** Render `\tableofcontents`, nested `itemize`/`enumerate`, `\fbox{...}`, `\today`, and spacing commands (`\vspace`, `\hspace`, `\vfill`, `\hfill`, `\quad`) with granular per-construct toggles in `Settings -> LaTeX & Build`.
2. **Live Bottom Equation & Table Preview Strip (`src/editor/`, `src/ui/menu_bar.rs`, `src/app.rs`):** Auto-fitted preview strip above the status bar using the Fast Mode renderer whenever the cursor is inside a math span or table environment (toggleable in `View`).
3. **AI Chat Polish (`src/ui/ai_panel.rs`, `src/integrations/ai.rs`, `src/ui/settings_modal.rs`):** Render Markdown formatting in assistant replies, 5-line prompt box with visible caret, sticky model persistence across `F9` toggles and restarts, search filter in the model dropdown, confirmation dialog before closing/clearing non-empty chats, and `[Clear Project AI History]` / `[Clear Global AI History]` buttons.