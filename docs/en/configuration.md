# Configuration

Everything the settings window (`Ctrl+,`) changes is in text files, and what you change in the files
counts as soon as they are saved, without a restart. Your comments and the order of the lines stay
when the program writes an option.

| | Folder |
| --- | --- |
| Windows | `%APPDATA%\texterm` |
| Linux | `~/.config/texterm` |
| macOS | `~/Library/Application Support/texterm` |

| File | What it keeps | Open with |
| --- | --- | --- |
| `config.toml` | Options and modules | `Ctrl+,` |
| `keybinds.toml` | Shortcuts | **File > Edit Keybindings** |
| `snippets.toml` | Snippets of each format | **File > Edit Snippets** |
| `recipes.toml` | Ways of compiling | **File > Edit Recipes** |
| `themes.toml`, `themes/*.json` | Colors | **File > Edit Themes** |
| `styles/*.toml` | Styles of the interface | **Settings > Appearance** |
| `dictionary.toml` | Words the spell checker accepts | **File > Edit dictionary** |
| `templates/` | Document templates | **Open the templates folder**, in the gallery |
| `locales/*.toml` | Languages of the interface | — |

The comments in the files explain each option, in the language of the interface. To take your
settings to another computer, copy the folder. Keys and tokens are not in it: [they stay in the
credential store](privacy.md#keys-and-tokens).

> [!NOTE]
> Files start with `schema_version`. A file of another version gets a copy beside it
> (`config.toml.v0.bak`) and is written again with what still counts. A file with a typing mistake
> is never replaced: the program opens with the factory values and shows the line.

Each tab of the settings shows the common options. **Advanced options**, at the top of the tab, shows
the rest, and each tab remembers its own (`advanced_tabs`). The search finds every option anyway.

## Modules

![The modules in the settings](../../assets/screenshots/modules.png)

**Settings > Modules**, or the `[modules]` table of `config.toml`. A module that sleeps opens no
task, loads nothing and disappears from the menus. Waking it is immediate.

| Group | Modules |
| --- | --- |
| Formats | LaTeX, Typst, Markdown (PDF and Fast Mode apart). At least one stays awake |
| Views | Fast Mode, PDF viewer, sounds |
| Writing tools | Autocomplete, snippets, checks while typing, folding, outline, symbols, equations, tables, references, templates, pictures, TikZ |
| Proofreading | Spelling, grammar |
| Project | History, Git, AI, collaboration |

AI, collaboration and sounds come asleep.

> [!TIP]
> **Sleeping modules barely change the memory of an idle window, and that is expected.** A module
> loads when it is first used, so one that you never use already costs almost nothing. What fills an
> idle window is the graphics driver, the fonts and the program itself. The exception is the spell
> checker: from 8 to 20 MB for each dictionary. The numbers are in
> [Performance](performance.md#memory).

## Shortcuts

```toml
[build]
compile = "Ctrl+Enter | F5"   # two keys for the same command
draft_run = "F6"
clean_build = ""              # no key
```

The file lists every command, with a key or not. Two commands on the same key are pointed out on
saving. What `F1` to `F4` hide is `hide_keys` in `config.toml`: a whole side (`left`, `bottom`,
`top`, `right`) or a single panel.

## Snippets

```toml
[tex]
Mine = [
  { on = "wlog", to = "Without loss of generality, $0", about = "Start of a proof", options = "b" },
  { on = "lim", to = '\lim_{${1:n} \to ${2:\infty}} $0', options = "A", when = "math()" },
]
```

| | |
| --- | --- |
| `[tex]` `[typ]` `[md]` | The format where they count |
| `$1` `$2` · `$0` · `${VISUAL}` | The fields of `Tab` · where the cursor ends · the text that was selected |
| `options` | `A` expands without `Tab`; `b`, only at the start of a line; `r` reads `on` as a regular expression |
| `when` | `math()`, `text()`, `comment()`, `env("align")`, `tabular()` |

## Recipes

The automatic mode reads the document and is enough for almost everybody. A recipe of your own:

```toml
[twice]
name = "LuaLaTeX, twice"
steps = ["lualatex -interaction=nonstopmode %DOC%", "lualatex %DOC%"]
```

Each step runs without a shell, in the folder of the document. `%DOC%` is the file and
`%DOC_NO_EXT%` its name without the extension. `options = ["optimized"]` keeps the preamble and
skips the passes that would change nothing.

## Colors

![Choosing a theme](../../assets/screenshots/themes.png)

A theme needs nineteen colors in `themes.toml`; the others are derived. Copy a `[[themes]]` block,
change its name and save with the gallery open to see the result. A theme of [Zed](https://zed.dev)
works as it is: put its `.json` in `themes/`. With `theme_mode = "system"`, a light and a dark one
follow the system.

## Styles

![Changing the style](../../assets/screenshots/styles.gif)

A style is the shape of the interface: corners, spaces, buttons, icons and letters. Each one opens
with a dark and a light theme made for it, and remembers its own options. Code and TUI come with the
program. The others are packages: download the ZIP from [`styles/`](https://github.com/masthierryi/texterm/tree/main/styles)
and choose **Settings > Appearance > Import Style…**. Who used one of them before keeps the choice, and
sees Code until the import.

| Style | |
| --- | --- |
| Code | The arrangement of the usual code editors: curved tabs, compact menus, the project in the middle of the bar |
| TUI | A terminal, like Neovim and zathura |
| Modern (`modern_gui.zip`) | Neutral gray and thin rules; color is left for what has a meaning |
| Orchard | Glass, soft surfaces and space |
| Studio | A drafting table: straight corners and compact |
| Blocks | A room of oak and stone, with the tools in an inventory, a heart for each two errors and the lines you wrote as experience |
| Doll | A toy box: pink, round and shiny |

To change the options of one and keep the result with a name, **Settings > Appearance** exports a guide
(`STYLE_SPEC.md`) with every option and a template. Copy it to `styles/my-style.toml`:

```toml
base_style = "code"            # tui, code or an installed package
corner_radius = 4
icons_dir = "my-style/icons"   # SVG; what is missing comes from the program
```

To change how each piece is drawn, or to copy a screenshot by hand or with an AI assistant, make a package:
[RICING.md](https://github.com/masthierryi/texterm/blob/main/RICING.md) has the whole format.

## Panels

```toml
panels = ["tree:left", "outline:left", "chat:auto", "pdf:auto", "strip:bottom", "problems:bottom"]
```

From the edge of the window to the middle. `auto` balances: with an even number of panels, counting
the editor, it goes to the right; with an odd number, to the emptier side. **Settings > Layout**
does the same with the mouse.

## Zotero and Mendeley

Both are in the references window (`Alt+R`), each with its own tab.

**Zotero** open on this computer answers without any setup; allow it in *Zotero > Settings >
Advanced > Allow other applications*. For a library of zotero.org, the window asks for your user
number and a key. **Sync library** writes all of it in `zotero.bib`, and asks again only when it
changes.

**Mendeley** only answers registered applications, and texterm has none, because its secret would be
public in this repository. Register one, free, in a minute:

1. Open [dev.mendeley.com/myapps.html](https://dev.mendeley.com/myapps.html) and create an
   application with the redirect address `http://localhost:27182/mendeley`.
2. Put its ID and secret in the Mendeley tab and choose **Connect**; the consent page opens in the
   browser.

## Drawings

**texterm does not draw: you need another program, installed apart.** *Insert > Edit drawing in another
program* opens the drawing at the cursor in it, and each save there comes back to the document.

1. Install one: [TikZiT](https://tikzit.github.io) for diagrams of nodes and edges (it reads only a part
   of TikZ), or [KTikZ / QtikZ](https://github.com/fhackenberger/ktikz) or TikzEdt, where you write the
   code beside its picture.
2. texterm finds these by themselves, in the `PATH` and in the usual folders. **Settings > LaTeX >
   Drawings** shows which one it found.
3. If it found none, or you want another, paste there the path of the program, such as
   `C:\tikzit\tikzit.exe`. The path with quotes of *Copy as path* also works. In the file it is
   `drawing_program`.

A CeTZ drawing, of Typst, opens in the program you chose or, without one, in what the system uses for
`.typ` files: the editors of TikZ do not read it.

## Dictionary

```toml
pt = ["abntex", "olá-mundo"]
en = ["eigenbasis"]
```

One line for each language. In the text, the right button adds a word.

## Templates

A folder in `templates/` with a main file and, if you want, `cover.png`; a loose file works too.
Name and description are in the first lines:

```tex
% name: Meeting minutes
% about: Agenda, decisions and who does what
```

The eighteen of the program are written there once. After that they are yours: change them, delete
all of them, and they do not come back. **More templates** opens a gallery on the internet;
`template_index` can point to the one of your group or university ([how to make
one](https://github.com/masthierryi/texterm/tree/main/gallery)).

## Command line

```
texterm [FILE or FOLDER]
texterm serve …                    hosts a session
texterm --install-dictionary pt    downloads a dictionary
texterm --bench FILE               measures on this computer
texterm --check-fast-mode FILE     reads the document as Fast Mode does
texterm --version | --help
```
