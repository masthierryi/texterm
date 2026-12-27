<p align="center">
  <img src="assets/logo/logo.jpeg" width="132" alt="texterm logo">
</p>

<h1 align="center">texterm</h1>

<p align="center">
  A native editor for LaTeX, Typst and Markdown, from a quick note to a thesis.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/pure-Rust-f2a516?style=flat-square&logo=rust&logoColor=white">
  <img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-8a5800?style=flat-square">
  <a href="https://github.com/masthierryi/texterm/actions"><img src="https://img.shields.io/badge/CI-see_runs-lightgrey.svg?style=flat-square" alt="CI"></a>
  <a href="COMPATIBILITY.md"><img src="https://img.shields.io/badge/Windows-tested-blue.svg?style=flat-square" alt="Windows tested"></a>
  <a href="COMPATIBILITY.md"><img src="https://img.shields.io/badge/Linux-experimental-lightgrey.svg?style=flat-square" alt="Linux experimental"></a>
</p>

![A chapter in Fast Mode, drawn as it is written](assets/screenshots/fast.png)

**Alpha: `0.6.0-alpha.1`.** Shortcuts and file formats may still change; settings files of an earlier version are converted, with a backup. See the [changelog](CHANGELOG.md).

## Why another editor

- **You see the document while you write it, without compiling.** Fast Mode draws formulas, tables, figures, theorems and citations in the text itself. Put the cursor in one and its code comes back. It can also be a page, beside the code.
- **The PDF and the text are one thing.** Double-click a word on either side to reach the same word on the other, not the same line: 99.8 % of the words land on the exact place, [measured with real TeX](docs/desempenho.md#saltos).
- **Three formats, one way of working.** Menus, shortcuts, snippets, tables, colors and the build follow the open file. `Ctrl+B` writes `\textbf{…}`, `*…*` or `**…**`.
- **It compiles by reading the document.** The engine, the bibliography program and the number of passes are chosen for you, without Perl or `latexmk`. Your own recipes are one file away. Auxiliary files never enter the project folder.
- **It is yours.** Everything in Settings is a text file, reloaded when you save it. Colors, shapes, sides of the panels, keys, snippets, templates, recipes and languages can be changed, and copied to another computer.
- **It stays out of the way.** One binary, no Electron, no account, no telemetry, no request at startup. Parts that you do not use [sleep](docs/configuracao.md#módulos): no thread, no memory, no button.

The core is meant to be read in a weekend. Each file starts by saying what it solves; start with [the architecture](docs/arquitetura.md).

## Install

**Windows x64.** Run `texterm-…-setup.exe` from the [releases](https://github.com/masthierryi/texterm/releases). It needs no administrator and offers the programs that are missing (TeX Live or MiKTeX, Typst, Pandoc, dictionaries), each from its author. Prefer no installer? Extract the `.zip` and run `texterm.exe`.

**Linux x64.** Extract the `.tar.gz` and run `./install.sh`.

The binaries are not signed, so SmartScreen warns once. `SHA256SUMS.txt` comes with each release:

```powershell
Get-FileHash .\texterm-*-setup.exe -Algorithm SHA256
```

**From source**, with a recent stable Rust:

```sh
packaging/linux/libraries.sh             # Debian and Ubuntu
cargo build --release --locked
packaging/pdfium.sh linux-x64 pdfium     # or win-x64; the PDF library goes beside the program
```

## First steps

| Key | |
| --- | --- |
| `F5` | Compile |
| `Ctrl+Shift+V` | Fast Mode |
| `Ctrl+P` · `Ctrl+Shift+P` | Go to a file, section or label · run any command |
| `Alt+S` `Alt+E` `Alt+T` `Alt+R` | Insert a symbol, an equation, a table or a reference |
| `F1` `F2` `F3` `F4` | Hide the left, bottom, top and right sides, as `h j k l` |
| `F7` `F8` | Problems and log · PDF |
| `F9` `F10` | AI assistant · Git |
| `F11` | Every shortcut and snippet |

A [tutorial](docs/tutorial.md) goes from the installation to the first PDF in each format.

## What it does

| Fast Mode | Jumping between text and PDF |
| --- | --- |
| ![Typing a formula in Fast Mode](assets/screenshots/fast-mode.gif) | ![Double clicks between the text and the PDF](assets/screenshots/jumps.gif) |

| | LaTeX | Typst | Markdown |
| --- | --- | --- | --- |
| PDF | automatic, or recipes | `typst` | Pandoc with LaTeX, Typst, WeasyPrint or wkhtmltopdf |
| Compile on save | yes | yes, about 0.12 s | yes |
| Fast Mode | yes | no: its PDF is the preview | yes, HTML and CSS included |
| Word jumps | exact, by SyncTeX | best effort | best effort |

- **Editing:** standard or Vim; context-aware snippets with nested fields; completion with drawn symbols, citations and labels; folding; diagnostics while typing; offline spelling and grammar.
- **Insert:** symbols by name or meaning, equations with preview, tables that work like a spreadsheet, references from Crossref, arXiv, DOI and Zotero, pasted and dropped pictures, 18 templates and your own.
- **Project:** named versions without Git, Git with conflicts side by side, recovery after a crash.
- **PDF:** colors of the theme, transparency, text selection, links and a window of its own for a second monitor.
- **Appearance** includes six graphical styles, a terminal style, built-in and imported Zed themes, panels on any side, color emoji, and English and Portuguese text. [Build your own interface from screenshots](CUSTOMIZING.md) with TOML, Rust, or an AI coding assistant.

The whole list, with the limits of each part, is in [Features](docs/recursos.md).

| A page beside the code, without compiling | The PDF beside the code |
| --- | --- |
| ![Page view](assets/screenshots/page-beside.png) | ![Editor and PDF](assets/screenshots/editor-pdf.png) |

| Terminal style | Color themes, tried on the whole window |
| --- | --- |
| ![TUI](assets/screenshots/tui.png) | ![Themes](assets/screenshots/themes.png) |

### Write together

`texterm serve` hosts a session on your own computer: same text, cursors, margin comments, chat and, if you allow it, builds for guests without TeX. It listens only on this computer until you choose Tailscale or another network. There is no web client and no relay. See [Collaboration](docs/colaboracao.md) and the [threat model](docs/seguranca.md).

### AI, only if you want it

Off by default. Chat and inline suggestions work with a local Ollama model, without a key, or with a service compatible with the OpenAI API. An [offline switch](docs/privacidade.md) refuses everything that would leave the computer.

## Measurements

On a virtual machine with 2 cores of a 2.3 GHz Xeon and **no graphics card**, so the processor draws the window too:

| | |
| --- | ---: |
| First window, on the first run of a new user | 0.4 s |
| CPU while nothing happens, PDF open | 0.0 % |
| A letter, from the key to the finished frame | 0.45 ms |
| A letter in Fast Mode, in a file of 20,401 lines | 5.0 ms |
| Typst, from saving to the new PDF | 0.12 s |
| LaTeX example thesis: first build, build after an edit | 0.79 s, 0.33 s |
| Memory of the process, software drawing included | 140 MiB |
| The same, with every module asleep but LaTeX | 129 MiB |

Method, environment and commands: [docs/desempenho.md](docs/desempenho.md). Results of the `0.1.0` alpha on Windows, with TeXworks, VS Code and Overleaf beside it: [bench/COMPARISON.md](bench/COMPARISON.md). There is no claim here of being faster than another editor.

## Known limitations

- **Alpha.** It is developed on Windows. The Linux package was tested on Ubuntu 24.04 in a virtual display, not on a real desktop. macOS is not verified and has no binary.
- This version's Windows installer was tested in Wine, not on a clean Windows machine.
- Fast Mode is not TeX: it draws the constructions it knows and leaves the others as code. The PDF is the final word.
- Jumps in Typst and Markdown are best effort: about 96 % of 23,354 words in 36 documents.
- AI and Zotero were tested against mock servers, not with real models or accounts.
- Binaries are not signed.
- Hosting with `--host-compile` runs the documents of the guests on your computer. It is not a sandbox.

What was left out of this version, and why: [Scope](docs/escopo.md). What comes next: [Roadmap](ROADMAP.md).

## Contributing

Bugs, small examples and focused pull requests are welcome: [CONTRIBUTING.md](CONTRIBUTING.md). Report a security problem in private: [SECURITY.md](SECURITY.md). Documentation is in Portuguese, in [docs](docs/README.md).

masthierryi created texterm and leads it. Development is assisted by AI (GPT, Claude and Gemini); the author reviews and tests the work. The division into crates and most of `0.5` and `0.6` were written with Claude.

Licensed under the [MIT License](LICENSE) or the [Apache License 2.0](LICENSE-APACHE), as you prefer. The work of others that comes with it, with each license, is in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
