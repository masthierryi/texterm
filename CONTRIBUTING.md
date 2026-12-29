# Contributing

texterm is alpha software. Focused bug reports, small documents that reproduce a problem, corrections to the documentation and small pull requests are welcome.

Before a large change, open an issue that describes the problem of the user and the proposed scope. The [roadmap](ROADMAP.md) and the [scope](docs/en/scope.md) say what is planned and what is deliberately out.

## The code

Read [the architecture](docs/en/architecture.md) first; it also says which file to change to add a command, a symbol, a module or a style.

- **Less code is better code.** Solve it with what is there. A library enters only when writing it clearly would take more than about 200 lines, and its license must pass `deny.toml`.
- **Plain data and free functions.** An abstraction appears with the third case, not with the first.
- **One way of doing each thing.** Whoever adds the new way deletes the old one in the same commit. No dead code, no `TODO`, no option that nobody uses.
- **`tools/loc.py --check` is a budget.** Raising the limit is a decision to defend in the pull request.
- **Everything in English:** names, comments and documentation. The pages for who uses the program, in `docs/en`, have a Portuguese version of the same name in `docs/pt`: a change goes to both. Each file opens with what it solves, the idea, what goes in and what comes out. A comment says why.
- **"Faster" needs a number:** before, after and the command that measured it. The simple version and the reason for the other one go in a comment.
- Positions in a text are characters, never bytes. Test with `ç ã é` and an emoji.
- Texts of the interface go through `tr("…")`, in English, with the Portuguese in `crates/core/locales/pt-BR.toml`. A test fails when one is missing. They are formal and short.
- The TUI and the graphic styles have the same features.
- **A new use of the network** passes through `network.rs`, starts from a click, and is told in `NETWORK.md`. A test and `bench/guard.py` check it.
- **A key or a token** goes through `vault.rs`, never to a file, a log or an address.
- Files the user writes have a `schema_version`. Changing the format means raising it.

## Before sending

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 tools/loc.py --check
python3 tools/gallery.py --check         # if gallery/ changed
cargo deny check                       # if Cargo.lock changed
python3 tools/notices.py               # if Cargo.lock changed: writes THIRD_PARTY_NOTICES.md
```

The tests need no TeX, no window and no network. A change to the build or to the jumps also needs the real programs:

```sh
cargo test --workspace -- --ignored engine        # with TeX Live
cargo test -p texterm-interface --release accuracy -- --ignored --nocapture
```

Say what changed, why, how it was verified and what remains. Tell apart what ran with real programs from what ran with imitations.

AI-assisted contributions are welcome. Whoever sends one is responsible for having read and tested it.

Do not attach private research, credentials or invites. Report a security problem as [SECURITY.md](SECURITY.md) says, not in an issue.

## A release

1. The version in `Cargo.toml` (`[workspace.package]`), the README and the top of `CHANGELOG.md` agree.
2. `git tag v<version>` and push the tag. `.github/workflows/release.yml` refuses a tag that is not the version, tests, builds, packages, installs and removes the program, and publishes the files with `SHA256SUMS.txt`.
3. Install it once by hand in a clean virtual machine of each system, and follow the [tutorial](docs/en/tutorial.md).

`packaging/package.sh` makes the same packages on your computer. Given the same commit and the same program, the bytes are the same: names, dates and order are fixed.

Contributions are provided under both the [MIT License](LICENSE) and the [Apache License 2.0](LICENSE-APACHE). Recipients may choose either.
