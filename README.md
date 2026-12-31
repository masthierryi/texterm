<p align="center">
  <img src="assets/logo/logo-small.jpeg" width="96" alt="texterm">
</p>

<h1 align="center">texterm</h1>

<p align="center">
  A native editor for LaTeX, Typst and Markdown, from a quick note to a thesis.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Pure%20Rust-b8651b?style=flat-square&logo=rust&logoColor=white" alt="pure Rust">
  <a href="https://github.com/masthierryi/texterm/releases"><img src="https://img.shields.io/github/v/release/masthierryi/texterm?include_prereleases&style=flat-square&label=download&color=3067f0" alt="Download"></a>
  <img src="https://img.shields.io/badge/Windows%20·%20Linux%20-blue?style=flat-square" alt="Windows, Linux"> 
  <img src="https://img.shields.io/badge/macOS%20x64%20·%20arm64-CI%20only-red?style=flat-square" alt="macOS">
  
</p>
<p align="center">
<img src="https://img.shields.io/badge/telemetry-none-7a4fd0?style=flat-square" alt="No telemetry">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-green?style=flat-square" alt="License: MIT or Apache-2.0"></a>
  <img src="https://img.shields.io/ossf-scorecard/github.com/masthierryi/texterm?label=openssf+scorecard&style=flat" alt="Scorecard">
</p>

<p align="center">
  <a href="https://masthierryi.github.io/texterm/en/install.html">Install</a> ·
  <a href="https://masthierryi.github.io/texterm/en/tutorial.html">Tutorial</a> ·
  <a href="https://masthierryi.github.io/texterm/en/features.html">Features</a> ·
  <a href="https://masthierryi.github.io/texterm/">All the docs</a> · 
  <a href="https://masthierryi.github.io/texterm/pt/">Português</a>
</p>

![A formula appears as it is typed](assets/screenshots/fast-mode.gif)

**You see the document while you write it.** Formulas, tables, figures, theorems and citations are drawn in the text itself, without compiling. Put the cursor in one and its code comes back.

## Is texterm for me?

> **Coming from Overleaf?** You prefer working locally, compiling on your own machine and keeping your projects available offline. You want to avoid cloud compilation time limits.

> **Coming from VS Code + LaTeX Workshop?** You want a workspace dedicated to scientific writing, with LaTeX tools, visual table editing and previews already integrated.

> **Coming from TeXstudio?** You already enjoy a dedicated LaTeX editor, but you also write in Typst and Markdown and would like a consistent experience across all three formats.

> **Coming from Vim + Zathura?** You a minimal interface. You want Vim keybindings alongside integrated previews, visual tools and project management.

## How does texterm compare?

| Feature | texterm | TeXstudio | VS Code + LaTeX | Overleaf |
|---|---|---|---|---|
| Native app (no Electron/browser) | ✅ Rust | ✅ | — | — |
| LaTeX / Typst / Markdown | ✅ / ✅ / ✅ | ✅ / — / — | ✅ / ◐ / ✅ | ✅ / ◐ / ◐ |
| In-place preview without TeX (Fast Mode) | ✅ | — | ◐ | ◐ |
| PDF + SyncTeX | ✅ Improved | ✅ | ✅ | ✅ |
| Clean out-of-source builds | ✅ | ◐ | ◐ | N/A |
| Real-time collab (self-hosted/CRDT) | ✅ | — | ◐ Live Share | ◐ |
| Zero-install / cloud collab | — | — | ◐ | ✅ |
| Git + local history | ✅ | — | ✅ | ◐ paid |
| Vim + TUI/Modern GUI | ✅ | — | ◐ | ◐ |
| Deep customization (TOML/Rust) | ✅ | ◐ | ✅ | ◐ |
| Track changes / WYSIWYG | ◐ / — | — | ◐ / — | ✅ / ✅ |
| Maturity / platforms | Win/Linux tested; macOS exp. | Win/Mac/Linux | Win/Mac/Linux | Web |

**Legend:** ✅ native/complete · ◐ partial/extension/experimental · — not available.

# Features

## Improved SyncTex 

