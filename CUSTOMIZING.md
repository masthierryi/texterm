# Build a Texterm interface from screenshots

Start with the detail you would miss most if it disappeared. If a tab curves outward into the editor, trace the tab outline, the end of the strip and the surface that supplies its fill. Each becomes a separate implementation decision.

Use the [TOML example](#make-a-style-without-compiling) for a personal preset, the [Rust walkthrough](#build-a-new-style-in-rust) for a new design or the [AI instructions and prompt](#give-the-work-to-an-ai-coding-assistant) for a guided implementation.

![Workspace showing the project tree, two source tabs, centered search and a PDF pane](assets/screenshots/code-workspace.png)

*Example workspace at 1420 x 880. Measure the shared edges of the toolbar, tabs, editor and viewer before adjusting individual controls.*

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

This preset gives tabs equal widths. Switch to `tab_sizing = "fit_text"` to size each tab by its contents. The width in characters applies only to `equal_width`. The base painter supplies the tab outline.

- Use a filename stem of up to 48 ASCII letters, digits, spaces, hyphens or underscores. Avoid a leading space or underscore. Built-in IDs and `skinned` are reserved.
- Use a built-in ID for `base_style`. Check the exported specification for supported IDs and the options each base accepts. An unknown ID can silently fall back to the default painter.
- For custom window controls, add `icons_dir = "Paper Desk/icons"` and put `pin.svg`, `minimize.svg`, `maximize.svg` or `close.svg` there. Missing controls use built-in drawings. This hook covers the window controls. The other icons come from [Texterm's sheets](crates/interface/data/icons), in one of six finishes: `icon_style` takes `vector`, `tinted`, `tiles`, `drafting`, `pixels` or `stickers`.
- For textured buttons, add `assets_dir = "Paper Desk/assets"` and place `button.png` there. The renderer splits it into a 3 × 3 grid so the corners keep their shape as the button grows. Relative paths start in `styles/`.

Share the TOML and its asset folders together. Include the theme separately and name it in the installation instructions. A recipient needs a build that knows the base style.

## Build a new style in Rust

Read the [architecture map](docs/en/architecture.md) and [contribution guide](CONTRIBUTING.md) first. Run `cargo run --locked` from the repository root to see the current interface. Take a baseline screenshot before editing.

### Turn visual details into implementation rules

For each visible element, identify its geometry, behavior and acceptance test. The following examples show how to translate a reference into decisions that can be tested independently.

| Reference detail | Decision in Texterm | How to check it |
| --- | --- | --- |
| Project name in the middle of the title bar | Open Quick Open from the project name. The arrows cycle buffers. | Keep menus visible. Click the name, then try both arrows with two files open. |
| Tab flowing into the document | Paint rounded top corners and a small mesh on each bottom edge. Fill all three pieces with the editor background. | Put the active tab between two inactive tabs. Look for a seam or a clipped curve. |
| Actions at the right edge of the editor group | Reserve room for PDF, Fast Mode, Compile or Stop, and compile-on-save. Put recipe selection in the status bar. | Narrow the pane, hide tabs, and disable an optional module. Check which actions remain available. |
| Compact settings window | Put search above both columns, stack labels above fields, and use square checkboxes. Keep Save and Cancel. | Search by keyboard, change a value, cancel, reopen and check the value. |
| Floating command palette | Anchor Quick Open near the top with a focused field and a highlighted result. | Compare it with a normal dialog. Their placement and backdrop differ. |

Measure in logical egui points. Divide the pixel measurement by the capture's pixels per point. Use `graphic::unit` for dimensions that follow UI font size.

- **Tab shape.** For an outward curve, cap the radius by both height and width. An example is `(height * 0.23).min(width * 0.25)`. Paint the wings as meshes and keep the rectangular tab as the click target. Reserve the close button space so that replacing a dirty dot leaves the label in place.
- **Search placement.** Reserve space for menus and window controls first. Center search within the remaining interval and cap its width. Test with the longest translated menu visible.

### Where the code lives

Follow one interaction through the files. For example, the editor reserves a strip, the strip lays out the tabs, the painter draws their outlines, and the existing editor code handles a click.

| Responsibility | Files and entry points |
| --- | --- |
| Style registration, options, loading and saving | [styles/mod.rs](crates/interface/src/ui/styles/mod.rs) owns `UiStyle`, `painters`, `scan`, `switch` and the option schemas. [styles/graphic.rs](crates/interface/src/ui/styles/graphic.rs) owns `Look` (the measures, the font, the themes and the icons), `Skin` (how each piece is painted; its functions already draw Modern) and the list `SKINS`. Each other style is a file beside it: `orchard`, `studio`, `blocks`, `doll` and `code`. |
| Colors and contrast | [theme.rs](crates/core/src/theme.rs) registers palettes: complete ones in `PALETTES`, and ones made from eight colors in `OF_STYLES`. `frame` sits behind the panes, `panel` fills tool windows, `bg` fills the editor and `soft` colors secondary text. |
| Window layout and actions | [layout.rs](src/app/layout.rs) reserves the panes and dividers. [app/shell.rs](src/app/shell.rs) builds the bars out of small pieces and routes actions. A style that arranges them in another way has a module of its own under `src/app/shell/`, as `code.rs` and `blocks.rs` do. |
| Shared controls | [ui/shell.rs](crates/interface/src/ui/shell.rs) draws bars and pane titles. [window_controls.rs](crates/interface/src/ui/window_controls.rs) connects button geometry to hit testing. |
| Editor and PDF tabs | [tabs.rs](crates/interface/src/ui/tabs.rs) handles labels, scrolling, selection and closing. [widgets.rs](crates/interface/src/ui/widgets.rs) lays out the button. `paint_tab_track` and `paint_tab` draw behind it. |
| Project navigation | [project_tree.rs](crates/interface/src/ui/project_tree.rs) lays out rows. [file_icons.rs](crates/interface/src/ui/file_icons.rs) maps file types to icons and tints. |
| Menus, dialogs and settings | Start with `visuals`, `row`, `popup_frame`, `modal_frame` and `button` in the `Skin`. Inspect [dropdowns](crates/interface/src/ui/widgets.rs), [dialogs](crates/interface/src/ui/dialogs.rs), [Quick Open](crates/interface/src/ui/finder.rs) and [Settings](crates/interface/src/ui/settings_modal.rs) for local layout decisions. |
| Tests and translations | [App tests](src/app/tests.rs) exercise whole frames. Geometry tests live beside the painters. Route new UI text through `tr` and add [Brazilian Portuguese translations](crates/core/locales/pt-BR.toml). |

### Add a sibling style

A style is a file with a `Look`, which says what is data, and a `Skin`, which says how the pieces are drawn. What you leave out is drawn as in Modern, so a new style can start with a few lines and grow while you look at it. Choose an unused ID and name.

```rust
//! Paper Desk: compact tabs and squared controls.
use super::graphic::{Brush, Look, MODERN_LOOK, Skin};
use egui::Rect;

pub struct PaperDesk;

static LOOK: Look = Look {
    id: "paper_desk",
    name: "Paper Desk",
    about: "Compact tabs and squared controls",
    radius: 0,
    gap: 4.,
    tab: 30.,
    ..MODERN_LOOK
};

impl Skin for PaperDesk {
    fn look(&self) -> &'static Look {
        &LOOK
    }
    /// The chosen row of the project tree, from edge to edge.
    fn tree_row(&self, b: Brush, rect: Rect) {
        b.painter.rect_filled(rect, 0., b.p.selection);
    }
}
```

Follow `tab` to change an outline. Follow the caller that allocates the tab strip to move the entire row. Changing a default radius only affects painters that read it.

1. **Register the design.** Save the file in `crates/interface/src/ui/styles/`, declare it in `styles/mod.rs` and add it to `SKINS` in `graphic.rs`. The list of Settings, the presets and the tests read that list. Add the name to the built-in list test and translate the `about` sentence.
2. **Separate color from geometry.** Give the look a dark and light pair in `themes` if it needs one. A style remembers its own options and theme when the person switches between styles. Test with an unrelated palette to catch hard-coded colors.
3. **Keep the new layout local.** Prefer a measure in `Look` or a function of `Skin` when one describes the difference. For a custom shell, put the composition in `src/app/shell/<id>.rs`, declare the module in `src/app/shell.rs`, and use the pieces that are there: `right_side`, `left_side`, `menu_button`, `compile_button`, `mode_switch` and the others. Presets inherit the behavior of their base painter.
4. **Reuse behavior.** Give the new geometry real Texterm actions. Check `is_awake` and `fits` for module and format support. Continue to use the shared tab strip, focus handling and resize dividers. Leave the [detached PDF window](src/app/pdf_window.rs) able to draw from its own state.
5. **Expose only useful knobs.** For a new configurable dimension, trace one existing option through the schema, defaults, `read`, `write`, Settings and persistence. A new key in a TOML example alone cannot create a control.

Keep font and texture work outside `ctx.data_mut` and `ctx.fonts` closures. In particular, calling `load_texture`, `fonts_mut`, `set_fonts` or `set_pixels_per_point` while those locks are held can deadlock egui.

### Decide what belongs on each layer

For each region, answer three questions. What should be visible through it? Does it reserve space? Which actions should receive a click or a scroll there? The answers determine where the code belongs.

| Target behavior | Implementation | Check |
| --- | --- | --- |
| Artwork visible behind toolbar buttons | Paint the artwork first in the parent. Use `egui::Frame::NONE` for the bar. Give each button its own fill and hit rectangle. | Hide the buttons temporarily. The image should continue through the entire strip, including any wrapped row. |
| Pane that pushes the editor aside | Allocate the pane before the central editor and keep the existing resize divider. | Drag the divider and verify that both panes reflow. |
| History floating over the workspace | Allocate one `egui::Area` after the panes, with a stable ID and a bounded scroll area. Skip the equivalent dock while this presentation is active. | Expanding history leaves the editor rectangle unchanged. Scrolling outside the overlay still moves the document. |
| Decoration crossing a pane border | Save its destination `Rect` during layout and paint it after the pane frames. | The border stays intact. Decorative pixels leave the divider draggable. |

**Trace the first opaque surface.** If a transparent bar looks black, inspect the bar frame, the parent fill and the window clear color in that order. A transparent child reveals whatever its parent painted. Keep native window transparency separate from compositing artwork inside the app. When the target is an image, place that image under the controls and check its clipping rectangle.

### Build a compact layout from available space

Start with the controls that must stay reachable. Reserve their measured rectangles, including padding and the space needed for focus outlines. Compute the remaining width from the nearest occupied edge. A narrow pane inside a wide window can need the compact layout too.

```rust
let free = (center.left() - footer.left() - gap).max(0.0);
let width = preferred_width.min(free);
let compact = width < full_row_min;
```

Measure `full_row_min` with translated text at the current UI scale. When compact, keep counts and an expand action. Move long messages and secondary actions into the expanded view. If even the compact controls cannot fit, move them to a separate row. Use the final rectangles for both painting and `ui.interact`. Give each button a stable ID, especially when a list scrolls or changes order.

Keep the active filter when expanding. Route a row click to the existing navigation action and reserve a separate click target for copying. Copy the full, privacy-filtered message before visual truncation. A user who clicks Copy should stay on the current document and line.

### Draw reusable assets and controls

- **Separate artwork from live state.** Store clean textures and icons as assets. Render labels, counts, selection marks and progress from application state. For a textured frame, keep the corners at their original size, tile the edges and fill the center separately. Check the last partial tile at an odd window width.
- **Pick a sampling rule.** For pixel art, use `egui::TextureOptions::NEAREST` and align edges to physical pixels. At a fractional scale, round each shared edge once with `(x * pixels_per_point).round() / pixels_per_point`. Cache textures by asset and visual state. Reuse the same handle across repeated icons.
- **Define fonts by role.** Set UI labels, shortcuts, input values and small captions deliberately. Keep the source editor and document renderer on their own font paths. Inspect fallback glyphs, especially arrows and check marks. A missing icon can silently become a text glyph with different spacing.
- **Treat a dropdown as a family of controls.** Follow `dropdown`, `dropdown_spacing`, `icon_row` and `divider` in [widgets.rs](crates/interface/src/ui/widgets.rs). Coordinate the frame, row relief, active mark, icon column, label and right-aligned shortcut. Reserve the icon column even when a mark replaces the icon.
- **Test local contrast.** A light dialog over a dark workspace needs its own text, weak text, caret, selection, input and warning colors. Inspect nested callouts and numeric fields in display mode and while typing. A custom painter can bypass the local `Visuals` by reading a global palette directly.

### Give indicators a precise meaning

Write down the source, unit, reset rule and empty state before drawing a meter. For a count grouped into hundreds, the label can show the exact count, the central number can show completed groups and the fill can show the fraction of the next group.

```rust
let level = count / 100;
let progress = (count % 100) as f32 / 100.0;
```

Test 0, 99, 100 and 235. The last case gives level 2 and a fill of 35%. For icons with two halves, use saturating subtraction and clamp each slot to 0, 1 or 2. Keep the outline fixed across all three states. Verify that changing one diagnostic category leaves the other category unchanged.

Keep project traversal outside the painter. Start from the current build target, follow only supported local references, stay inside the project root and deduplicate canonical paths to break cycles. Prefer open buffer snapshots over disk contents. Run file reads off the UI thread, key results by project and main file, then request a repaint. Test two independent mains, a repeated include, a cycle and an unsaved edit.

## Check the result against the images

Capture the same files, active tab, panel widths and pointer state at the original window size. Place the two images side by side or overlay them at half opacity. Compare the big boundaries first, then baselines and spacing, then color and hover states. A three-point error in row height becomes a thirty-point error by the tenth file.

Repeat at a smaller size and a different scale. Try long paths, duplicate filenames, `ç ã é 😀`, unsaved tabs, keyboard navigation, disabled modules, a detached PDF and a return to the previous interface. Verify that clicks land where the controls are drawn.

Test the first visible frame after layout settles. A new floating area can spend its first frame measuring content. During a resize, [window.rs](src/app/window.rs) can briefly replay a cached frame. Allow a fresh layout pass before comparing geometry. Capture the transition separately if you are checking for flicker.

For interaction tests, send pointer press and release in separate frames. Inspect `FullOutput.platform_output.commands` for `OutputCommand::CopyText` and assert the exact copied string. Check both sides of each width threshold, including the case where a popup is already open.

```sh
cargo test --locked -p texterm-interface every_row_family_shares_the_style_row_height
cargo test --locked -p texterm-interface dropdown_hover_description_and_selection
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

For a layered design, include a view with the overlay closed and another with it open. Specify what should show through transparent areas. For live indicators, supply a sample input and the expected value. Mark which controls may move or collapse at smaller sizes.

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

Read AGENTS.md and docs/en/architecture.md first. Inspect the actual style
loader, painters and shell. Before editing, give me a short table mapping
each visible region to its measurements, states, Texterm action and code
owner. Mark estimates and missing views. Then continue with implementation.

Cover the title bar, window controls, activity bar, tree, tabs and their
joins, breadcrumbs, editor gutter, PDF pane, dividers, status bar, menus,
tooltips, Quick Open, dialogs, Settings, buttons, fields and dropdowns.
Specify what shrinks or disappears first. Match focus, hover, selected,
disabled and unsaved states. Preserve the visual hierarchy of the reference
when mapping a feature to its Texterm equivalent.

For each transparent area, identify what is visible behind it. Describe
the paint order, clipping bounds, reserved space and pointer targets.
Use separate assets for artwork and draw live states from real data.
For each indicator, specify its source, unit, update rule and boundary
cases. Ask about ambiguous behavior before inventing a new feature.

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
and switching styles. Test both sides of every layout threshold, popup
layering, focused fields, disabled controls and copy versus navigation.
Verify that overlay actions leave the underlying editor undisturbed.
Run the applicable repository checks. If rendering
is unavailable, say which visual details remain unverified.

Return the changed files, activation steps, comparison screenshots,
test results and remaining differences. Separate observed results from
assumptions. Explain where I can change the design next.
```
