<p align="center">
  <img src="assets/logo/logo.jpeg" width="156" alt="texterm logo">
</p>

<h1 align="center">texterm</h1>

<p align="center">
  <img alt="Pure Rust" src="https://img.shields.io/badge/pure-Rust-f2a516?style=flat-square&logo=rust&logoColor=white">
  <img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-8a5800?style=flat-square">
  <a href="https://github.com/masthierryi/texterm/actions"><img src="https://img.shields.io/badge/CI_status-see_runs-lightgrey.svg" alt="CI status"></a>
  <a href="#platform-status"><img src="https://img.shields.io/badge/Windows-tested-blue.svg" alt="Windows tested"></a>
  <a href="#platform-status"><img src="https://img.shields.io/badge/Linux%20%7C%20macOS-experimental-lightgrey.svg" alt="Linux/macOS experimental"></a>
</p>


> [!WARNING] 
> The program is undergoing a major change to its core code locally; please refrain from submitting PR or commits until this notice is removed. Thx.

texterm is a native Rust LaTeX editor for daily writing — from a full thesis to a quick note. It combines an in-place **Fast Mode** preview for math and document structure, an embedded PDF viewer with bidirectional word-level improved (V2) **SyncTeX**, out-of-source builds that keep your project folder clean, optional modal editing with **UltiSnips** (castel.dev-style), and local version history in a single desktop binary.

It is not a browser clone of Overleaf: it is local-first, and low-chrome, aiming for the clean feel of a hyprland neovim+zathura setup without giving up a real ultra customizable GUI.

> **The core is going through a large change.** The development version splits the program into five crates and replaces the SyncTeX engine, the settings screen and the translations. History and contributors are kept. See the [changelog](CHANGELOG.md).

**Alpha release: `0.2.0-alpha.3`.** Collaboration (`texterm serve`) is in development for `0.3.0` and is not in a tagged release yet. Interfaces, shortcuts, and configuration formats may change.

## Getting started

- **`F11`** — cheatsheets (snippets, keybindings, interface & PDF)
- **`Ctrl+P`** — go to anything: files, commands, sections and `\label`s of the whole project
- **`Ctrl+Alt+T`** — choose a color theme, shown live; **`Ctrl+Alt+L`** — light or dark
- **`Alt+S` `Alt+E` `Alt+T` `Alt+R`** — insert a symbol, an equation, a table or a reference
- **Right-click** — spelling corrections, and *Show in the PDF*
- **`F1`–`F4`** — UI and panes (project tree, menu bar, status bar, editor/PDF tabs)
- **`F5`–`F7`** — build (compile, Draft Run, diagnostics)
- **`F8`** — toggle PDF viewer
- **`F9`–`F10`** — modules (AI assistant, Git)
- **`Alt+Left-Drag` / `Alt+Right-Drag`** — move / resize the borderless window



## Installation

