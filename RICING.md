# Make Texterm look like yours

Three ways, from the least work to the most. None of them needs a compiler.

| What has to change | How |
| --- | --- |
| Colors | A theme: a block in `themes.toml`, or a Zed `.json` in `themes/` ([how](docs/en/configuration.md)) |
| Corners, tab width, scrollbars of a style that exists | **Settings > Appearance > Save Customization as New Style…**, which writes `styles/<name>.toml` |
| How every piece is drawn, where the buttons are, the icons, the font | A package: a folder with a few text files, described below |

![Changing the style](assets/screenshots/styles.gif)

## Install a style

TUI and Code come with the program. The others are in [`styles/`](styles): download the ZIP, and not the
folder, then **Settings > Appearance > Import Style…**, look at the preview and accept.

| File | |
| --- | --- |
| [`modern_gui.zip`](styles/modern_gui.zip) | Neutral gray and thin rules |
| [`orchard.zip`](styles/orchard.zip) | Glass, soft surfaces and space |
| [`studio.zip`](styles/studio.zip) | A drafting table: straight corners and compact |
| [`blocks.zip`](styles/blocks.zip) | A room of oak and stone, with the tools in an inventory |
| [`doll.zip`](styles/doll.zip) | A toy box: pink, round and shiny |

**Were you using one of them before they became packages?** Your choice was kept, with its options. Import
the ZIP that the message names, and it comes back.

Import a newer ZIP to update: the options you chose stay. **Export Style…** writes the ZIP of the style in
use, and **Remove Style…** deletes its folder. If a style leaves you without a usable window, start with
`texterm --reset-style`.

A package has no code and no address: it only says colors, measures and pictures. Texterm refuses one with
a path outside its folder, more than 20 MB or 500 files, or an SVG that points to another file.

## A first package

Make a folder with the name of the style, `paper_desk`, and these files in it.

`style.toml`

```toml
format = 1
id = "paper_desk"       # the name of the folder: a to z, 0 to 9, - and _
name = "Paper Desk"
version = "1.0"
authors = ["Ana"]
about = "Compact tabs and squared controls"
base = "code"           # the only base of format 1
```

`look.toml`

```toml
themes = ["Paper Dark", "Paper Light"]
opens = "light"

[measures]
radius = 0
tab = 30
row = 22

[colors]
stamp = { color = "accent", mix = "black", by = 0.2 }
```

`paint.toml`

```toml
# The chosen row of the project tree, with a mark at its left.
[tree_row]
rest = [
  { fill = "selection" },
  { fill = "stamp", size = [3, "full"], at = "left" },
]

[button]
rest = [{ fill = "raised" }, { border = "strong" }]
hover = [{ fill = { color = "fg", alpha = 0.12 } }, { border = "stamp" }]
```

`themes.toml`

```toml
[[themes]]
name = "Paper Dark"
bg = "#1f1d1a"
fg = "#e8e2d6"
accent = "#d08a4a"
surface = "#2a2723"
border = "#45403a"
muted = "#8d857a"
line = "#282521"
selection = "#5a432c"
cursor = "#d08a4a"
keyword = "#d99a6c"
command = "#8fb3c9"
environment = "#9dbb83"
brace = "#d8c08a"
math = "#c79bc0"
comment = "#857d72"
string = "#a9c08f"
number = "#d8a878"
error = "#e07a6a"
warning = "#d9b45f"

[[themes]]
name = "Paper Light"
bg = "#fbf8f1"
fg = "#2d2a26"
accent = "#a0561c"
surface = "#f1ece1"
border = "#cfc6b6"
muted = "#756d62"
line = "#f3eee4"
selection = "#ecd3b4"
cursor = "#a0561c"
keyword = "#96470f"
command = "#2b617f"
environment = "#47692c"
brace = "#7a5c12"
math = "#7c3f73"
comment = "#7b7367"
string = "#4a6b30"
number = "#8f5113"
error = "#b3301f"
warning = "#85600a"
```

What you leave out is as in Code, so start with `style.toml` alone and add one thing at a time.

**Try it.** Choose **Import Style…** and pick the `style.toml` of the folder: the preview draws it before
anything is installed, and lists what was not understood, with the file and the line of the setting. Import
again after each change. To share it, use **Export Style…**, or zip the *content* of the folder.

## `look.toml`: measures, colors, icons and font

Measures are in points, with text at size 13, and grow with it.

