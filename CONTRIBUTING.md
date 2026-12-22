# Contributing

texterm is alpha software. Focused bug reports, reproducible TeX examples, documentation corrections, and small pull requests are welcome.

Before a large change, open an issue describing the user problem and proposed scope. For bugs, include the app version, operating system, steps, expected and actual behavior, and a minimal example. Use the engine compatibility template for TeX toolchain failures. Remove private research, credentials, and personal paths from attachments and logs.

## Development

Install Rust and the TeX tools needed for your recipe. Build with `cargo build --release --locked`; Windows PDF viewing also needs the x64 `pdfium.dll` beside the executable.

Follow the repository's AGENTS.md instructions, which also map the crates. Preserve both TUI and Modern GUI behavior, use character-safe text operations, and avoid adding dependencies without agreement. Add meaningful tests for behavioral changes, including `ç ã é` and an emoji when changing text positions or editing.

Before submitting, run:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Describe what changed, why, validation results, and remaining limitations. For engine changes, include the TeX distribution and version, recipe, engine/tool versions, and real integration-test results; distinguish mocked tests from actual TeX runs. Keep Cargo.lock synchronized when changing Cargo.toml because CI uses locked builds.

Document only implemented and tested behavior. Keep headless benchmark memory separate from GUI memory and report hardware, build profile, and comparison methodology. AI-assisted contributions are welcome; contributors remain responsible for reviewing and testing their submissions.

Contributions are provided under both the [MIT License](LICENSE) and the [Apache License 2.0](LICENSE-APACHE). Recipients may choose either license.
