<p align="center"><img src="assets/logo/logo.jpeg" width="156" alt="texterm logo"></p>

# texterm

> **Work in Progress (`alpha`):** `texterm` is under active development. Features, UI styles, keybindings, and TOML schemas are evolving and may change between releases.

A native Rust LaTeX IDE for Windows combining ergonomic, keyboard-driven interface keybindings and isolated out-of-source build speed with a hackable GPU-rendered UI (`eframe`/`egui`).

## Screenshots

| Editor + PDF Viewer (TUI) | Editor + PDF Viewer (GUI)  | Fast Mode + Hidden UI |
| --- | --- | --- |
| ![Compiler Mode](assets/screenshots/compiler-mode-with-all-and-AI.png) | ![Compiler Mode](assets/screenshots/compiler-mode-with-all-bars-and-pdf.png) | ![Fast Mode](assets/screenshots/fast-mode-with-no-bars.png) |

| Cheatsheets (`F11`) | Settings & TOML Configuration |
| --- | --- |
| ![Cheatsheets](assets/screenshots/snippets-cheatsheet.png) | ![Settings](assets/screenshots/settings-and-toml-files.png) |


## Notice

- **AI-Assisted Development:** Built iteratively with `GPT`, `Claude`, and `Gemini`.
- **FOSS & Non-Profit:** Free and open-source software licensed under the [MIT License](LICENSE).

## Spetial Features

- **Ergonomic Interface & Window Keybinds:**
  - Keyboard-first navigation where every pane, panel, modal, and build mode is bound to single-key or chord shortcuts (`F4`–`F11`) without requiring mouse traversal.
  - Borderless window tiling ergonomics (`Alt + Left-Drag` to move, `Alt + Right-Drag` to resize, animated `Always on Top` controls) paired with modal Vim (`NORMAL`, `INSERT`, `VISUAL`, `COMMAND`) and Standard editing modes, all customizable via `%APPDATA%\texterm\keybinds.toml`.
- **Hackable  UI (`UiStyle` + Per-Style `.toml` + Themes) *(under test)*:**
  - Decouples color palettes (`%APPDATA%\texterm\themes\*.toml`) from structural widget geometry (`UiStyle`) and per-style parameter files (`%APPDATA%\texterm\styles\<id>.toml`), enabling live switching without restarting.
  - **`TUI` Style:** Neovim-inspired uniform character-cell row heights, sharp `0 px` corners, `1 px` box borders, and terminal popups.
  - **`Modern GUI` Style:** VS-Code-inspired framed panes, tab integration with the active pane, proportional UI typography, and elevated Settings cards.
  - Rust code made to be modular, for easy ultra customization for the Reddit Ricers.
  - Includes custom style presets (`[Save Customization as New Style...]`), external SVG icon loading (`resvg`), selectable icon presets (`Match active style`), `Left`/`Right` placement toggles for `Project Tree` and `PDF Viewer`, and Windows 10/11 Acrylic/Mica backdrop transparency (`DWMWA_SYSTEMBACKDROP_TYPE` / `SetWindowCompositionAttribute`) with procedural grain *(under development & testing)*.
- **Out-of-Source Build Pipeline & Multi-Layer Caching (`recipes.toml`):**
  - Keeps project directories clean by isolating all auxiliary artifacts (`.aux`, `.log`, `.bcf`, `.bbl`, `.toc`, `.synctex.gz`, `.fmt`, `tikz/`) inside `%LOCALAPPDATA%\texterm\build\<project_hash>\` and copying only `<main>.pdf` back.
  - Supports multi-engine recipes (`LuaLaTeX`, `pdfLaTeX`, `XeLaTeX`, `Tectonic`), hierarchical `main.tex` detection + manual pinning, conditional `biber`/rerun pass skipping, `.fmt` preamble precompilation, TikZ externalization, MiKTeX auto-install log reporting, and background cache pruning (`50-day / 600 MB` cap).
  - Dynamic (faster) LaTeX compiling recipes for windows.
- **Granular Render Controls ("Choose What Renders"):**
  - **Customizable `Draft Run` (`F6`):** Toggle individual exclusions for images, TikZ figures, tables, `lstlisting` blocks, and reference resolution to speed up draft builds.
  - **Fast Mode (In-Place Live Preview):** Terminal-proportional inline and display math rendering via `latex_rust` (4x MSAA), right-aligned `\label`-based equation numbering, subfigure grids, `booktabs` tables, theorem callouts, and `HeightMap` line geometry without overlap.
- **Native Rust Footprint:**
  - Single native executable with zero Electron/Node.js overhead, lazy initialization for disabled modules, and resize caching to avoid per-frame disk scans or PDF re-rasterization during splitter drags.
- **Modular Features:** The features you don't want will not load, so your app will become faster and faster.

## Integrated Workflow Tools

- **Embedded PDFium Viewer:** Background-thread page prefetching, single/continuous scroll modes, theme-synced duotone page recoloring, continuous text selection, and double-click bidirectional word SyncTeX.
- **UltiSnips Engine (`tex.snippets`):** Context-aware (`math()`, `env()`, `tabular()`, `comment()`) auto-expanding snippets, balanced-parentheses fractions `(a+b)/`, nested tabstops, and `${VISUAL}` wrapping.
- **AI Assistant (`F9`) & Inline Completion (`Alt+\` / `Alt+L`) *(under development & testing)*:** Multi-tab terminal-style chat and low-token inline completions compatible with OpenAI, Google Gemini, OpenRouter, and Ollama, with canonical-path-sandboxed `@filename` context attachments. AI and Inline Completion are off by default. In Settings > Integrations, enable AI and select an installed Ollama model (default `llama3.2`) at `http://localhost:11434/v1`. Leave the API key blank for local Ollama. See [network activity](NETWORK.md).
- **Git Source Control (`F10`) *(under development & testing)*:** Two-column Git modal with Porcelain v1 staging, unified diffs, and non-destructive buffer version restore.
- **Unified Cheatsheets (`F11`) & Clipboard Image Paste (`Ctrl+Alt+V`):** Tabbed reference modal (`Snippets`, `Keybindings`, `Interface & PDF`) and interactive image insertion with per-project folder/placement defaults.


