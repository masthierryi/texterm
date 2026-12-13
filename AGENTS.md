# texterm Project Rules
- All Rust identifiers, comments, docstrings, config keys, and UI strings MUST be in English.
- Route every user-facing UI string through `src/i18n.rs` (`Strings`).
- Write changes directly to disk; never leave `todo!()` or empty stubs.
- Validate all edits with `cargo check` (and `cargo test` when modifying logic/parsers) before finishing.
- Keep final responses minimal: list only modified/created files and build/test status.
- Never perform per-frame disk scans, heavy layout recomputation, or PDF re-rasterization during active splitter drags or resize loops. Reuse cached content until resizing stops.
