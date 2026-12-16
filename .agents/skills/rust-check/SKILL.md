---
name: rust-check
description: Run fmt, clippy (-D warnings), and cargo test with compact diagnostics.
---

Run in order at the repository root:
1. `cargo fmt`
2. `cargo check`
3. `cargo clippy --all-targets -- -D warnings`
4. `cargo test`
Omit successful compilation lines; group any warnings/errors strictly by `file:line` and fix them in one batch.
