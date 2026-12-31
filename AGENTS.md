# AGENTS.md — texterm

## Token Budget
- Read `docs/en/architecture.md` first: it is the map. Do not read `docs/archive/`, `docs/pt/`, `CHANGELOG.md`, `Cargo.lock`, `THIRD_PARTY_NOTICES.md` or `target/` unless asked.
- Find code with `rg -n` first; read only matched line ranges.
- Batch all edits, then verify once at the end.
- New features get their own module. Never grow `src/app.rs`.

## Style
- Complexity is the enemy. The core must be readable in a weekend; `tools/loc.py --check` keeps the size.
- Plain data and free functions. An abstraction needs three uses. One way of doing each thing: delete the old one in the same commit.
- Prefer up to 200 clear lines to a library. No dead code, `TODO` or option that nobody uses.
- Identifiers, comments and `docs/en` in English; `docs/pt` has the pages for who uses the program, with the same names. Each file opens with what it solves, the idea, what goes in and what comes out.
- An optimization says the simple version, why this one is faster and the measured gain.
- Texts of the interface are formal, short and in the infinitive or third person; no jokes, no "you".
- Fix the shared cause of a bug, not each symptom.
- Never change `LIMIT` in `tools/loc.py`. If a change does not fit, stop and ask.
- Never compress code or delete tests or comments to save lines.

## Where Things Live
Each crate uses only the ones above it, and re-exports them, so `crate::` paths work everywhere.

| Crate | Contents |
| --- | --- |
| `crates/core` | Files, settings, texts (`i18n`), themes, history, project, the format of each file (`format.rs`) and its rules. |
| `crates/editor` | Buffers, editing, Vim, snippets, keybinds, the compiler (LaTeX, and Typst and Markdown in `runner/markup.rs`), SyncTeX. |
| `crates/services` | Collaboration, Git, AI, references, keys (`vault.rs`) and conversion. Everything that talks to other programs. |
| `crates/interface` | Panels, dialogs, styles, the FAST preview, the PDF viewer. |
| `src` | The program. `app.rs` runs each frame; `src/app/` holds one file per subject. |

One file adds one thing:

| To add | Create |
| --- | --- |
| A window of the Insert menu | A file in `crates/interface/src/ui/tools/` that implements `Panel`, and a line in `open` |
| A command | An `Action`, a line in `KEYS` of `keybinds.rs` and a case in `action` of `src/app/input.rs`. Menu, palette and cheatsheet follow |
| A module that can sleep | A line in `LIST` of `crates/core/src/modules.rs`; ask with `config.has(Module::…)` |
| A symbol | A line in `crates/core/data/symbols.txt` |
| A template | A `.tex`, `.typ` or `.md` file in `crates/interface/data/templates/`, its first page as a small PNG in `covers/`, and its name in `SHIPPED` |
| A rule of the automatic recipe | A case in `crates/editor/src/compiler/detect.rs`, with a test |
| What a format writes for bold, a figure, a citation… | A case in `crates/editor/src/editor/syntax.rs` or `pieces.rs` |
| An environment that Fast Mode draws | Its name in `BLOCKS` and a case in `environment`, in `preview/parser.rs` |
| A language | `crates/core/locales/<code>.toml`, and a line in `SHIPPED` of `i18n.rs` |
| A color theme | A Zed `.json` in `crates/core/data/themes/` with its license, and a line in `SHIPPED` of `theme/zed.rs` |
| An icon | A line in `crates/interface/data/icons/line.txt` |
| A tool window button | A `Tool` in `left_bar` or `right_bar` of `src/app/shell.rs` |
| An interface style | A folder in `styles/`, as `RICING.md` says, then `python3 tools/styles.py`. Inspect with the ignored `capture_style_pictures` test in `RICING.md` |
| What a style can draw | A layer in `styles/package/paint.rs` or a setting in `styles/package.rs`; never a condition with the name of a style |
| A template of the gallery | A folder in `gallery/`, then `python3 tools/gallery.py` |
| A grammar rule | A line in `crates/editor/data/grammar.txt` |

Terms: *style* is the interface (Orchard, TUI…), *theme* its colors, *layout* the places of the panels; *compile* is the action, *compiler* the program, *Source* and *Fast* the two modes. The look of the PDF of Markdown is its *appearance*.
Texts: write English and show it through `tr("…")`; a test fails when Portuguese lacks it.
Jumps: `alignment.rs` pairs the words, and `pdf_viewer/accuracy.rs` measures them with real TeX, Typst and Pandoc. Run it before and after touching either. Typst and Markdown have no SyncTeX map: `Index::without_map` pairs `alignment::words_of` the source with the words of the PDF, so their jumps are best effort.
Network: every request goes through `crates/core/src/network.rs`, starts from a click and is in `NETWORK.md`; every log goes through `privacy::redact`; every key through `vault.rs`, as a `Secret`.
Suggestions: what the AI or another person proposes opens as a comparison (`src/app/proposals.rs`). Nothing but Accept writes it.
Settings files: a changed format raises its `SCHEMA`; `files/schema.rs` makes the backup.
Formats: ask `Format::of(path)` what a file is, never its extension, and dim what the format does not have. A text of the interface names LaTeX only when it is about LaTeX.
Windows: the PDF window is a deferred viewport (`src/app/pdf_window.rs`). It draws by itself from `Contents`, without the main window.

The graphical styles (not `is_terminal`) draw what is around the panes in `ui/shell.rs` and `src/app/shell.rs`. Colors: `frame` is behind the panes, `panel` is a tool window, `bg` is the editor, and `soft` is secondary text.

Test helpers used by another crate go behind `#[cfg(any(test, feature = "testing"))]`.

## Definition of Done
- Every prompt: `cargo fmt --all --check` and `cargo check` pass.
- End of a stage, before pushing: `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `python3 tools/loc.py --check` pass.
- `Cargo.lock` changed: `cargo deny check` passes and `python3 tools/notices.py` was run.
- No new dependency unless the prompt names it. List every added crate and why.
- Never index or slice strings by byte offset from UI/char positions; use char-safe helpers and test with `ç ã é` and an emoji.
- Never claim a feature in `README.md` or docs that is not implemented and tested.
- Finish with a summary of at most 10 lines: files changed, tests added, net code lines (`tools/loc.py` before and after, explaining any growth), anything skipped. A per-ID status table asked by the prompt does not count.

## Hard Technical Invariants
- **egui 0.36.2 RwLock Deadlock:** Never call `ctx.load_texture`, `ctx.fonts_mut`, `ctx.set_fonts`, or `ctx.set_pixels_per_point` inside `ctx.data_mut(...)` or `ctx.fonts(...)` closures.
- **UI Parity (`UiStyle`):** Both `TUI` and the graphical styles render on `egui` via `UiStyle`. Preserve resize dividers and floating card spacing.
- **Locked CI Builds:** GitHub Actions runs with `--locked`. Whenever `Cargo.toml` changes, run `cargo test` so `Cargo.lock` stays synced.
