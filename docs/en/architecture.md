# Architecture

The core is meant to be read in a weekend. Start with `src/app.rs`, `buffer.rs`, `highlight.rs`,
`runner.rs` and `parser.rs`: they are the way of a key to the screen and of a save to the PDF. Each
file opens by saying what it solves, the idea, what goes in and what comes out.

## The layers

```mermaid
flowchart TD
    app["<b>texterm</b> (src)<br>the frame, the keys, the actions"] --> interface
    interface["<b>interface</b><br>panels, styles, Fast Mode, PDF viewer"] --> services
    services["<b>services</b><br>sessions, Git, AI, references, vault, conversion"] --> editor
    editor["<b>editor</b><br>text, Vim, snippets, build, SyncTeX, proofreading"] --> core
    core["<b>core</b><br>files, settings, themes, history, modules, network"]
    style app fill:#3067f0,color:#fff,stroke:none
    style interface fill:#7a4fd0,color:#fff,stroke:none
    style services fill:#1a7f64,color:#fff,stroke:none
    style editor fill:#b8651b,color:#fff,stroke:none
    style core fill:#5c5c5c,color:#fff,stroke:none
```

Each layer uses only the ones below it. The heavy dependencies stay where they are used: `yrs`,
`rusqlite` and `iroh` in `services`; PDFium and `resvg` in `interface`. Changing a panel does not
compile the editor again.

Plain data and free functions. An abstraction only exists when the third case appears. Three were
left: `UiStyle`, what an interface style paints, with the terminal and the graphical ones as its two
painters; `Layer`, what a style package draws a piece with; and `Panel`, a window of the Insert menu. `tools/loc.py --check` measures the lines of each module and
fails over the limit: raising it is a decision that shows in the review.

## A frame

```mermaid
sequenceDiagram
    participant S as System
    participant A as Texterm (app.rs)
    participant T as Background threads
    S->>A: keys, mouse, a file changed
    T-->>A: channels: build, PDF, Git, network
    A->>A: the key becomes an Action (input.rs)
    A->>A: apply_edit changes the rope of the text
    A->>S: draws only what is in sight
    A->>T: asks for new work
```

- **One owner.** `Texterm` has all the state. A screen gives back an `Action`; who fulfills it is in
  `src/app/`, one file for each subject.
- **Nothing waits on the screen.** Builds, pages, Git and the network run outside and answer through
  channels. Without news there is no new frame, and the idle program does not use the processor.
- **The keys arrive before egui.** It answers to any Ctrl with C, X or V as copy and paste;
  `keys.rs` stays between the window and it, and keeps the ones that are shortcuts of ours.
- **One table.** Shortcut, menu, palette and cheatsheet read the same list (`keybinds.rs`): none of
  them can lie.

## The text

