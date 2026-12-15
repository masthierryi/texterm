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

## Task Batch A — Finish UI Redesign & Keybindings
1. **Decoupled `UiStyle` + SVG Loader (`src/ui/styles/`):** Keep `themes/*.toml` strictly for colors; isolate widget geometry, panel layout (`docked_grid` vs `floating_cards`), tab shapes, button painters, and `resvg` SVG icon loading (`%APPDATA%\termtex\styles\<name>\icons\`) behind a `UiStyle` trait with `TUI` and `Modern GUI` implementations, keeping user overrides independent, plus `[Save Customization as New Style...]`.
2. **Option A Settings Redesign (`src/ui/settings_modal.rs`, `src/i18n.rs`):** Left vertical category rail (`General`, `Editor`, `Appearance`, `LaTeX & Build`, `PDF Viewer`, `Integrations`), live top search filter, `1 px` bordered section cards, 2-column checkbox grids, `[Export Settings...]` / `[Import Settings...]` via `rfd`, remove `Show menu hint` from top menu bar, wire `[Clear current project state]` / `[Clear all saved states]`, bind per-project clipboard image settings, searchable `Language` and font dropdowns (rendering each font in its own typeface), and Standard/Insert `Cursor width (px)` slider with Vim block-cursor note.
3. **Transparent Folder Tabs, Safe Borders & PDF Opacity (`src/ui/`, `src/pdf_viewer/mod.rs`, `src/app.rs`):** Transparent tab fill (`Color32::TRANSPARENT`), top-only corner radius (`nw`/`ne`), continuous bottom separator line under all tab bars, hide `[Back to .tex]` when editor tabs are active, `Equal width` slider in `ch` units, unified Problems Panel top divider stroke, dynamic inner padding (`base_padding + border_width`) to prevent border overlap, outer `theme.border` frame when `Padding > 0`, PDF page alpha + canvas opacity synced with `window_opacity`, and instant `Getting Started` modal open.
4. **Windows Acrylic / Mica + Procedural Grain (`src/ui/styles/`, `src/app.rs`):** Apply Windows 10/11 DWM backdrop APIs (`DWMWA_SYSTEMBACKDROP_TYPE` / `SetWindowCompositionAttribute`) using `window_opacity` as tint strength and render procedural grain/noise when `backdrop_noise > 0.0`.
5. **Reassigned Function Keys (`src/keybinds.rs`, `src/ui/keybinds_modal.rs`, `src/app.rs`):** `F4` toggles tabs (with configurable fallback action dropdown in `Settings -> Appearance` overriding `keybinds.toml` when tabs are disabled), `F9` toggles AI Assistant, `F10` opens Git Source Control modal, and `F11` opens unified tabbed Cheatsheets (`Snippets`, `Keybindings`, `Interface & PDF`).

## Task Batch B — Fast Mode, Live Math/Table Strip & AI Chat Polish (Run After `/clear`)
1. **Expanded Fast Mode (`src/editor/`, `src/config.rs`, `src/ui/settings_modal.rs`):** Render `\tableofcontents`, nested `itemize`/`enumerate`, `\fbox{...}`, `\today`, and spacing commands (`\vspace`, `\hspace`, `\vfill`, `\hfill`, `\quad`) with granular per-construct toggles in `Settings -> LaTeX & Build`.
2. **Live Bottom Equation & Table Preview Strip (`src/editor/`, `src/ui/menu_bar.rs`, `src/app.rs`):** Auto-fitted preview strip above the status bar using the Fast Mode renderer whenever the cursor is inside a math span or table environment (toggleable in `View`).
3. **AI Chat Polish (`src/ui/ai_panel.rs`, `src/integrations/ai.rs`, `src/ui/settings_modal.rs`):** Render Markdown formatting in assistant replies, 5-line prompt box with visible caret, sticky model persistence across `F9` toggles and restarts, search filter in the model dropdown, confirmation dialog before closing/clearing non-empty chats, and `[Clear Project AI History]` / `[Clear Global AI History]` buttons.