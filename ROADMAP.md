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
- [x] More interface styles, with neutral names; a TOML file adds another
- [x] Color emoji in every text, drawn with the emoji font of the system
- [x] Interface sounds, synthesized; off by default
- [x] Modular Rust UI/styles (disable unused modules)
- [x] Cheatsheets (`F11`)
- [x] Clipboard image paste (`Ctrl+Alt+V`)
- [x] First-run onboarding system: TUI default, "Getting Started" as a learning guide (not only a keybinding sheet), configurable first-run defaults

## Fast Mode preview

- [x] In-place math rendering (inline and display)
- [x] `HeightMap` line geometry without overlap
- [x] Subfigures, `booktabs` tables, theorem callouts
- [x] Bibliography rendering
- [x] Several pictures in one figure, all citation commands, declared theorems, contents of multi-file projects
- [x] Resizable live preview strip
- [x] The drawing at the cursor (TikZ, CeTZ) opened in another program, and back
- [x] Equation numbering from `\label`
- [x] Fast Mode "Page View": on a sheet in place of the code or beside it, with the page and column breaks of the text and no line numbers
- [ ] Page View closer to the print: the page breaks of the last compiled PDF (from SyncTeX), its margins and paper size, and floats where TeX puts them
- [x] Rendered symbols in autocomplete, searched by name or synonym; citations, labels, files and own commands of the project
- [x] Markdown in Fast Mode: headings, lists, tasks, quotes, tables, code, formulas, notes and citations

## Build pipeline

