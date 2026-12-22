---
name: rust-check
description: Run fmt, clippy (-D warnings), and cargo test with compact diagnostics.
---

Run at the repository root after every change:
1. `cargo fmt --all`
2. `cargo check`

Run only at the end of a stage, before pushing:
3. `cargo clippy --all-targets -- -D warnings`
4. `cargo test`

Omit successful compilation lines; group any warnings/errors strictly by `file:line` and fix them in one batch.
