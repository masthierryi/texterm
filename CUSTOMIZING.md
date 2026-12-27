# Build a Texterm interface from screenshots

Start with the detail you would miss most if it disappeared. For **Code**, it was the way the active tab curves outward at the bottom and joins the editor. That one detail determined how to draw the tab, where to end the tab strip, and which surface should supply its color.

This guide traces Code from reference screenshots to a working Texterm style. Use the [TOML example](#make-a-style-without-compiling) for a personal preset, follow the [Rust walkthrough](#build-a-new-style-in-rust) for a new design, or jump to the [AI instructions and prompt](#give-the-work-to-an-ai-coding-assistant).

![Texterm in Code Dark with a project tree, two source tabs, a centered project search and a PDF pane](assets/screenshots/code-workspace.png)

*Texterm running Code Dark at 1420 × 880. To reproduce this layout, choose **Settings → Appearance → Interface style → Code**, select **Code Dark**, turn on **Enable viewer tabs**, and set **View → Menu Bar Mode** to **Always**. Open a project with a PDF and show the viewer.*

## Choose how much to build

| What has to change? | Where to start | What you can share |
| --- | --- | --- |
| Colors, syntax highlighting, selection and cursor | Copy a theme in `themes.toml` or put a Zed JSON file in `themes/` | The theme file |
| Tab sizing, sidebar width, corner radius, scrollbars or window control artwork | Save a named style based on an existing one | A TOML file and any artwork it references |
| The silhouette of a tab, the location of search, the layout of Settings, or how a panel collapses | Add a built-in style in Rust | A source patch or a build that includes it |

Try this quick test. Trace the reference in black and white with the text hidden. If the outlines still differ from every built-in style, identify which shapes and placements need Rust. An AI assistant can work on that part even if you do not write Rust yourself.

## Prepare a reference set

Use one full-window screenshot as the authority for proportions. Keep the edges of the window visible. Record the window size, display scaling, zoom, and UI and editor fonts if known. A close-up is useful for the seam under a tab, but it cannot tell you how wide the sidebar should be.

Capture the same project in a few more states. Give each image a job.

| Image | What to read from it |
| --- | --- |
| `01-workspace.png` | Outer margins, pane boundaries, title bar, activity bar, tabs, breadcrumbs, gutter and status bar |
| `02-tabs.png` | Active and inactive neighbors, hover, close target, unsaved marker and overflow |
| `03-menu.png` | Anchor, row height, checkmarks, shortcut column, separators, disabled items and shadow |
| `04-settings.png` | Title, search, category list, label placement, fields, checkboxes, dropdowns and footer |
| `05-picker.png` | Distance from the top, focus outline, selection, key hints and background dimming |
| `06-narrow.png` | Which controls shrink, move, scroll or disappear first |
| `07-panels.png` | Panel headers, collapsed sections, split handles, floating cards and detached windows |
| `08-controls.png` | Open dropdown, tooltip, confirmation dialog, default button, keyboard focus and error state |

Include a Texterm screenshot at the same size. Label the references **target** and the Texterm capture **before**. Remove private content while keeping the geometry intact. Use original or appropriately licensed fonts, icons and artwork. Keep the reference images separate from the assets you ship.

Write down three details that must survive the implementation. Make each one observable. “The active tab has no line underneath it” is easier to verify than “make the tabs feel modern.” Mark anything hidden in the screenshots as an assumption.

## Make a style without compiling

Open **Settings → Appearance** and choose a base under **Interface style**. There are two ways to create a preset.

- **In Settings**, adjust the controls, choose **Save Customization as New Style…** and give the preset a unique name.
- **In a text editor**, first use **Export Style Spec for AI** in Settings. Texterm writes `STYLE_SPEC.md` and `_template.toml` into `styles/` and reports the path. Save the example below as `Paper Desk.toml` beside `_template.toml`. Restart Texterm, select **Paper Desk** under **Interface style** and save.

```toml
base_style = "code"
corner_radius = 5
pin_window_controls = true
sidebar_width = 280.0
panel_elevation = 0.5
tab_sizing = "equal_width"
tab_width_ch = 20
scrollbar_behavior = "hover"
scrollbar_width = 6.0
```

This gives Code equal-width tabs. Switch to `tab_sizing = "fit_text"` to size each tab by its contents. The width in characters applies only to `equal_width`. The curve still comes from Code's tab painter.

- Use a filename stem of up to 48 ASCII letters, digits, spaces, hyphens or underscores. Avoid a leading space or underscore. Built-in IDs and `skinned` are reserved.
- Use a built-in ID for `base_style`. The graphical bases are `modern_gui`, `orchard`, `studio`, `blocks`, `doll` and `code`. They share the graphical options listed under `modern_gui` in the export. `tui` has its own options. `skinned` uses Modern's painter. An unknown base falls back to Modern.
- For custom window controls, add `icons_dir = "Paper Desk/icons"` and put `pin.svg`, `minimize.svg`, `maximize.svg` or `close.svg` there. Missing controls use built-in drawings. This hook currently covers window controls. The activity bar uses [Texterm's icon sheet](crates/interface/data/icons.txt).
- For textured buttons, add `assets_dir = "Paper Desk/assets"` and place `button.png` there. The renderer splits it into a 3 × 3 grid so the corners keep their shape as the button grows. Relative paths start in `styles/`.

Share the TOML and its asset folders together. Include the theme separately and name it in the installation instructions. A recipient needs a build that knows the base style.

## Build a new style in Rust

Read the [architecture map](docs/arquitetura.md) and [contribution guide](CONTRIBUTING.md) first. Run `cargo run --locked` from the repository root to see the current interface. Take a baseline screenshot before editing.

### How Code got its shape

The visual references were screenshots of VS Code with a LaTeX workspace, an open menu, Settings and the command palette. The implementation uses Texterm's egui controls and actions. The most useful comparison was between controls that looked similar but did different jobs.

| Reference detail | Decision in Texterm | How to check it |
| --- | --- | --- |
| Project name in the middle of the title bar | Open Quick Open from the project name. The arrows cycle buffers. | Keep menus visible. Click the name, then try both arrows with two files open. |
| Tab flowing into the document | Paint rounded top corners and a small mesh on each bottom edge. Fill all three pieces with the editor background. | Put the active tab between two inactive tabs. Look for a seam or a clipped curve. |
| Actions at the right edge of the editor group | Reserve room for PDF, Fast Mode, Compile or Stop, and compile-on-save. Put recipe selection in the status bar. | Narrow the pane, hide tabs, and disable an optional module. Check which actions remain available. |
| Compact settings window | Put search above both columns, stack labels above fields, and use square checkboxes. Keep Save and Cancel. | Search by keyboard, change a value, cancel, reopen and check the value. |
| Floating command palette | Anchor Quick Open near the top with a focused field and a highlighted result. | Compare it with a normal dialog. Their placement and backdrop differ. |

At a UI font size of 13, Code uses a 34-point title bar, 38-point activity bar, 28-point tabs, 21-point rows and a 23-point status bar. These are logical egui points. Use `graphic::unit` for measurements that follow the UI font size. Compare physical pixels only after accounting for display scaling.

Two implementation details illustrate how to turn an image into rules.

- **Tab shape.** In `joined_tab`, the curve radius is the smaller of 23% of the tab height and a quarter of its width. Eight triangles on each side form the outward curve. The rectangular tab still owns the click target. Hovering or replacing a dirty dot with a close button leaves the label in place.
- **Search placement.** In `command_center`, the preferred width is 32% of the window, capped at 600 points. The menu and window controls get their space first. The field shifts within the remaining space and disappears when it cannot fit. An early render lost search entirely because the menu claimed the full row. Testing with the menu open caught it.

### Where the code lives

Follow one interaction through the files. For example, the editor reserves a strip, the strip lays out the tabs, the painter draws their outlines, and the existing editor code handles a click.

| Responsibility | Files and entry points |
| --- | --- |
| Style registration, options, loading and saving | [styles/mod.rs](crates/interface/src/ui/styles/mod.rs) owns `UiStyle`, `painters`, `scan`, `switch` and the option schemas. [styles/graphic.rs](crates/interface/src/ui/styles/graphic.rs) owns `LOOKS`, `Face`, defaults and painting. |
| Colors and contrast | [theme.rs](crates/core/src/theme.rs) defines Code Dark and Code Light in `PALETTES`. `frame` sits behind the panes, `panel` fills tool windows, `bg` fills the editor and `soft` colors secondary text. |
| Window layout and actions | [layout.rs](src/app/layout.rs) reserves the panes and dividers. [app/shell.rs](src/app/shell.rs) routes actions. [shell/code.rs](src/app/shell/code.rs) contains `command_center`, `code_tabs` and `code_actions`. |
| Shared controls | [ui/shell.rs](crates/interface/src/ui/shell.rs) draws bars and pane titles. [window_controls.rs](crates/interface/src/ui/window_controls.rs) connects button geometry to hit testing. |
| Editor and PDF tabs | [tabs.rs](crates/interface/src/ui/tabs.rs) handles labels, scrolling, selection and closing. [widgets.rs](crates/interface/src/ui/widgets.rs) lays out the button. `paint_tab_track` and `paint_tab` draw behind it. |
| Project navigation | [project_tree.rs](crates/interface/src/ui/project_tree.rs) lays out rows. [file_icons.rs](crates/interface/src/ui/file_icons.rs) maps file types to icons and tints. |
| Menus, dialogs and settings | Start with `visuals`, `paint_row`, `popup_frame`, `modal_frame` and `paint_button` in the graphical painter. Inspect [dropdowns](crates/interface/src/ui/widgets.rs), [dialogs](crates/interface/src/ui/dialogs.rs), [Quick Open](crates/interface/src/ui/finder.rs) and [Settings](crates/interface/src/ui/settings_modal.rs) for local layout decisions. |
| Tests and translations | [App tests](src/app/tests.rs) exercise whole frames. Geometry tests live beside the painters. Route new UI text through `tr` and add [Brazilian Portuguese translations](crates/core/locales/pt-BR.toml). |

### Add a sibling style

Here is the Code entry in `LOOKS`, reformatted to show the pieces you can replace.

```rust
Look {
    id: "code",
    name: "Code",
    about: "Curved tabs, compact menus and a project search bar",
    themes: Some(["Code Dark", "Code Light"]),
    font: crate::ui::fonts::SCREEN,
    radius: 6,
    gap: 4.,
    face: Face::Code,
},
```

The entry supplies defaults. Changing `radius` alone will leave the bottom of the active tab untouched. To change that outline, follow `Face::Code` into `paint_tab`, then `joined_tab`. To move the entire strip, start in `code_tabs` instead.

1. **Register the design.** Give it a stable ID, display name and short description in `LOOKS`. Update the array length and the built-in list test. The painter registry iterates over `LOOKS`. Use a new `Face` when the design needs distinct drawing rules. Follow the compiler through the exhaustive matches.
2. **Separate color from geometry.** Give the look a dark and light pair if it needs one. Check `themes_for` when switching styles. It preserves a theme chosen outside the built-in style pairs. Test with an unrelated palette to catch hard-coded colors.
3. **Keep the new layout local.** For a custom shell, put the style-specific composition in `src/app/shell/<id>.rs` and declare the module in `src/app/shell.rs`. Keep `src/app.rs` unchanged. Code uses `UiStyle::code()` so user presets based on Code inherit its behavior. Prefer an existing style method when one already describes the difference.
4. **Reuse behavior.** Give the new geometry real Texterm actions. Check `is_awake` and `fits` for module and format support. Continue to use the shared tab strip, focus handling and resize dividers. Leave the [detached PDF window](src/app/pdf_window.rs) able to draw from its own state.
5. **Expose only useful knobs.** For a new configurable dimension, trace one existing option through the schema, defaults, `read`, `write`, Settings and persistence. A new key in a TOML example alone cannot create a control.

Keep font and texture work outside `ctx.data_mut` and `ctx.fonts` closures. In particular, calling `load_texture`, `fonts_mut`, `set_fonts` or `set_pixels_per_point` while those locks are held can deadlock egui.

## Check the result against the images

Capture the same files, active tab, panel widths and pointer state at the original window size. Place the two images side by side or overlay them at half opacity. Compare the big boundaries first, then baselines and spacing, then color and hover states. A three-point error in row height becomes a thirty-point error by the tenth file.

Repeat at a smaller size and a different scale. Try long paths, duplicate filenames, `ç ã é 😀`, unsaved tabs, keyboard navigation, disabled modules, a detached PDF and a return to Modern and TUI. Verify that clicks land where the controls are drawn.

Run focused tests while working on the feature. For Code, these cover the curved geometry and the menu competing with search.

```sh
cargo test -p texterm-interface code_tabs_meet_the_editor_on_both_sides
cargo test --bin texterm code_keeps_project_search
```

Before sharing a Rust change, run the repository checks from the root.

```sh
cargo fmt --all --check
cargo check --locked
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
python3 tools/loc.py --check
```

The line counter uses Git's tracked files. Include new modules when checking the final total. Record failures that also occur on the unchanged checkout separately from regressions.

## Give the work to an AI coding assistant

Attach the numbered reference images, a Texterm baseline and the exported `STYLE_SPEC.md` and `_template.toml`. For a new layout, give the assistant the repository and permission to build and inspect a local test window. For a preset, choose **TOML only** below. Replace the bracketed text. Put the most important visual details first.

After the first render, give feedback in terms of a location, a state and a visible difference. For example, “In image 02, the inactive label stays still when the close icon appears. In the build, it moves left. Reserve the icon space and capture both states again.”

### Copy this prompt

```text
Build a selectable Texterm interface called [name] with the stable ID [id].
I want [a new Rust style with matching themes / TOML only].
The screenshots use [window dimensions, display scale, zoom and fonts].
My three non-negotiable visual details are [one], [two] and [three].
Keep [Texterm features] easy to reach.

Use [01] as the authority for the full layout and [02–08] for the states
they show. The Texterm "before" image documents existing functionality.
Derive the design from the target images. If an existing style has the
wrong silhouette, implement the missing geometry within the chosen scope.
Never use a screenshot as the interface or add decorative fake controls.

Read AGENTS.md and docs/arquitetura.md first. Inspect the actual style
loader, painters and shell. Before editing, give me a short table mapping
each visible region to its measurements, states, Texterm action and code
owner. Mark estimates and missing views. Then continue with implementation.

Cover the title bar, window controls, activity bar, tree, tabs and their
joins, breadcrumbs, editor gutter, PDF pane, dividers, status bar, menus,
tooltips, Quick Open, dialogs, Settings, buttons, fields and dropdowns.
Specify what shrinks or disappears first. Match focus, hover, selected,
disabled and unsaved states. Preserve the visual hierarchy of the reference
when mapping a feature to its Texterm equivalent.

For TOML only, use supported keys from this build. Return the file, asset
folder layout and installation steps. Identify any remaining differences
that require Rust. Do not silently substitute a loosely similar preset.

For Rust, keep the style modular and preserve the existing defaults.
Keep colors in themes, geometry in UiStyle and layout in a dedicated
module where needed. Reuse real actions, shortcuts and accessibility
behavior. Preserve module and format rules, draggable dividers, floating
panels, the detached PDF window and the other styles. Use assets I supply
or that can be redistributed. Add no dependencies.

Render the result at the reference size and a narrower size. Compare
each supplied state against the corresponding image, correct mismatches,
and render again. Test keyboard and pointer behavior, long Unicode names
and switching styles. Run the applicable repository checks. If rendering
is unavailable, say which visual details remain unverified.

Return the changed files, activation steps, comparison screenshots,
test results and remaining differences. Separate observed results from
assumptions. Explain where I can change the design next.
```