- [x] Out-of-source builds under `%LOCALAPPDATA%\texterm\build\<project_hash>\`
- [x] Only `<main>.pdf` copied back; clean folder for OneDrive/iCloud/Git
- [x] Multi-engine recipes (`pdflatex`, `lualatex`, `xelatex`, `bibtex`, `biber`, `latexmk`)
- [x] Conditional `biber`/rerun pass skipping
- [x] Precompiled `.fmt` preamble
- [x] TikZ externalization
- [x] Automatic engine and bibliography program, chosen by reading the document (no Perl)
- [x] Granular Draft Run (`F6`): exclude images, tables, listings, references
- [x] TeX Live 2026 local matrix: 16/16 integration tests (Windows)
- [x] "Incremental" continuous compilation (Compile on save + auto-save; debounced), in LaTeX, Typst and Markdown

## PDF viewer and SyncTeX

- [x] PDFium-based viewer
- [x] Single-page and continuous scroll
- [x] Text selection
- [x] Theme-synced duotone recoloring and transparency
- [x] Double-click bidirectional word-level SyncTeX
- [x] Background page prefetching
- [x] PDF viewer in a separate window (multi-monitor), borderless, drawn by itself
- [x] One word-alignment engine for both SyncTeX directions, measured against real TeX
- [x] Beamer slides, measured with real TeX
- [x] Scroll bar, page number field, jump color
- [x] Clickable `hyperref` links (`Alt+Left` goes back)

## Project tools

- [x] Local snapshot-based version history (`File -> Save Version...`, `Ctrl+Alt+S`)
- [x] Version History modal (`File -> Version History...`)
- [x] Drag-and-drop figure from project tree / file explorer into the document, formatted
- [x] Table generator like a spreadsheet (merged cells; reads and writes LaTeX, Typst, Markdown and spreadsheet rows), with a tab for matrices
- [x] Equation generator / visual equation builder
- [x] Offline spell check (lazy-loaded dictionaries, multi-language)
- [x] Offline grammar check
- [x] Outline of the document across its files, and a selection moved to a file of its own
- [x] Checks between files: references and citations that nothing defines, missing packages added with one click
- [x] Import from and export to Word, LibreOffice, HTML and others, with Pandoc, listing what did not cross
- [x] Symbol palette (view over the same symbol/snippet database as autocomplete)

## Modules

- [x] AI Chat (`F9`): opt-in, off by default, local Ollama, zero telemetry
- [x] The AI explains an error and corrects it; every suggestion is a comparison, written only when accepted. Tested against a mock server only
- [x] AI inline completion: several lines, Tab, word by word, following word wrap. Tested against a mock server only
- [x] People with access to the repository, on GitHub, GitLab, Gitea and Forgejo: list, invite, remove. Tested against mock servers only
- [x] Git source control (`F10`): status bar, Porcelain v1 staging/commit, buffer history restore with simplified and advanced controls
- [x] Self-hosted collaboration (`texterm serve`): `yrs` CRDT over WebSocket, loopback/Tailscale, host-compiled PDF streaming, margin comments (`StickyIndex`), no web client
- [x] Direct sessions between any two networks, encrypted from end to end (iroh), with a knock at the door; a relay of your own with docker compose
- [x] Only the listed accounts of Tailscale, which is how the login of a university or company enters
- [x] Chat (ephemeral, size/rate-limited, not persisted in CRDT)
- [x] At-mention in comments and chat; new comments and replies are announced
- [x] SQLite persistence for collaboration sessions
- [x] Zotero search (local `.bib` indexing, Zotero Desktop bridge `127.0.0.1:23119`, Web API v3). Tested against a mock server only
- [x] Zotero library sync: one generated `zotero.bib`, asked again only when the library changes. Tested against a mock server only
- [x] Mendeley: search, cite and copy the library, with an application you register. Tested against a mock server only
- [x] Literature / BibTeX tools (arXiv and Crossref search, DOI and arXiv numbers, automated BibTeX formatting)
- [x] Blank projects, and a templates gallery with covers (11 of LaTeX, 4 of Typst, 3 of Markdown; a file or folder in `templates` adds one)
- [x] More templates from a gallery on the internet, checked file by file; the address can be yours
- [x] Typst PDF compiler (external `typst`), with best-effort word jumps. No FAST mode by design: it compiles almost at once, so its own PDF is the preview
- [x] Markdown PDF compiler (external `pandoc`), with GitHub and academic styles or your own, and best-effort word jumps
- [x] Typst and Markdown as modules, each with a switch

## Platform and distribution

- [x] Windows x64 tested
- [x] Installer for Windows and script for Linux, with the programs that are missing; tested in Wine and on Ubuntu 24.04
- [x] `SHA256SUMS.txt` and packages with the same bytes for the same commit and program
- [x] Offline mode, privacy and threat model documented; `NETWORK.md` kept true by a test
- [x] Keys and tokens in the credential store of the system (Windows, macOS, Linux)
- [x] A guard in CI: no connection on opening, memory, size, and the time of a letter
- [x] CI and release on GitHub for Windows, Linux and macOS (written again; the new version has not run there yet)
- [x] The Windows installer on a clean, real machine
- [ ] Linux on a real desktop, X11 and Wayland
- [ ] macOS: a package is built, and nobody has opened it on a real Mac
- [ ] Code signing (SmartScreen) and MSIX
- [ ] AI, Zotero, Mendeley, GitHub, GitLab and Gitea with real models and accounts
- [ ] OAuth of Mendeley with a real account and a registered application (so far only a mock server)
- [ ] OAuth for GitHub, GitLab, Gitea and Forgejo: sign in through the browser, in place of a pasted personal token
- [ ] OAuth for Zotero, in place of a pasted key
- [ ] A direct session between two homes, through the public relay
- [x] Suggested changes, through Git or in a session, written only when someone accepts

## Bug hunting / Detailed testing

- [x] A monkey that presses keys and clicks at random over the whole program, and tests with broken settings, a full disk and broken PDFs
- [x] A long list of daily tasks, followed by hand on each system (625 tests in windows 10 2H22)
- [x] Help: Getting Started, shortcut and snippet cheatsheets, interface and PDF help, and the writing helper
- [ ] v0.6.2-beta.1 with real user reports and discussions
- [ ] release in bigger platforms