| Table | Settings |
| --- | --- |
| top | `themes` (dark, light), `opens` (`dark` or `light`), `font` |
| `[measures]` | `radius`, `button_radius`, `gap` (between panes), `bar`, `side`, `status`, `title`, `tab`, `row`, `nav`, `tool`, `button`, `window_button`, `menu_gap`, `card`, `number`, `tool_icon`, `switch`, `switch_knob`, `slider_knob`, `slider_gap` |
| `[options]` | `switch_first`, `switch_jumps`, `upper_titles`, `full_rows`, `whole_frames` |
| `[colors]` | Names of your own, for `paint.toml` and for the tables below |
| `[icons]` | `name`, `line` (width), `ends` (`round` or `square`), `tinted_files`, `plain_bars`, `least`, `print` and `print_alpha` (a colored shape under the line) |
| `[icon_colors]` | The color of an icon by its name, as `play = "success"` |
| `[fonts]` | `"Name" = "assets/file.ttf"`; put its license beside it |
| `[frames]` | What fills and surrounds menus, dialogs, fields and the settings: `modal`, `menu`, `settings`, `field`, `finder_field`, and a line for each (`window_line`, `field_line`, `focus_line`, `pane_line`, `finder_line`, `modal_line`, `menu_line`, `settings_line`), with its `_width` |
| `[own]` | For menus that are light over a dark window: `text`, `weak`, `field`, `faint`, `link`, `chosen`, `control`, `button` and `line`, all of them |

**A color** is one of these:

- a role of the theme, so that the style works with any theme: `bg`, `fg`, `accent`, `surface`, `border`, `muted`, `line`, `selection`, `cursor`, `keyword`, `command`, `environment`, `brace`, `math`, `comment`, `string`, `number`, `error`, `warning`, `frame`, `panel`, `soft`, `success`, `raised`, `strong`, `hot`;
- a name of `[colors]`, a hex as `"#d08a4a"`, `"white"`, `"black"` or `"none"`;
- `"given"`: the one the program would use, with the transparency of the window;
- a table: `{ color = "accent", mix = "white", by = 0.4, alpha = 0.5 }`;
- `{ on = "accent" }`: black or white, whichever reads better over it;
- `{ dark = …, light = … }`: one for the dark themes and one for the light ones.

In a table, `solid = true` takes the transparency away and `clear = true` follows the one of the window.

**Icons.** Put `icons/<name>.svg`, in a grid of 24, for each one you draw; the others keep the line of the
program. An icon that uses `currentColor` takes the color of its place, and any other keeps its own colors.
The names are the first word of each line of [`line.txt`](crates/interface/data/icons/line.txt).

## `paint.toml`: how each piece is drawn

Each table is a piece. `rest`, `hover` and `on` are lists of layers, from the bottom to the top; `base`
goes under all of them. A state that is missing looks as `rest`. `ink`, `hover_ink` and `on_ink` are the
colors of what is written over it. A piece you mention is drawn only with your layers.

| Where | Pieces |
| --- | --- |
| Window | `window`, `scene` (behind the start page), `top_bar`, `left_bar`, `status_bar`, `window_button`, or one by one `pin_button`, `minimize_button`, `maximize_button`, `close_button` |
| Panes | `pane`, `pane_shadow`, `head` (the title), `panel` (a tool window), `paper` (the editor), `pdf_bar`, `binding` |
| Controls | `button`, `primary`, `tool`, `side_tool`, `name`, `nav`, `field`, `track` and `knob` (Source and Fast), `switch`, `switch_knob`, `slider`, `slider_full`, `slider_knob` |
| Lists | `row`, `tree_row`, `finder_row`, `divider`, `dropdown`, `own_dropdown`, `tabs`, `tab` |
| Over the rest | `modal_head`, `settings`, `settings_rail`, `settings_page`, `window_shadow`, `menu_shadow` |
| With `tools = "bottom"` | `floor`, `plain_floor`, `west`, `east`, `gauges` |

A layer is a table with one of these:

| Layer | Also takes |
| --- | --- |
| `fill = color` | `cut` (a cut corner), `flare` (feet that open into the pane below, as the tabs of Code) |
| `border = color` | `width`, `side` (`inside`, `middle`, `outside`), `sides = ["top", …]`, `shade` (the color of the bottom and the right), `dash = [4, 2]`, `cut`, `marks` (only the corners, this long) |
| `shadow = color` | `offset`, `blur`, `spread` |
| `gradient = [top, bottom]`, or the four corners | `over = "window"`: one gradient for the whole window |
| `image = "assets/a.png"` or `.svg` | `tint`, `part = [x, y, width, height]`, `tile = [w, h]`, `mirror`, `nine` (corners that do not stretch), `over = "window"` |
| `icon = "check"` | `tint`, `points` |
| `meter = value` | `images` (from empty to full), `count`, `reverse` |
| `progress = value` | `of`, `tint`, `rest`, `segments`, `gap` |
| `number = value` | `of`, `tint`, `points` |

