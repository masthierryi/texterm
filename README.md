# texterm

> **Work in Progress (Active Development):** `texterm` is currently under heavy construction. Core features, keybindings, and configuration schemas are still evolving and may break between commits.

A minimalist, keyboard-driven LaTeX editor for Windows written in Rust, inspired by Hyprland/Neovim aesthetics and Gilles Castel's LaTeX workflow.

## Notice

- **AI-Assisted Development:** This project is being built iteratively (the well-knonw vibe-coding) by **masTHIERRYi** using AI-assisted software engineering workflows (`GPT 6.3` / `Gemini 4`).
- **FOSS & Non-Profit:** Free and open-source software released under the MIT License.

## Current Features

- Borderless window with `Alt + Drag` move, `Alt + Right-Click` resize, `Always on Top`, and adjustable opacity.
- Dual editing modes (`Normal` and modal `Vim`) with multi-buffer tabs, section/environment code folding, and external TOML configuration (`config.toml`, `themes.toml`, `keybinds.toml`, `recipes.toml`).
- Overleaf-style Project Tree with automatic hierarchical `main.tex` resolution and interactive clipboard image pasting (`Ctrl+Alt+V`).
- Isolated local build cache (`%LOCALAPPDATA%\texterm\build`) to prevent OneDrive/Google Drive file locks, conditional passes (`.bcf` / `.log`), and Draft mode (`\PassOptionsToPackage{draft}{graphicx}`).
- Embedded Zathura-style PDF viewer powered by `pdfium-render` with custom duotone recoloring and single/continuous page modes.

## Roadmap

- [x] Borderless window architecture, 16+ hot-reloadable themes, Vim/Normal modes, and folding
- [x] Isolated build directory, conditional compile passes, Draft mode, and embedded PDF viewer
- [ ] **Fast Mode (In-Place Live Preview):** Terminal-proportional inline math, subfigure grids, tables, and listings without a side PDF pane
- [ ] **UltiSnips Engine:** Full Castel-style context-aware (`math()`, `env()`) auto-expanding snippets and `${VISUAL}` support
- [ ] **Zotero Integration:** Local `.bib` indexing, Zotero Desktop bridge (`127.0.0.1:23119`), and Zotero Web API v3 sync
- [ ] **AI Copilot & Chat:** Low-token inline ghost-text completion and project-aware (`@file`) sidebar via OpenAI-compatible APIs
- [ ] **Git Integration:** Status bar indicators, quick commit/push, and Overleaf-style file version history

## Requirements (Windows)

- **Rust toolchain** (`cargo` / `rustc`) to build from source.
- **TeX distribution** (`MiKTeX` or `TeX Live` with `lualatex` and `biber` in `PATH`).
- **`pdfium.dll`** placed next to the compiled `texterm.exe` (or in `PATH`) for the embedded PDF viewer.

```bash
cargo build --release
```
