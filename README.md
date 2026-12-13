<p align="center"><img src="assets/logo/logo.jpeg" width="156" alt="texterm logo"></p>

# texterm

> **Work in Progress (`alpha`):** `texterm` is under active development. Features, keybindings, and TOML configuration schemas are evolving and may change between releases.

A minimalist, terminal-like LaTeX editor for Windows written in Rust, combining Hyprland/Neovim ergonomics, terminal-proportional live preview like in Obsidian, Gilles Castel's UltiSnips workflow, VS code and Overleaf features.

![texterm Editor and PDF Viewer](assets/screenshots/compiler-mode-with-all-bars-and-pdf.png)

## Notice

- **AI Development:** Built iteratively (vibecoding) with `GPT 6.3` and `Gemini 4`.
- **FOSS & Non-Profit:** Free and open-source software licensed under the [MIT License](LICENSE).

## Features

- **Borderless Window & Tiling Ergonomics:** `Alt + Left-Drag` move, `Alt + Right-Drag` resize, `Always on Top`, adjustable window opacity, and 16+ hot-reloadable themes (`themes.toml`).
- **Dual Editing Modes (`[VIM]` & `[STD]`):** Authentic modal Vim (`NORMAL`, `INSERT`, `VISUAL`, `COMMAND` with mode-driven cursor shapes) and standard editor mode, multi-buffer tabs, and section/environment code folding.
- **Fast Mode (In-Place Live Preview):** Terminal-proportional inline and display math rendering via `latex_rust` with 4x MSAA, right-aligned `\label`-based equation numbering, subfigure grids, `booktabs` tables, theorem callouts, and `HeightMap` geometry without line overlap.
- **UltiSnips Engine (`tex.snippets`):** Context-aware (`math()`, `env()`, `tabular()`, `comment()`) auto-expanding snippets, balanced-parentheses fraction (`(a+b)/`), nested tabstops, and `${VISUAL}` wrapping.
- **Smart Build Pipeline (`recipes.toml`):** Isolated local build cache (`%LOCALAPPDATA%\texterm\build`) preventing cloud-sync locks, hierarchical `main.tex` detection + manual pinning, conditional `biber`/rerun passes, Draft mode (`\PassOptionsToPackage{draft}{graphicx}`), and interactive clipboard image pasting (`Ctrl+Alt+V`).
- **Embedded PDF Viewer & Word-Level SyncTeX:** Powered by `pdfium-render` with background-thread prefetching, single/continuous page modes, custom duotone recoloring, continuous textmarker selection, and double-click bidirectional word SyncTeX.

![texterm Fast Mode](assets/screenshots/fast-mode-with-no-bars.png)

| Snippets cheatsheet | Settings and TOML files |
| --- | --- |
| ![F9 snippets](assets/screenshots/snippets-cheatsheet.png) | ![Settings](assets/screenshots/settings-and-toml-files.png) |

## Installation (Windows x64)

1. Download the Windows ZIP and `SHA256SUMS.txt` from the same [release](https://github.com/masthierryi/texterm/releases). In PowerShell, run `Get-FileHash .\texterm-v*-windows-x64.zip -Algorithm SHA256` and compare the hash against the matching filename before extracting.
2. Extract the archive and keep `texterm.exe` and `pdfium.dll` together. The executable is unsigned. Windows SmartScreen may display a reputation warning. The checksum verifies archive integrity only.
3. Ensure a TeX distribution (`MiKTeX` or `TeX Live` with `lualatex` and `biber`) is installed and available in your system `PATH`.

## Roadmap

- [x] Borderless window controls, 16+ themes, `[VIM]`/`[STD]` modes, and folding
- [x] Fast Mode in-place live preview (`HeightMap`, vector math, subfigures, tables, bibliography)
- [x] UltiSnips engine with LaTeX context evaluation and default Castel pack
- [x] Isolated build pipeline, conditional passes, Draft mode, and embedded PDF viewer with SyncTeX
- [ ] **Zotero Integration:** Local `.bib` indexing, Zotero Desktop bridge (`127.0.0.1:23119`), and Zotero Web API v3 sync
- [ ] **AI Copilot & Chat (`F4`):** Low-token inline ghost-text completion and project-aware (`@file`) sidebar via OpenAI-compatible APIs
- [ ] **Git Integration:** Status bar indicators, quick commit/push, and Overleaf-style file version history

## Building from Source

```bash
cargo build --release --locked
```

Place the x64 PDFium runtime beside `target/release/texterm.exe` for PDF viewing.
