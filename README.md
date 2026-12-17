<p align="center"><img src="assets/logo/logo.jpeg" width="156" alt="texterm logo"></p>

# texterm

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![CI status: see runs](https://img.shields.io/badge/CI_status-see_runs-lightgrey.svg)](https://github.com/masthierryi/texterm/actions)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-blue.svg)](#platform-status)

texterm is a native Rust LaTeX editor for academic writing, with modal Vim editing, UltiSnips snippets, an embedded PDF viewer, and an in-place Fast Mode preview. It brings a Vim/Neovim-inspired workflow to a standalone desktop application with isolated builds and local version history.

**Alpha release: `0.2.0-alpha.2`.** Interfaces, shortcuts, and configuration formats may change.

## Four pillars

### Out-of-Source Build

Build artifacts stay in `%LOCALAPPDATA%\texterm\build\<project_hash>\`; only the resulting PDF is copied back to the project. Configurable recipes and conditional build passes support a clean thesis or paper workspace.

The verified local **TeX Live 2026 matrix passed 16/16 real TeX integration tests**, covering `pdflatex`, `lualatex`, `xelatex`, `bibtex`, `biber`, and `latexmk`. This result describes that local matrix, not universal engine or package compatibility.

### Embedded PDFium & Word-Level SyncTeX

Read the compiled PDF inside the editor using PDFium, with single-page or continuous scrolling and text selection. Double-click bidirectional word-level SyncTeX connects source text and PDF output.

![SyncTex](assets/screenshots/GIF-pdf-to-source.gif)

### Modal Vim/UltiSnips & Fast Mode Preview

Use NORMAL, INSERT, VISUAL, and COMMAND modes, or Standard editing. Context-aware UltiSnips snippets provide nested tabstops and visual wrapping; Fast Mode renders supported math and document structures in place without invoking TeX.

![FAST MODE](assets/screenshots/GIF-1-FAST-mode.gif)

### Dual TUI/GUI & Zero-Git History

Choose the Neovim-inspired **TUI** style or **Modern GUI**, both rendered through egui. Local version history works without a Git repository: use **File -> Save Version...** (`Ctrl+Alt+S`) to save a snapshot and **File -> Version History...** to browse and restore versions.

(It also supports Git)

![Offline History](assets/screenshots/GIF-history.gif)

## Screenshots

| Editor + PDF Viewer (TUI) | Editor + PDF Viewer (GUI)  | Fast Mode + Hidden UI |
| --- | --- | --- |
| ![Compiler Mode](assets/screenshots/compiler-mode-with-all-and-AI.png) | ![Compiler Mode](assets/screenshots/compiler-mode-with-all-bars-and-pdf.png) | ![Fast Mode](assets/screenshots/fast-mode-with-no-bars.png) |

| Cheatsheets (`F11`) | Settings & TOML Configuration |
| --- | --- |
| ![Cheatsheets](assets/screenshots/snippets-cheatsheet.png) | ![Settings](assets/screenshots/settings-and-toml-files.png) |

## Installation and use

1. Download the Windows x64 ZIP and `SHA256SUMS.txt` from [Releases](https://github.com/masthierryi/texterm/releases). Verify the archive with `Get-FileHash .\texterm-v*-windows-x64.zip -Algorithm SHA256` in PowerShell.
2. Extract it with `texterm.exe` and `pdfium.dll` in the same directory. Windows may show a SmartScreen reputation warning for the unsigned executable.
3. Install a TeX distribution and put the tools required by your build recipe on `PATH`. The integration matrix above was tested with TeX Live 2026.

Press `F5` to compile, `F6` for Draft Run, `F8` to toggle the PDF viewer, and `F11` for cheatsheets. Windows configuration files, recipes, themes, keybindings, and snippets live under `%APPDATA%\texterm\`.

To build from source:

```sh
cargo build --release --locked
```

For PDF viewing on Windows x64, place `pdfium.dll` beside `target/release/texterm.exe`.

## Platform status

| Platform | Status |
| --- | --- |
| Windows x64 | Tested |
| Linux | Experimental; no verified matrix reported here |
| macOS | Experimental; no verified matrix reported here |

## Benchmarks

These historical measurements come from [bench/COMPARISON.md](bench/COMPARISON.md), using **texterm `0.1.0`**, not the upcoming `0.2.0-alpha.2` release. Environment: **Windows x86_64; Intel Xeon E5-2640 v4 (`Intel64 Family 6 Model 79 Stepping 1`); 15.9 GB RAM; TeX Live 2026**. No GPU model or more specific Windows version was recorded in that report.

### Headless `--bench` (median of 5 runs)

| Measurement (5 runs) | Debug (`cargo run`) | Release (`--release`) |
| --- | ---: | ---: |
| Config + theme + snippet load | 17.214 ms | 3.188 ms |
| Fast Mode `HeightMap` + math layout | 181.185 ms | 17.334 ms |
| Full build (`latexmk`, engine-bound) | 11795.451 ms | 11460.680 ms |
| Incremental rebuild (`latexmk`, engine-bound) | 4090.628 ms | 4057.408 ms |
| Peak RSS (headless `texterm` process only) | 26.871 MiB | 16.402 MiB |

**Headless RAM is not GUI RAM.** The 16.402 MiB measurement excludes a `wgpu` window, GPU swapchain, and PDFium context.

### GUI comparison (pre-compiled PDF + folder open)

| Editor | Private RAM (MiB) | Total Working Set Sum (MiB) | Peak Working Set Sum (MiB) | Time to Display Pre-Compiled PDF | Live Side Preview Latency |
| --- | ---: | ---: | ---: | --- | --- |
| texterm (`--release`) | 151 | 213.1 | 222.7 | Instant | 17.3 ms layout (Fast Mode, no TeX) |
| TeXworks (2 processes) | 24.5* | 83.1 (55.7 + 27.4) | 91.9 (64.3 + 27.6) | Instant | None |
| VS Code + LaTeX Workshop | 1339 | 1899.3** | 2538.4* | ~2 s | 2–3 s (SnapTeX) |

The source report's markers are retained: * its parity note lists LaTeX Workshop, SnapTex, and HyperSnips extensions to approximate texterm's functionality, and warns that multi-process Electron working-set sums overcount shared OS/Chromium DLL pages; ** only `main.tex` was loaded, not all files in the folder. **Copilot's enabled/disabled state was not recorded in the supplied report**, so these figures do not establish a Copilot-controlled comparison.

PowerShell `1MB` means 1,048,576 bytes (MiB). TeXworks uses Qt/Poppler without texterm's GPU rendering pipeline, Fast Mode caches, snippet/folding engines, or backdrop composition. Fast Mode layout latency is not a TeX compilation time; local editors can use different recipes and flags, and Overleaf runs on remote hardware, so cross-editor compile times are not compared. The `latexmk` timings measure external TeX engine cost on this machine.

## Optional Integrations

The **Local AI Assistant** and inline completion are **off by default**. With a locally installed Ollama model, they work offline and require **no API key**: enable AI in **Settings > Integrations**, select the model, and use `http://localhost:11434/v1` with a blank key.

texterm has **zero telemetry** and makes no built-in HTTP requests at startup or when opening a project. AI requests send chat, requested attachments, or surrounding editor text to the configured server when triggered; a localhost badge cannot establish whether that server forwards requests. See [NETWORK.md](NETWORK.md) for triggers, payloads, remote-provider behavior, and external-program boundaries. AI remains an alpha integration under development and testing.

## How this was built

Development is AI-assisted, using GPT, Claude, and Gemini. The author reviews and tests the work; AI assistance is part of the development process, not a substitute for that review.

## Known Limitations (Alpha)

- Linux and macOS are experimental; the reported integration and benchmark results are local Windows results.
- Fast Mode previews supported constructs and does not replace a full TeX build for final academic output.
- PDF viewing requires the PDFium runtime; source builds need a Rust toolchain and compilation needs external TeX tools.
- AI and inline completion remain under development and testing. UI styles, keybindings, and TOML schemas may change.
- Benchmarks describe the recorded `0.1.0` environment; extension versions and Copilot state were not recorded, limiting reproducibility.

See [ROADMAP.md](ROADMAP.md) for planned milestones and [CONTRIBUTING.md](CONTRIBUTING.md) to contribute. Licensed under [MIT](LICENSE).
