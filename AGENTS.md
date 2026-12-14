# texterm Project Rules
- All Rust identifiers, comments, docstrings, config keys, and UI strings MUST be in English.
- Route every user-facing UI string through `src/i18n.rs` (`Strings`).
- Write changes directly to disk; never leave `todo!()` or empty stubs.
- Validate all edits with `cargo check` (and `cargo test` when modifying logic/parsers) before finishing.
- Keep final responses minimal: list only modified/created files and build/test status.
- Never perform per-frame disk scans, heavy layout recomputation, or PDF re-rasterization during active splitter drags or resize loops. Reuse cached content until resizing stops.

## UI Component Reuse Guidelines
- Before any UI work, inspect `src/ui/widgets.rs` and related components in `src/ui/`. Reuse or extend shared helpers instead of creating one-off widget styles.
- Use the standard 1 px theme border for pane separators and splitters. Keep the line visible while idle, hovered, and dragged.
- Use shared tabs with the theme background and 1 px borders on the left, top, and right only. Leave the bottom open. Use the accent color for the active tab's top edge and label.
- Use the status bar and Project Tree outlined action buttons (`widgets::tool` and `widgets::tool_text`) for icon and text actions.
