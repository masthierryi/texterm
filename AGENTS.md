# AGENTS.md — texterm

## Token Budget
- Never read `HANDOFF.md`, `docs/`, `CHANGELOG.md`, `Cargo.lock`, or `target/` unless explicitly requested.
- Find code with `rg -n` first; read only matched line ranges.
- Batch all edits, then verify once at the end.
- New features get their own module. Never grow `src/app.rs`.

## Where Things Live
Each crate uses only the ones above it, and re-exports them, so `crate::` paths work everywhere.

| Crate | Contents |
| --- | --- |
| `crates/core` | Files, settings, texts (`i18n`), themes, history, project, the format of each file (`format.rs`) and its rules. |
| `crates/editor` | Buffers, editing, Vim, snippets, keybinds, the compiler (LaTeX, and Typst and Markdown in `runner/markup.rs`), SyncTeX. |
| `crates/services` | Collaboration, Git and AI. Everything that talks to other programs. |
| `crates/interface` | Panels, dialogs, styles, the FAST preview, the PDF viewer. |
| `src` | The program. `app.rs` runs each frame; `src/app/` holds one file per subject. |

One file adds one thing:

| To add | Create |
| --- | --- |
| A window of the Insert menu | A file in `crates/interface/src/ui/tools/` that implements `Panel`, and a line in `open` |
| A symbol | A line in `crates/core/data/symbols.txt` |
| A template | A `.tex`, `.typ` or `.md` file in `crates/interface/data/templates/`, its first page as a small PNG in `covers/`, and its name in `SHIPPED` |
| A rule of the automatic recipe | A case in `crates/editor/src/compiler/detect.rs`, with a test |
| What a format writes for bold, a figure, a citation… | A case in `crates/editor/src/editor/syntax.rs` or `pieces.rs` |
| An environment that Fast Mode draws | Its name in `BLOCKS` and a case in `environment`, in `preview/parser.rs` |
| A language | `crates/core/locales/<code>.toml`, and a line in `SHIPPED` of `i18n.rs` |
| A color theme | A Zed `.json` in `crates/core/data/themes/` with its license, and a line in `SHIPPED` of `theme/zed.rs` |
| An icon | A line in `crates/interface/data/icons.txt` |
| A tool window button | A `Tool` in `left_bar` or `right_bar` of `src/app/shell.rs` |
| An interface style | A file in `crates/interface/src/ui/styles/`, or a `.toml` in the user's `styles` folder |

Texts: write English and show it through `tr("…")`; a test fails when Portuguese lacks it.
Jumps: `alignment.rs` pairs the words, and `pdf_viewer/accuracy.rs` measures them with real TeX, Typst and Pandoc. Run it before and after touching either. Typst and Markdown have no SyncTeX map: `Index::without_map` pairs `alignment::words_of` the source with the words of the PDF, so their jumps are best effort.
Formats: ask `Format::of(path)` what a file is, never its extension, and dim what the format does not have. A text of the interface names LaTeX only when it is about LaTeX.
Windows: the PDF window is a deferred viewport (`src/app/pdf_window.rs`). It draws by itself from `Contents`, without the main window.

The graphical style (`has_shell`) draws what is around the panes in `ui/shell.rs` and `src/app/shell.rs`. Colors: `frame` is behind the panes, `panel` is a tool window, `bg` is the editor, and `soft` is secondary text.

Test helpers used by another crate go behind `#[cfg(any(test, feature = "testing"))]`.

## Definition of Done
- Every prompt: `cargo fmt --all --check` and `cargo check` pass.
- End of a stage, before pushing: `cargo clippy --all-targets -- -D warnings` and `cargo test` pass.
- No new dependency unless the prompt names it. List every added crate and why.
- Never index or slice strings by byte offset from UI/char positions; use char-safe helpers and test with `ç ã é` and an emoji.
- Never claim a feature in `README.md` or docs that is not implemented and tested.
- Finish with a summary of at most 10 lines: files changed, tests added, anything skipped.

## Hard Technical Invariants
- **egui 0.36.2 RwLock Deadlock:** Never call `ctx.load_texture`, `ctx.fonts_mut`, `ctx.set_fonts`, or `ctx.set_pixels_per_point` inside `ctx.data_mut(...)` or `ctx.fonts(...)` closures.
- **UI Parity (`UiStyle`):** Both `TUI` and `Modern GUI` render on `egui` via `UiStyle`. Preserve resize dividers and floating card spacing.
- **Locked CI Builds:** GitHub Actions runs with `--locked`. Whenever `Cargo.toml` changes, run `cargo test` so `Cargo.lock` stays synced.
