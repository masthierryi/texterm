# ROADMAP 


## Core editor

- [x] Native Rust binary (no Electron/Node)
- [x] Borderless window ergonomics (`Alt+Left-Drag` move, `Alt+Right-Drag` resize)
- [x] Always-on-Top control
- [x] VIM modes (NORMAL, INSERT, VISUAL, COMMAND) and Standard editing
- [x] Context-aware UltiSnips snippets with nested tabstops and visual wrapping
- [x] Code folding
- [x] 16+ color themes; per-style TOML; layout side toggles
- [x] Windows 10/11 Acrylic/Mica backdrops
- [x] TUI-style and Modern GUI rendered through egui
- [x] Modular Rust UI/styles (disable unused modules)
- [x] Cheatsheets (`F11`)
- [x] Clipboard image paste (`Ctrl+Alt+V`)
- [ ] First-run onboarding system: TUI default, "Getting Started" as a learning guide (not only a keybinding sheet), configurable first-run defaults

## Fast Mode preview

- [x] In-place math rendering (inline and display)
- [x] `HeightMap` line geometry without overlap
- [x] Subfigures, `booktabs` tables, theorem callouts
- [x] Bibliography rendering
- [x] Equation numbering from `\label`
- [ ] Fast Mode "Page View" sub-mode: side-by-side / single page, page and column breaks, no line numbers
- [ ] Fast Mode rendered symbol preview in autocomplete (symbol + snippet preview + search by name/synonym)

## Build pipeline

- [x] Out-of-source builds under `%LOCALAPPDATA%\texterm\build\<project_hash>\`
- [x] Only `<main>.pdf` copied back; clean folder for OneDrive/iCloud/Git
- [x] Multi-engine recipes (`pdflatex`, `lualatex`, `xelatex`, `bibtex`, `biber`, `latexmk`)
- [x] Conditional `biber`/rerun pass skipping
- [x] Precompiled `.fmt` preamble
- [x] TikZ externalization
- [x] Granular Draft Run (`F6`): exclude images, tables, listings, references
- [x] TeX Live 2026 local matrix: 16/16 integration tests (Windows)
- [ ] Incremental continuous LaTeX compilation (build-on-idle / build-on-change, debounced)

## PDF viewer and SyncTeX

- [x] PDFium-based viewer
- [x] Single-page and continuous scroll
- [x] Text selection
- [x] Theme-synced duotone recoloring and transparency
- [x] Double-click bidirectional word-level SyncTeX
- [x] Optional V2 SyncTeX engine (selection-aware, cross-file, fallbacks)
- [x] Background page prefetching
- [ ] PDF viewer in a separate window (multi-monitor)

## Project tools

- [x] Local snapshot-based version history (`File -> Save Version...`, `Ctrl+Alt+S`)
- [x] Version History modal (`File -> Version History...`)
- [ ] Drag-and-drop figure from project tree / file explorer into `.tex`, formatted
- [ ] Table generator (including merged cells)
- [ ] Equation generator / visual equation builder
- [ ] Offline spell and grammar check (lazy-loaded dictionaries, multi-language)
- [ ] Symbol palette (view over the same symbol/snippet database as autocomplete)

## Modules

- [x] AI Chat (`F9`): opt-in, off by default, local Ollama, zero telemetry
- [ ] AI inline completion: using the same API from AI chat.
- [x] Git source control (`F10`): status bar, Porcelain v1 staging/commit, buffer history restore with simplified and advanced controls
- [x] Self-hosted collaboration (`texterm serve`): `yrs` CRDT over WebSocket, loopback/Tailscale, host-compiled PDF streaming, margin comments (`StickyIndex`), no web client, no third-party relay
- [ ] Track changes (suggest-only mode, second `yrs::Doc`, host-enforced)
- [ ] Chat (ephemeral, size/rate-limited, not persisted in CRDT)
- [ ] At-mention in comments (collaborator notification)
- [ ] SQLite persistence for collaboration sessions
- [ ] Zotero integration (local `.bib` indexing, Zotero Desktop bridge `127.0.0.1:23119`, Web API v3 sync)
- [ ] Literature / BibTeX tools (arXiv, Crossref, Semantic Scholar search; automated BibTeX formatting)
- [ ] Templates gallery
- [ ] Typst FAST mode and PDF compiler
- [ ] Markdown FAST mode and PDF compiler (with simplified CSS formatting)

## Platform and distribution

- [x] Windows x64 tested
- [ ] Linux verified matrix
- [ ] macOS verified matrix
- [ ] Code signing (SmartScreen)

## Bug hunting / Detailed testing

Waiting for the complex features to be implemented. I will probably ask AI to make like:

- a 500 items list of things to test manually for workflow and daily things 
- another big list of things to try to break and improve
- an AI-driven bug-hunting 