**Windows x64 (tested).** Extract the [latest ZIP](https://github.com/masthierryi/texterm/releases) into a folder, install the program of the format you write (a TeX distribution, tested with TeX Live 2026; [Typst](https://typst.app/open-source/); or [Pandoc](https://pandoc.org) for Markdown), and run `texterm.exe`. They are looked for on `PATH` and in the folders where their installers put them. SmartScreen may warn once because the binary is unsigned. 

<details>
<summary>Details</summary>

Config lives in `%APPDATA%\texterm\`. Linux and macOS are experimental.

### If you want to verify download 

`SHA256SUMS.txt` ships with each release. In PowerShell:

```powershell
Get-FileHash .\texterm-v*-windows-x64.zip -Algorithm SHA256
```

### To build from source:
```sh
cargo build --release --locked
```

Place pdfium.dll in the same folder as texterm.exe.

</details> 





## Features


<table>
<tr>
<td valign="top" width="30%">

### Fast Mode: instant in-place preview

Fast Mode renders supported math, tables, subfigures, theorem-like environments, and document structure inline as you type — no TeX invocation, no KaTeX, no external runtime. It draws Markdown too: headings, lists, tasks, quotes, tables, code, formulas, notes and citations. It is meant to make writing feel closer to a notepad when you do not need a full build yet, and it stays out of the way of the real build. An Always-on-top option is available.

</td>
<td valign="top" width="70%">

![FAST MODE](assets/screenshots/GIF-1-FAST-mode.gif)

</td>
</tr>
</table>



<table>
<tr>
<td valign="top" width="30%">

### Embedded PDF viewer and SyncTeX

PDFium-based viewer with theme-synced duotone recoloring and transparency. Double-click jumps between source and PDF, word by word, including across files, in Beamer slides and after unsaved edits. Each page is read as a whole and paired with its source, so the tenth copy of a word leads to the tenth one. `hyperref` links work, and the PDF can have its own window, which draws by itself and has the same buttons, gestures and transparency as the main one.

</td>
<td valign="top" width="70%">

![SyncTex](assets/screenshots/GIF-pdf-to-source.gif)

</td>
</tr>
</table>






<table>
<tr>
<td valign="top" width="30%">

### Local version history

Local snapshot-based history: **`File -> Save Version...`** (`Ctrl+Alt+S`) saves a version, and **`File -> Version History...`** browses and restores. Git source control is also available via `F10` as a module.

</td>
<td valign="top" width="70%">

![Offline History](assets/screenshots/GIF-history.gif)

</td>
</tr>
</table>

<table>
<tr>
<td valign="top" width="50%">

### Modal editing and UltiSnips

VIM or Standard editing; **Context-aware** UltiSnips snippets with nested tabstops or auto-trigger (see [castel.dev](https://castel.dev/post/lecture-notes-1/) or UltiSnips docs); MATLAB like code folding and auto-identing; suggestions of commands, symbols, citations and labels.

</td>
<td valign="top" width="50%">

### Modular, hackable UI and tools

Two looks: **Modern GUI**, arranged like IntelliJ, with a main toolbar, tool window bars and rounded panes; and **TUI**, for terminal people. Colors come from 27 themes, among them those of the Zed editor, and any Zed theme file works in the `themes` folder. `Ctrl+Alt+T` shows each one live, and a light and a dark theme can follow the system.

![Modern GUI](assets/screenshots/modern-gui.png)

TUI-style and Modern GUI render through egui by default, with per-style TOML. Appearance is customizable at several levels: color themes, per-style TOML or layout toggles, and Rust modular style files (built for ricers). Borderless window ergonomics, animated Always on Top controls, and Windows 10/11 Acrylic/Mica backdrops.

Features like AI chat/completion, Git integration, Typst, Markdown, writing tools, and online collaboration are modular and disableable. The fewer features you use, the faster texterm runs.

</td>
</tr>
</table>


<table>
<tr>
  <td>

### LaTeX, Typst and Markdown

Menus, shortcuts, snippets, insert windows, colors and the build follow the open file: `Ctrl+B` writes `\textbf{…}`, `*…*` or `**…**`, and what a format does not have is dimmed. Typst and Markdown are modules that can be turned off in **Settings > Typst and Markdown**.

| | LaTeX | Typst | Markdown |
| --- | --- | --- | --- |
| PDF | recipes, or automatic | `typst compile` | Pandoc with LaTeX, Typst, WeasyPrint or wkhtmltopdf |
| Compile on save | yes | yes | yes |
| Fast Mode | yes | no: its PDF is the preview | yes |
| Draft Run, `.fmt`, TikZ cache | yes | no | no |
| Word jumps | by SyncTeX | best effort | best effort |

Markdown PDFs come in a GitHub or an academic style, or in yours: a `.css` for the HTML engines, a `.tex` or `.typ` for the others. Neither Typst nor Pandoc writes a SyncTeX map, so those jumps only pair the words of the PDF with the words of the source: they work well on common text and can miss on text that the document generates.

### Writing tools

Symbols found by meaning ("somatório", "not equal"), an equation builder with live preview, a table editor that works like a spreadsheet, reads tables from the three formats, CSV and spreadsheets and writes any of them, a matrix builder, references from Crossref, arXiv, Zotero and the project, **offline spell check** in several languages at once, a gallery of 18 templates, and figures by drag and drop. The interface is in English and Portuguese; one file in `locales` adds a language.

### Out-of-source builds + Optimized compilation
    
For LaTeX, texterm by default reads the document and chooses the engine and the bibliography program, without Perl or `latexmk`. Configurable `recipes.toml` builds with an optimized path (conditional `biber`/rerun skipping, precompiled `.fmt` preamble, TikZ externalization) plus a **Draft Run** (`F6`): one pass, without images, TikZ, listings or resolved references.

All auxiliary artifacts (`.aux`, `.log`, `.bcf`, `.bbl`, `.toc`, `.synctex.gz`, `.fmt`, TikZ externalized figures) go to `%LOCALAPPDATA%\texterm\build\<project_hash>\`; only `<main>.pdf` is copied back. The main win is a project folder clean enough for OneDrive, iCloud, Git, and other folder synchronization services.

A local TeX Live 2026 matrix passed **16/16** integration tests across `pdflatex`, `lualatex`, `xelatex`, `bibtex`, `biber`, and `latexmk`. That is a local Windows matrix, not a universal engine or package compatibility claim.
</td>
</tr>
</table>







## Screenshots

| Editor + PDF Viewer (TUI) | Editor + PDF Viewer (GUI)  | Fast Mode + Hidden UI |
| --- | --- | --- |
| ![Compiler Mode](assets/screenshots/compiler-mode-with-all-and-AI.png) | ![Compiler Mode](assets/screenshots/compiler-mode-with-all-bars-and-pdf.png) | ![Fast Mode](assets/screenshots/fast-mode-with-no-bars.png) |

| Cheatsheets (`F11`) | Settings & TOML Configuration |
| --- | --- |
| ![Cheatsheets](assets/screenshots/snippets-cheatsheet.png) | ![Settings](assets/screenshots/settings-and-toml-files.png) |


















## Modules

<table>
<tr>
<td valign="top" width="50%">

### AI Assistant (in development)

The AI Assistant and inline completion are **off by default**. With a locally installed Ollama model they work offline and require **no API key**: enable AI in **Settings > Integrations**, select the model, and use `http://localhost:11434/v1` with a blank key.

texterm has **zero telemetry** and makes no built-in HTTP requests at startup or when opening a project. See [NETWORK.md](NETWORK.md) for triggers, payloads, and external-program boundaries.

</td>
<td valign="top" width="50%">

### Self-hosted collaboration

`texterm serve` is a single-binary self-hosted collaboration server built on `yrs` CRDT over WebSocket, designed to stay private and local-first: loopback by default, optional `--tailscale` verified IP, optional `--host-compile` PDF streaming so guests need no local TeX. Margin comments use `yrs::StickyIndex`, stored out-of-band.

No web client, no third-party relay, no telemetry. Windows-first; Linux/macOS pending. In development toward `0.3.0`.

</td>
</tr>
</table>






## Roadmap

Short-term milestones (details in [ROADMAP.md](ROADMAP.md)):

1. **`0.4.0`** — assincronous (Git or synced folder) collab support + improved UI.
2. **Next** — Ubuntu testing; incremental compilation; FAST mode; page preview; TeX Helper Tools.
3. **Later** — signed Windows installer/MSIX, code signing.







## Benchmarks

Historical measurements from [bench/COMPARISON.md](bench/COMPARISON.md), using **texterm `0.1.0`**, not the current alpha. Environment: Windows x86_64; Intel Xeon E5-2640 v4; 15.9 GB RAM; TeX Live 2026.

### Headless `--bench` (median of 5 runs)

| Measurement (5 runs) | Debug (`cargo run`) | Release (`--release`) |
| --- | ---: | ---: |
| Config + theme + snippet load | 17.214 ms | 3.188 ms |
| Fast Mode `HeightMap` + math layout | 181.185 ms | 17.334 ms |
| Full build (`latexmk`, engine-bound) | 11795.451 ms | 11460.680 ms |
| Incremental rebuild (`latexmk`, engine-bound) | 4090.628 ms | 4057.408 ms |
| Peak RSS (headless `texterm` process only) | 26.871 MiB | 16.402 MiB |

### GUI comparison (pre-compiled PDF + folder open)

| Editor | Private RAM (MiB) | Total Working Set Sum (MiB) | Peak Working Set Sum (MiB) | Time to Display Pre-Compiled PDF | Live Side Preview Latency |
| --- | ---: | ---: | ---: | --- | --- |
| texterm (`--release`) | 151 | 213.1 | 222.7 | Instant | Instant (Fast Mode, no TeX) |
| TeXworks (2 processes) | 24.5* | 83.1 (55.7 + 27.4) | 91.9 (64.3 + 27.6) | Instant | Don't have the feature |
| VS Code + LaTeX Workshop | 1339 | 1899.3** | 2538.4* | ~2 s | 2–3 s (SnapTeX) |

Headless RAM is not GUI RAM: the 16.402 MiB figure excludes a `wgpu` window, GPU swapchain, and PDFium context. `latexmk` timings measure external TeX engine cost on this machine; local editors may use different recipes and flags, and Overleaf runs on remote hardware, so cross-editor compile times are not compared. * LaTeX Workshop figures include extra extensions to approximate texterm's functionality. ** Only `main.tex` was loaded, not the whole folder.







## How this was built

masthierryi created the program and leads it; the refactoring into crates and the tools above were written with Claude. Development is AI-assisted, using GPT, Claude, and Gemini. The author reviews and tests the work; AI assistance is part of the development process, not a substitute for that review. You can also tell bugs and suggestion in Discussion github tab. I will see them all before first release.

## Known Limitations (Alpha)

- Linux and macOS are experimental; the reported integration and benchmark results are local Windows results.
- Fast Mode previews supported constructs and does not replace a full TeX build for final output.
- PDF viewing requires the PDFium runtime; source builds need a Rust toolchain and compilation needs external programs: TeX, Typst or Pandoc.
- The Zotero connection was tested against a mock server, and the Linux build only on Ubuntu 24.04 with TeX Live 2023.
- Jumps in Typst and Markdown are best effort. In 36 documents, most of them converted from LaTeX by Pandoc, about 96 % of 23,354 words led to the exact place.
- AI and inline completion remain under development and testing; suggestions were tested against a mock server, not with real models. UI styles, keybindings, and TOML schemas may change.
- Benchmarks describe the recorded `0.1.0` environment; extension versions and Copilot state were not recorded, limiting reproducibility.

See [CONTRIBUTING.md](CONTRIBUTING.md) to contribute. Licensed under your choice of the [MIT License](LICENSE) or the [Apache License 2.0](LICENSE-APACHE).

Included work of others, with the licenses beside the files: the fonts [Inter and JetBrains Mono](crates/interface/data/fonts) (SIL Open Font License) and the [One, Ayu and Gruvbox themes](crates/core/data/themes) as adapted by Zed (MIT).