`DocumentBuffer` keeps a `Rope` ([ropey](https://docs.rs/ropey)). Copying the rope is almost free,
so **undo keeps the whole rope**, and a background thread reads a copy while one types. Everything
that changes the text goes through `apply_edit`. Positions are characters, never bytes; the tests
use `ç ã é` and emoji.

The screen shows a **projection** of the text (`folding.rs`): folds and blocks of Fast Mode are gaps
between the lines. Only the lines in sight are measured, and each is kept until it changes.

What crosses files is in `survey.rs`: one walk through the project, in reading order, gives the
outline and what no file defines.

## Fast Mode

`parser.rs` cuts the document into blocks; `renderer.rs` measures and draws each one in the place of
the lines it came from; `math.rs` composes the formulas with the MATH table of the font. It is not
TeX: what is not recognized appears as it was written. A block that did not change goes from the old
cache to the new one without being read or copied. LaTeX and Markdown arrive at the same kinds of
block. The **page view** is the same drawing on a sheet.

## Building

```mermaid
flowchart LR
    text[Document] --> detect["detect.rs<br>engine and bibliography"]
    recipe[recipes.toml] --> runner
    detect --> runner["runner.rs<br>its own folder, passes<br>until TeX stops asking"]
    runner -->|log| diagnostics["diagnostics.rs<br>problems with a line"]
    runner -->|whole PDF| copy[Copy to the project]
    runner --> map[SyncTeX]
    map --> alignment["alignment.rs<br>word by word"]
    style runner fill:#3067f0,color:#fff,stroke:none
    style alignment fill:#1a7f64,color:#fff,stroke:none
```

It compiles outside the project, in one folder for each document, and only the PDF comes back. The
format of the preamble (`.fmt`) and the TikZ pictures can be kept. Stopping takes down the whole
group of processes. `typst` stays open between one build and the next (`typst watch`).

**Jumps.** SyncTeX gives lines and boxes, not words. `alignment.rs` reads the whole page and pairs
it with the text as who compares two files, so the tenth copy of a word leads to the tenth. Typst
and Markdown have no map, and only the words count.

## Modules

`modules.rs` is a set of bits and a table. `config.has(Module::Git)` is the only question the rest
asks: a sleeping module opens no thread, watches no file, loads no dictionary and does not appear.
At least one format stays awake.

## What the AI or another person writes

A suggestion never touches a document. It becomes a comparison (`diff_view.rs`), and only **Accept**
writes it, as one edit. That is one path for the AI (`proposals.rs`), for a suggested change
(`suggestions.rs`), for Git and for a file another program changed.

## Session

```mermaid
flowchart LR
    A[Host: editor] <-->|local WebSocket| S["texterm serve<br>another process"]
    S <-->|WebSocket, Tailscale| B[Guest]
    S <-->|"iroh tunnel (peer.rs)"| C[Guest, anywhere]
    S <--> D[(session.db<br>SQLite)]
    S --> P[Project folder]
    style S fill:#3067f0,color:#fff,stroke:none
```

The text is a CRDT ([yrs](https://docs.rs/yrs)): two simultaneous edits join without a conflict. The
database keeps one row for each file and writes only the one that changed. PDFs stay outside it,
named by their SHA-256. Invites and the chat are never written. The role of each guest is checked on
each message ([threat model](security.md)).

`peer.rs` is a tunnel and nothing else: each connection of a guest becomes a stream of iroh and
arrives at the session, which keeps listening only to itself. So a direct session has the same
invites, roles and limits as any other.

## Network, secrets and personal data

One door for each, so checking the promise is reading one file:

| | |
| --- | --- |
| `network.rs` | Every request passes here, and offline mode refuses it here. A test fails when a file reaches the network without it, or an address is missing from `NETWORK.md` |
| `vault.rs` | Keys and tokens, in the credential store of the system. A `Secret` prints as `[REDACTED]` |
| `privacy.rs` | Every log shown or written |

## Interface styles

Code and TUI are embedded packages in `crates/interface/data/code/` and
`crates/interface/data/tui/`. Optional styles live separately in `styles/<id>/`;
`tools/styles.py` builds their ZIPs. Both use the same package reader and painter
in `crates/interface/src/ui/styles/package/`. Keep colors in themes, placement in
`layout.toml`, drawing in `paint.toml`, and measurements in `look.toml`.
See [RICING.md](../../RICING.md) for the package format.

## Adding something

| To add | Change |
| --- | --- |
| A command | `Action`, a line in `KEYS` (`keybinds.rs`) and a case in `action` (`input.rs`) |
| A window of the Insert menu | A file in `ui/tools/` with a `Panel` |
| A symbol | A line in `crates/core/data/symbols.txt` |
| An environment of Fast Mode | The name in `BLOCKS` and a case in `environment` (`parser.rs`) |
| A rule of the automatic choice | A case in `detect.rs`, with a test |
| A grammar rule | A line in `crates/editor/data/grammar.txt` |
| A module | A line in `LIST` (`modules.rs`) |
| A language of the interface | `crates/core/locales/<code>.toml` and a line in `SHIPPED` (`i18n.rs`) |
| An interface style | A folder in `styles/`, then `tools/styles.py` ([format](https://github.com/masthierryi/texterm/blob/main/RICING.md)) |
| What a style can draw | A kind of layer in `ui/styles/package/paint.rs`, or a setting in `package.rs`, never a condition with the name of a style |
| A template of the gallery | A folder in `gallery/`, then `tools/gallery.py` |

## Tests

`cargo test` runs without TeX, a screen or a network: the whole program is built without a window
and receives events. The ones marked `#[ignore]` ask for real programs or measure:

```sh
cargo test                                          # everything that does not depend on the computer
cargo test -- --ignored engine                      # real TeX, Typst and Pandoc
cargo test -- --ignored the_monkey                  # random keys and clicks
cargo test --release frame_speed -- --ignored --nocapture
cargo build --profile dist
python3 bench/guard.py target/dist/texterm examples/thesis_benchmark   # network, memory, processor, size
```
