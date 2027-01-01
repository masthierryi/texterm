# Contributing

texterm is beta software. Focused bug reports, small documents that reproduce a problem, corrections to the documentation and small pull requests are welcome.

Before a large change, open an issue describing the user's problem and the proposed scope. The [roadmap](ROADMAP.md) and [scope](docs/en/scope.md) describe what is planned and what is outside the project.

## The code

Read [the architecture](docs/en/architecture.md) first. It also identifies which files to change when adding a command, symbol, module or style.

- **Keep the core readable.** Prefer existing code. Consider a library when a clear implementation would take more than about 200 lines, and check its license against `deny.toml`.
- **Use plain data and free functions.** Introduce an abstraction when a third use demonstrates the need.
- **Keep one implementation.** Remove the old path in the same change. Avoid dead code, `TODO` comments and unused options.
- **Respect the line budget.** `tools/loc.py --check` enforces the limit. Explain any proposed increase in the pull request.
- **Write code and documentation in English.** User documentation in `docs/en` has a Portuguese counterpart with the same name in `docs/pt`. Update both. Start each file by describing the problem, approach, inputs and outputs. Use comments to explain why.
- **Measure optimizations.** Record the before and after results and the command used. Describe the simple implementation and the reason for the faster one in a comment.
- **Use character positions.** Test text handling with `ç ã é` and an emoji.
- **Translate interface text.** Use `tr("…")` for short, formal English text and add the Portuguese translation to `crates/core/locales/pt-BR.toml`. A test checks for missing translations.
- **Preserve interface parity.** TUI and graphical styles must offer the same features.
- **Route network requests through `network.rs`.** Start requests from a user action and document them in [NETWORK.md](NETWORK.md). Tests check network access, and `bench/guard.py` checks runtime limits.
- **Store credentials through `vault.rs`.** Keep keys and tokens out of files, logs and addresses.
- **Version settings formats.** Raise the `schema_version` when changing a settings format so the migration code can preserve the previous file.

## Before sending

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace -- --test-threads=1
python3 tools/loc.py --check
python3 tools/gallery.py --check
python3 tools/styles.py --check
```

If `Cargo.lock` changes, also run `cargo deny check` and regenerate the notices:

```sh
python3 tools/notices.py
```

The default tests require no TeX installation, window or network. Changes to the build or PDF jumps also need tests with the real programs:

```sh
cargo test --locked --workspace -- --ignored engine
cargo test --locked -p texterm-interface --release jumps_find_the_exact_word -- --ignored --nocapture
cargo test --locked -p texterm-interface --release words_are_paired_without_any_map -- --ignored --nocapture
```

Run the jump accuracy tests before and after changes to word alignment or PDF accuracy. The ignored tests require the relevant TeX, Typst, Pandoc and Pdfium installations.

Describe what changed, why, how it was verified and what remains. Identify which checks used real programs and which used test substitutes.

AI-assisted contributions are welcome. Contributors are responsible for reading and testing their submissions.

Do not attach private research, credentials or invites. Follow [SECURITY.md](SECURITY.md) to report a security problem privately.

## A release

1. Ensure the version in `Cargo.toml` (`[workspace.package]`), the README and the top of `CHANGELOG.md` agree.
2. Create and push `v<version>`. The [release workflow](.github/workflows/release.yml) checks the tag against the workspace version, runs tests, builds and packages the program, and publishes the artifacts with `SHA256SUMS.txt`.
3. Install the release in a clean virtual machine for each system and follow the [tutorial](docs/en/tutorial.md).

`packaging/package.sh` builds the same packages locally. It fixes names, dates and file order for reproducible packaging with the same inputs.

Contributions are provided under both the [MIT License](LICENSE) and the [Apache License 2.0](LICENSE-APACHE). Recipients may choose either.
