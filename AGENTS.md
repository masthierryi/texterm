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
| `crates/core` | Files, settings, texts (`i18n`), themes, history, project, LaTeX rules. |
| `crates/editor` | Buffers, editing, Vim, snippets, keybinds, the LaTeX compiler, SyncTeX. |
| `crates/services` | Collaboration, Git and AI. Everything that talks to other programs. |
| `crates/interface` | Panels, dialogs, styles, the FAST preview, the PDF viewer. |
| `src` | The program. `app.rs` runs each frame; `src/app/` holds one file per subject. |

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