## Default Keybindings

| Shortcut | Action |
| --- | --- |
| `F1` / `Ctrl+Shift+E` | Toggle Project Tree |
| `F2` | Cycle Menu Bar Visibility |
| `F3` | Toggle Status Bar |
| `F4` | Toggle Editor / PDF Viewer Tabs (or configured fallback action) |
| `F5` | Compile Project |
| `F6` | Draft Run (with configured exclusions) |
| `F7` / `Ctrl+Shift+M` | Toggle Problems Panel |
| `F8` | Toggle PDF Viewer |
| `F9` / `Ctrl+Shift+A` | Toggle AI Assistant *(in testing)* |
| `F10` / `Ctrl+Shift+G` | Toggle Git Source Control *(in testing)* |
| `F11` | Open Cheatsheets (`Snippets`, `Keybindings`, `Interface & PDF`) |
| `Alt+\` / `Alt+L` | Trigger / Accept Inline Completion *(in testing)* |
| `Alt + Left-Drag` / `Alt + Right-Drag` | Move / Resize Borderless Window |

## Installation (Windows x64)

1. Download the Windows ZIP and `SHA256SUMS.txt` from the same [release](https://github.com/masthierryi/texterm/releases). In PowerShell, verify integrity with `Get-FileHash .\texterm-v*-windows-x64.zip -Algorithm SHA256`.
2. Extract the archive keeping `texterm.exe` and `pdfium.dll` in the same directory. The executable is unsigned, so Windows SmartScreen may display a reputation warning.
3. Ensure a TeX distribution (`MiKTeX` or `TeX Live` with `lualatex` and `biber`) is installed and available in `PATH`.

User configurations, themes, per-style `.toml` profiles, keybindings, recipes, and snippets are stored under `%APPDATA%\texterm\`.

## Roadmap

- [x] Borderless window ergonomics, 16+ themes, `[VIM]`/`[STD]` modes, and code folding
- [x] Fast Mode in-place live preview (`HeightMap`, vector math, subfigures, tables, bibliography)
- [x] UltiSnips engine with LaTeX context evaluation and default Castel pack
- [x] Out-of-source build pipeline, conditional passes, granular Draft mode, and PDFium viewer with SyncTeX (needs to test with other TeX engines)
- [x] **Dual `TUI` / `Modern GUI` Styles & Windows Acrylic/Mica Transparency:** Per-style `.toml` configs, layout side toggles, and DWM backdrop *(testing)*
- [ ] **AI Assistant (`F9`) & Inline Completion:** Multi-tab chat, Markdown rendering, and `@file` context attachments *(development & testing)*
- [ ] **Git Source Control (`F10`):** Status bar indicators, Porcelain v1 staging/commit, and buffer history restore *(in development & testing)*
- [ ] **Zotero Integration:** Local `.bib` indexing, Zotero Desktop bridge (`127.0.0.1:23119`), and Zotero Web API v3 sync
- [ ] **Literature & BibTeX Tools:** arXiv / Crossref / Semantic Scholar search and automated BibTeX formatting
- [ ] **LaTeX Assistance Tools:** Matrices and tables generator, Templates gallery.
- [ ] **Offiline Ortography Checker:** Local lazyloaded dictionaries and fast correction tool.
- [ ] **Local version history:** Local version history with timestamp and recovery.
- [ ] **Distribution:** Signed Windows installer / MSIX package

## Building from Source

```bash
cargo build --release --locked
```

Place the x64 `pdfium.dll` runtime beside `target/release/texterm.exe` for PDF viewing.
