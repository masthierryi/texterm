# Plan: Texterm styles as installable packages

This file is temporary: phase 8 deletes it. Each run continues from the first open box.

- [x] 1. Study and design
- [x] 2. Safety net
- [x] 3. Separate features from the interface
- [x] 4. Loader and first styles
- [x] 5. Import in Settings
- [x] 6. Convert the other styles: Orchard, Modern GUI, Doll, Blocks
- [ ] 7. Migration and removal
- [ ] 8. Documentation

## How to work

- Read `AGENTS.md` and `docs/en/architecture.md` first, and follow them.
- The owner asked on 2026-12-31 for all the phases in sequence, without a pause: one commit for each
  phase, and only at the end a branch and a pull request. This replaces "one phase per session" and the
  waits for approval. What would have been approved is listed in the pull request.
- Still ask before changing repository settings, tagging, or raising `LIMIT` in `tools/loc.py`.
- `zip` and, for tests only, `egui_kittest` may be added. Ask before any other dependency.
- Never weaken or delete a test to make it pass.
- If the code contradicts this plan, say so and propose a change.

## Goal

Users restyle Texterm without compiling it. The interface is separated from the features, and an update
rarely breaks a style. Only **TUI** and **Code** stay built in. **Modern GUI, Orchard, Studio, Blocks and
Doll** become ZIP packages to download and import. New users start with Code. Packages are data only.

## Rules of the design

**Features never ask which style is on.** They offer parts (regions), values (things to show) and actions
(commands), each with a stable ID.

**Compatibility.** The format version is separate from the version of Texterm, which reads all older
formats. A missing setting or file uses the value of the base, which is Code by default. Unknown settings
are ignored with a warning. A new feature appears in a default place. A removed one is ignored, and a
renamed ID goes through an alias table. A broken package falls back to Code with a message. The window
controls, Settings and a reset of the style are always reachable, and a command-line option starts in Code.

**Imports.** Styles come from strangers. Reject absolute paths, `..`, links, duplicate names and references
outside the package. At most 20 MB unpacked, 500 files and images of 4096 px. Fonts and images are
validated before use. Unpack to a temporary folder and move it into place only when everything passes. No
scripts and no network.

## The phases

2. **Safety net.** Screenshots of all styles, light and dark, wide and narrow: editor, home, Settings, a
   dialog and a floating panel. Fixed time, fonts and data; one platform in CI, a small tolerance, small
   images. Tests of resizing, dividers, scrolling, focus, scaling and transparency. *Done when they pass
   twice in a row and each known bug has its check.*
3. **Separation.** Parts, values and actions; no style-specific condition in feature code. *Done when the
   screenshots are unchanged and all tests pass.*
4. **Loader.** Format 1 and its validation. Code becomes a built-in package read by the same loader; TUI
   keeps its painter. Studio goes to `styles/studio/`. Tests for missing assets, unknown settings,
   unsupported versions and hostile ZIPs.
5. **Import.** Import, preview, activate, update, export and remove in Settings. `tools/styles.py` builds
   reproducible ZIPs, and `--check` fails when one is out of date.
6. **Conversion.** Orchard, Modern GUI, Doll, Blocks. Sources in `styles/<id>/`, the ready file in
   `styles/<id>.zip`, with themes, assets and font licenses. The program never embeds or reads `styles/`.
7. **Migration.** Who used a moved style, theme, font or icon set sees Code and one message that says which
   ZIP to get and where. The choice stays saved, and importing the ZIP restores it. The `.toml` styles of
   the person keep working. The old code leaves and the default changes. *Done when tests cover an upgrade
   from each old style.*
8. **Documentation.** `RICING.md` replaces `CUSTOMIZING.md`. Frozen version 1 packages stay in the
   fixtures and are never edited.

At the end of each phase: the checks of `AGENTS.md`, what changed, what was skipped, what to look at by
hand, and the line count before and after.

---

