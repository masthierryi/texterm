---
name: texterm-ui
description: Conventions for modifying texterm UI, UiStyle, settings, and window controls in src/app/ and crates/interface/src/ui/.
---

When editing UI code in `src/app/` or `crates/interface/src/ui/`:
- Locate target blocks via `rg -n` first; never read whole files.
- Preserve separation between `UiStyle` (layout/geometry) and `themes/*.toml` (colors).
- Ensure new widgets and window controls render cleanly in both `TUI` and `Modern GUI` modes (`egui` `UiStyle` implementations).
- Never call `ctx.load_texture` or `ctx.fonts_mut` inside `ctx.data_mut(...)` or `ctx.fonts(...)` closures.
