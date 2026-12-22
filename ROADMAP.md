# ROADMAP 


## Core editor

- [x] Native Rust binary (no Electron/Node)
- [x] Borderless window ergonomics (`Alt+Left-Drag` move, `Alt+Right-Drag` resize)
- [x] Always-on-Top control
- [x] VIM modes (NORMAL, INSERT, VISUAL, COMMAND) and Standard editing
- [x] Context-aware UltiSnips snippets with nested tabstops and visual wrapping
- [x] Code folding
- [x] 27 color themes, Zed theme files, live selector, light and dark by the system; per-style TOML; layout side toggles
- [x] Graphical style with main toolbar, tool window bars and rounded panes
- [x] Windows 10/11 Acrylic/Mica backdrops
- [x] TUI-style and Modern GUI rendered through egui
- [x] Modular Rust UI/styles (disable unused modules)
- [x] Cheatsheets (`F11`)
- [x] Clipboard image paste (`Ctrl+Alt+V`)
- [x] First-run onboarding system: TUI default, "Getting Started" as a learning guide (not only a keybinding sheet), configurable first-run defaults

## Fast Mode preview

- [x] In-place math rendering (inline and display)
- [x] `HeightMap` line geometry without overlap
- [x] Subfigures, `booktabs` tables, theorem callouts
- [x] Bibliography rendering
- [x] Equation numbering from `\label`
- [ ] Fast Mode "Page View" sub-mode: side-by-side / single page, page and column breaks, no line numbers
- [x] Rendered symbols in autocomplete, searched by name or synonym; citations, labels, files and own commands of the project
- [ ] Snippet preview in autocomplete

## Build pipeline

- [x] Out-of-source builds under `%LOCALAPPDATA%\texterm\build\<project_hash>\`
- [x] Only `<main>.pdf` copied back; clean folder for OneDrive/iCloud/Git
- [x] Multi-engine recipes (`pdflatex`, `lualatex`, `xelatex`, `bibtex`, `biber`, `latexmk`)
- [x] Conditional `biber`/rerun pass skipping
- [x] Precompiled `.fmt` preamble
- [x] TikZ externalization
- [x] Granular Draft Run (`F6`): exclude images, tables, listings, references
- [x] TeX Live 2026 local matrix: 16/16 integration tests (Windows)
- [x] "Incremental" continuous LaTeX compilation (Compile on save + auto-save; debounced)

## PDF viewer and SyncTeX

- [x] PDFium-based viewer
- [x] Single-page and continuous scroll
- [x] Text selection
- [x] Theme-synced duotone recoloring and transparency
- [x] Double-click bidirectional word-level SyncTeX
- [x] Background page prefetching
- [x] PDF viewer in a separate window (multi-monitor)
- [x] One word-alignment engine for both SyncTeX directions, measured against real TeX
- [x] Clickable `hyperref` links (`Alt+Left` goes back)

## Project tools

- [x] Local snapshot-based version history (`File -> Save Version...`, `Ctrl+Alt+S`)
- [x] Version History modal (`File -> Version History...`)
- [x] Drag-and-drop figure from project tree / file explorer into `.tex`, formatted
- [x] Table generator (including merged cells; reads an existing table and spreadsheet rows)
- [x] Equation generator / visual equation builder
- [x] Offline spell check (lazy-loaded dictionaries, multi-language)
- [ ] Offline grammar check
- [x] Symbol palette (view over the same symbol/snippet database as autocomplete)

## Modules

- [x] AI Chat (`F9`): opt-in, off by default, local Ollama, zero telemetry
- [ ] AI inline completion: the same API as the chat is in place; needs testing with real models
- [x] Git source control (`F10`): status bar, Porcelain v1 staging/commit, buffer history restore with simplified and advanced controls
- [x] Self-hosted collaboration (`texterm serve`): `yrs` CRDT over WebSocket, loopback/Tailscale, host-compiled PDF streaming, margin comments (`StickyIndex`), no web client, no third-party relay
- [ ] Track changes (suggest-only mode, second `yrs::Doc`, host-enforced)
- [x] Chat (ephemeral, size/rate-limited, not persisted in CRDT)
- [x] At-mention in comments and chat; new comments and replies are announced
- [ ] SQLite persistence for collaboration sessions
- [x] Zotero search (local `.bib` indexing, Zotero Desktop bridge `127.0.0.1:23119`, Web API v3). Tested against a mock server only
- [ ] Zotero library sync
- [x] Literature / BibTeX tools (arXiv and Crossref search, DOI and arXiv numbers, automated BibTeX formatting)
- [ ] Semantic Scholar search
- [x] Templates gallery (11 templates; a file or folder in `templates` adds one)
- [x] Typst PDF compiler (external `typst`), with word jumps
- [ ] Typst FAST mode
- [x] Markdown PDF compiler (external `pandoc`), with word jumps
- [ ] Markdown FAST mode (with simplified CSS formatting)

## Platform and distribution

- [x] Windows x64 tested
- [ ] Linux verified matrix (all TeX tests but one passed on Ubuntu 24.04 with TeX Live 2023; no manual test on a real desktop)
- [ ] macOS verified matrix
- [ ] Code signing (SmartScreen)

## Bug hunting / Detailed testing

Waiting for the complex features to be implemented. I will probably ask AI to make like:

- a 500 items list of things to test manually for workflow and daily things 
- another big list of things to try to break and improve
- an AI-driven bug-hunting 