# Phase 1: what the code says

Lines at the start: 82,138 of 90,000.

## Where the code contradicts the plan

| # | What was found | What is done |
| --- | --- | --- |
| 1 | Modern is the base of the others and not one more style: the default functions of `Skin` draw it, Code copies `MODERN_LOOK`, `UiStyle::skin` gives it to TUI, and an unknown ID falls on it | Modern leaves last in the code (phase 7), when the defaults become those of Code |
| 2 | A `.toml` of the person without `base_style` is based on `modern_gui`, not on Code | An absent base means `modern_gui` in an old `.toml` and `code` in a package |
| 3 | `styles/studio.toml` keeps the options of Studio. `scan` skips it only because Studio is built in: once it leaves, the file becomes a ghost style on top of Modern | The IDs that moved stay reserved for `.toml` styles |
| 4 | A theme that does not exist falls on Gruvbox (`theme::palette`), silently | The themes that moved fall on Code Dark or Code Light, and the saved name stays |
| 5 | With an unknown style, `commit` writes the options under the ID of the fallback, over what that style had | The fallback never writes the options of the missing style |
| 6 | Tests use the ID `modern`, which never existed, and get Modern by the fallback | They say `modern_gui` before the fallback changes |
| 7 | Blocks does not underline the problems in the text, and shows them as a chat | It is a setting of the layout, not a condition in the editor |

## Conditions to remove in phase 3

Calls outside the painters and the tests: `blocks()` 31, `code()` 26, `has_shell()` 22 and
`terminal_labels()` 22. The last two separate TUI from the graphical interface and become one question,
since TUI keeps its own painter. The first two leave. `skin.look().gap > 0.` in `shell.rs` is a hidden
condition too: it chooses the short toolbar and the menu in a line of its own.

## The format, version 1

```
my-style/
  style.toml    format = 1, id, name, version, authors, about, base
  layout.toml   where parts, values and actions go
  look.toml     measures, fonts, icons, named colors and the frames that egui draws
  paint.toml    every piece: window, bars, panes, button, tab, row…
  themes.toml   colors, in the format of the themes.toml of today
  icons/        SVG in a grid of 24, one for each icon that is not a plain line
  assets/       PNG, SVG, fonts and their licenses
```

`base` can only be `code` in version 1. An SVG has shapes, groups and gradients, and nothing else: what
can refer to another part or file is refused.

An ID has up to 48 lower-case letters, digits, `-` and `_`. It is not `tui` nor `code`, and not a name that
Windows reserves. The package lives in `styles/<id>/`, beside `styles/<id>.toml`, which keeps the options of
the person. A folder is a package only when it has `style.toml`.

**A color** is a role of the theme or a named color, and may be mixed:
`{ color = "accent", mix = "white", by = 0.4, alpha = 0.5 }`. `{ on = "accent" }` is black or white,
whichever reads better. Any value may be `{ dark = …, light = … }`. The names of a style (`candy`, `glass`)
are in `[colors]` of `look.toml`, so that they also follow a theme that is not of the package.

**A piece** has a list of layers for each state: `rest`, `hover`, `on`, and `primary` for buttons. The
program blends between states; `animate = false` jumps.

**The layers:**

| Layer | What it does | Who needs it |
| --- | --- | --- |
| `fill` | A rectangle with a radius for each corner, `pill`, or a cut corner | All |
| `border` | A line inside, in the middle or outside; chosen sides, dashes, corner marks, and one color for the light and one for the shade | Bevels of Blocks, seams of Doll, crop marks of Studio |
| `shadow` | Offset, blur, spread and color | Orchard, Doll, Blocks |
| `gradient` | One color for each corner | Window of Orchard, bar and scene of Doll |
| `image` | PNG or SVG, tinted; stretched, in nine parts, or tiled on one or both axes, with mirrored tiles and a region of a sheet | Grid, hearts, lace, ruler, clouds, stone, oak |
| `meter` | An icon repeated by a value, in halves | Hearts and food of Blocks |
| `progress` | A bar with segments and a number | Experience of Blocks |