The values are `errors`, `warnings` and `project_lines`.

Every layer may say its place: `inset` (one number, two or four, in points or as `"10%"`), `size = [w, h]`
(with `"full"`), `at` (`center`, `top left`, `bottom`…), `offset`, `radius` (one number, four, or
`"pill"`), and `when` (`"clear"` or `"solid"`: only with a transparent window, or only without one).

## `layout.toml`: where things are

| Setting | Values |
| --- | --- |
| `tools` | `side` or `bottom` |
| `sides` | With the tools below, how much of what is beside the panes is seen, left and right: 0 to 1 |
| `problems`, `underline_problems` | `dock` or `float`; whether they are also underlined in the text |
| `file_actions` | `bars` or `tabs` |
| `menu`, `menu_below` | `chosen` (as in the settings), `shown` or `fixed`; whether it may take a line of its own |
| `search_tool`, `pdf_bar` | A search button at the side; `bottom` or `top` |
| `window_buttons`, `window_buttons_side` | `symbols`, `mac` or `own` (the pieces of `paint.toml`); `left` or `right` |
| `chat_width`, `pdf_share` | How wide each one opens |
| `[menu_icons]` | An icon for a command, as `compile = "run"` |
| `[settings]` | `size`, `margin`, `pad`, `footer`, `inset`, `gap`, `stacked` (labels over the fields), `search_bar` |
| `[finder]`, `[tabs]` | `top`, `air`, `plain`; `gap`, `small`, `dot_in_close` |
| `[tree]` | `tight`, `bare_folders`, `tools_below`, `plain_mark`, `veil` |

The bar on top has three lists, `start`, `center` and `end`:

```toml
[bar]
start = ["menu", { item = "project", yields = true }]
end = [
  [{ item = "search_box", from = 1080, width = 210 }, "search"],
  { item = "compile", from = 480 },
  "gap",
  "pdf",
]
```

`from` is the width of the window where the item starts to fit. In a list inside the list, the first that
fits is the one that appears. One that `yields` measures `from` in what the open menu leaves, and so it is the first to go. The menu is always there: a style
that forgets it gets it back.

The items: `menu`, `project`, `search`, `search_box`, `project_search`, `compile`, `compile_icon`,
`compile_on_save`, `recipe`, `recipe_arrow`, `draft`, `modes`, `fast_icon`, `chat`, `ai`, `pdf`,
`settings`, `tree`, `problems`, `file_actions` and `gap`.

## From a screenshot, by hand or with an AI

1. Take one picture of the whole window, and close ones of the tabs, a menu, the settings and a narrow window.
2. Write down three details that must survive, in words that can be checked: "the active tab has no line
   under it", and not "modern tabs".
3. Start with the big edges (`[measures]`), then the pieces, then the colors. Three points of error in a row
   are thirty by the tenth file.
4. Compare in the two themes, with another theme, in a narrow window, with a transparent one and with a name
   as `ç ã é 😀`.

For an AI assistant, give it the pictures, this page and the folder of the closest style in
[`styles/`](styles), and ask:

```text
Make a Texterm style package called [name], with the id [id], that looks like the pictures.
Follow RICING.md, format 1: only style.toml, look.toml, paint.toml, layout.toml, themes.toml,
icons/ and assets/. Use only settings that RICING.md names. The three details that matter
most are [one], [two] and [three]. Use roles of the theme and [colors], and not a fixed color
in a piece. Give a dark and a light theme, with text of good contrast. Use only pictures and
fonts I may share, with their licenses. Say at the end what the format could not do.
```

## A style in the repository

Put the folder in `styles/<id>/`, with the license of each font and picture, and run
`python3 tools/styles.py`, which writes the ZIP. Package tests validate the styles.
For a manual visual inspection on Windows, set `TEXTERM_PICTURE` to the style ID and run

```powershell
$env:TEXTERM_PICTURE = "orchard"
cargo test --locked capture_style_pictures -- --ignored
Remove-Item Env:TEXTERM_PICTURE
```

The ignored test saves dark and light views in `target/pictures/orchard/`.
It requires a working graphics renderer. Review the images locally; no reference images are compared.

What the format cannot say becomes a new kind of layer or setting, for every style, and not a condition
with the name of one: see `styles/package/paint.rs` in the [architecture](docs/en/architecture.md). Format 1
does not change: `tests/fixtures/styles-v1` has packages of it that must open in every later version.