Double-click a word in the PDF and the cursor goes to that word. Not to its line: to the word. It works the other way too, and [99.8 % of the words land exactly](docs/en/performance.md#jumps), measured with real TeX.

![Jumping between the PDF and the text](assets/screenshots/jumps.gif)

## Table and matrix visual editor

Paste from a spreadsheet, merge cells, align with a click. The code comes out in LaTeX, Typst or Markdown, and a table already in your document can also be edited visually.

![The table editor](assets/screenshots/tables.gif)

## Online collab

Send an invite. The computers find each other and talk encrypted from end to end, through [iroh](https://iroh.computer). There is no server of ours: it is your computer. Who has the link knocks, and you open the door. A guest without TeX can ask the host to compile. It also supports connection via TailScale and local-host network. 

![Two people in the same text](assets/screenshots/session.gif)

## Out-of-Source Compiling and Multi-Layer Caching 

Keeps project directories clean by isolating all auxiliary artifacts  inside `%LOCALAPPDATA%\texterm\build\<project_hash>\` and copying only `<main>.pdf` back. Support multi-engine reciepes (`xe`, `Lua`, `pdf` - latex). Pre-compiled pramble, TikZ externalization, MiKTeX auto-install packages. Typst live compilation and markdown to pdf.

![Typst while typing](assets/screenshots/typst.gif)

## It is yours

Styles for ricers, more than thirty color themes, Vim or standard keys, panels on any side. Shortcuts, snippets, templates and recipes are text files, reloaded when you save them. And you can [build an interface of your own](CUSTOMIZING.md). 

> [!WARNING]
> Styles may recieve a refactoring: I'm thinking on putting styles as downloadable zips in another repo, sou you don't need to recompile and the binary doesn't grow. 

![Changing the style](assets/screenshots/styles.gif)

## And the rest of a thesis

- **References** from Crossref, arXiv, DOI, Zotero and Mendeley, cited from the same window.
- **Checks while you type**: what does not close, the label nobody defined, the package that is missing.
- **Spelling and grammar**, offline, in several languages at once.
- **Git**, local versions with side-by-side comparison, and suggested changes you accept or not.
- **AI, only if you want it**: off by default, with a local model or your own key. It never writes in the document by itself (No O-auth yet).
- **Word, LibreOffice and HTML**, in and out, with Pandoc.

The whole list, with the limits of each part, is in [Features](docs/en/features.md).

## Private from the start

No account. No telemetry. No update check. Opening the program or a project **sends nothing**, and [a test fails](bench/guard.py) if that ever changes. Everything that can use the network, and what it sends, fits on [one page](NETWORK.md). Keys stay in the credential store of the system.

## Install

| | |
| --- | --- |
| **Windows** | Run `texterm-…-setup.exe` from the [releases](https://github.com/masthierryi/texterm/releases). No administrator. It offers TeX Live, MiKTeX, Typst and Pandoc, if they are missing |
| **Linux** | Extract the `.tar.gz` and run `./install.sh` |
| **macOS** | Extract the `.zip` and drag the program to Applications |

The programs are not signed, so the system warns once. [Details, checksums and building from source](docs/en/install.md).

<details>
<summary><b>The keys worth knowing on the first day</b></summary>

| Key | |
| --- | --- |
| `Ctrl+Shift+V` | Fast Mode |
| `Ctrl+P` · `Ctrl+Shift+P` | Go to a file, section or label · run any command |
| `Alt+S` `Alt+E` `Alt+T` `Alt+R` | A symbol, an equation, a table, a reference |
| `F1` `F2` `F3` `F4` | Hide the left, bottom, top and right sides, as `h j k l` |
| `F5` · `F6`  `F7` `F8` | Compile · draft, without pictures · Problems · PDF |
| `F9` `F10` `F11` | AI · Git · Every shortcut and snippet |

</details>

## Numbers

A virtual machine with 2 cores and no graphics card; on your computer, what depends on the screen tends to be smaller. Each number has [a command that repeats it](docs/en/performance.md).

| What | Measured |
| --- | ---: |
| Window ready, with a document | 0.3 to 0.4 s |
| Memory of its own, with a document open | 149 MiB |
| Processor while idle | 0 % |
| A letter in Fast Mode, in a chapter of 681 lines | 0.8 ms |
| Preview of a Typst document of 200 sections, after a save | 0.12 s |
| A word in the PDF back to the same word in the text, in LaTeX | 99.8 % right |
| The program, on Linux | 58 MB |

## What to know before

- **It is a beta.** Shortcuts and file formats may still change; your files are converted, with a backup.
- It is developed on Windows. The Linux package was tried on Ubuntu, in a virtual display. **Nobody has opened the macOS package on a real Mac yet**: tell us.
- Fast Mode is not TeX. It draws what it knows and leaves the rest as code. The PDF is the final word.
- Direct sessions were tried between programs on one computer, not between two homes. AI, Mendeley and the Git servers were tried against imitations of those services. [What was tested, and how](COMPATIBILITY.md).
- Letting guests compile runs their documents on your computer. [It is not a sandbox](docs/en/security.md).

## Contributing

The core is meant to be read in a weekend: each file starts by saying what it solves. Begin with the [architecture](docs/en/architecture.md) and [CONTRIBUTING](CONTRIBUTING.md). What comes next is in the [roadmap](ROADMAP.md). A security problem is reported [in private](SECURITY.md).

[masthierryi](https://github.com/masthierryi) created texterm and leads it. Development is assisted by AI (GPT, Claude and Gemini); the author reviews and tests the work. The division into crates and most of `0.5` and `0.6` were written with Claude.

[MIT](LICENSE) or [Apache 2.0](LICENSE-APACHE), as you prefer. The work of others that comes with it is in [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES.md).