"A shape repeated along an edge" is an image tiled on one axis: it needs no block of its own. Hearts,
sparkles and lace are white SVG with a tint.

**A surface** (`menu`, `settings`, `dialog`) may have its own ink, weak ink, field and selection: the menus
of Blocks are light in a dark theme.

## Parts, values and actions

- **Parts:** `menu`, `tree`, `outline`, `chat`, `pdf`, `strip`, `problems`, `tabs`, `status`, `left_bar` (the
  names that `config.toml` already uses in `panels`), and the pieces of the bars: `logo`, `project`,
  `quick_open`, `modes`, `compile`, `recipe`, `tools`, `breadcrumbs`, `file_actions`, `window_controls`.
- **Values:** `errors`, `warnings`, `build_state`, `position`, `line_ending`, `encoding`, `mode`, `format`,
  `branch`, `offline`, `people`, `project_lines`, `unsaved`.
- **Actions:** the names of the shortcuts in `keybinds.rs`, which are already stable in the files of the
  person. A style gives a place to a command; whether it is awake and fits the format stays with the feature.

`layout.toml` lists the items at the `start`, `center` and `end` of each bar, each with the width from which
it fits, and says: where the tools are (`side` or `bottom`), where the problems are (`dock` or `float`),
whether they are underlined in the text, where the actions of the file and its path are, and the size and
the search of Settings.

## Each style

| Style | Is data already | Needs a new block | Is lost |
| --- | --- | --- | --- |
| **Studio** | Measures, flat pieces, lines | Cut corner, corner marks, tiled image | The numbers of the ruler: they count points of the screen and need text along an edge |
| **Orchard** | Measures, pills, glass | Gradient, shadow | Nothing expected |
| **Modern GUI** | Everything | None, but it has to say what it now gets as the base | Nothing expected |
| **Doll** | Measures, plastic (three fills) | Tinted SVG, seams, gradient | The clouds repeat with the tile, and not in five sizes; the shine of a window heart does not grow |
| **Blocks** | Measures, colors | Two-color border, sheet with mirrored tiles, meter, progress, own ink | The binding of a book around aged paper; exact widths where the room narrows |

**Icons.** The six sets are ways of finishing the same 117 lines. `Lines` and `Tinted` stay. The packages
carry finished files for the icons in full color, and say the width and the ends of the others: a new icon
of Texterm appears in them with the line of the package.

**How Blocks fits.** The room is `paint.toml`: `image` layers over regions of `blocks.png`. The inventory is
`tools = "bottom"`. Hearts, food and experience are `meter` and `progress` over `errors`, `warnings` and
`project_lines`, floating over the edge of the panes. The chat is `problems = "float"`: the code of the chat
becomes a part of the program that any style may use, because a list that scrolls, copies and jumps is a
feature. The count of lines in `xp.rs` becomes the source of `project_lines`.

**How Doll fits.** Plastic is three `fill` layers with insets. The heart is an SVG in the switch and in the
window buttons. Lace is a tile on one axis, and the gift wrap a tile on both.

## Safety, beyond the plan

- **SVG reads files.** `usvg` opens a path written in `href`, and on Windows a path may be a network share.
  Packages use a resolver that always answers nothing, also for the icons of `.toml` styles.
- **A bad font ends the program:** egui panics when it cannot read one. Each font is read whole before use.
- **20 MB of PNG may open into gigabytes.** The sizes are read before decoding, and a package may open at most
  64 million pixels in all.
- **The size said by a ZIP is not believed:** the limit counts the bytes that come out.
- Names are also refused with `\`, `:`, a reserved name of Windows, a dot or a space at the end, or when two
  differ only in case. Only stored and deflated files are read; encrypted ones are refused.
- An SVG has at most 256 KB.
