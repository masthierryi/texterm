Another feature that could be implemented. It would give a acrylic appearance on settings. for the future. ignore. (prompt)



$texterm-ui $rust-check
Use `rg` to inspect ONLY `Settings` modal, menus/dropdowns/popups, unified `Transparency` config/settings controls, and `wgpu`/rendering setup (`src/main.rs`, `src/ui/styles/`, `src/ui/settings_modal.rs`, `src/ui/menu_bar.rs`, `src/ui/widgets.rs`). Do NOT read `HANDOFF.md`, `docs/`, `CHANGELOG.md`, or `target/`.

GLOBAL CONSTRAINTS:
- Keep this change strictly isolated, minimal, and easy to revert cleanly in a single commit.
- Do NOT run `cargo build --release`. Use debug `cargo test` only.
- Do NOT run `git push`, create tags, or touch `Cargo.toml` version / `README.md`.
- Do NOT touch unrelated features, compiler logic, or legacy `termtex` migration strings.

Goal: Implement true framebuffer punch-through compositing on `Settings` modal, `Settings` internal cards, menus, and dropdowns so the underlying editor/PDF does NOT bleed through them — only what is behind the `texterm` OS window shows through, matching the surface's configured alpha.

1. Config & toggle (easy runtime A/B testing):
   - Add `punch_through_surfaces: bool` (default `true`) to `Config` under `Settings -> Appearance -> Transparency` (respecting `Config` round-trip and migrations). When `false`, fall back directly to standard `SourceOver` fills.

2. Isolated module `src/ui/punch_through.rs` using `egui_wgpu::Callback`:
   - Implement a 2-pass rounded-rectangle SDF (`cov` in `[0.0, 1.0]`) WGSL callback (zero jagged corners, works across standard `wgpu` adapters without exotic extensions):
     - Pass 1 (selective clear): `color` and `alpha` blend factors `src = Zero`, `dst = OneMinusSrcAlpha`, fragment outputs `vec4(0.0, 0.0, 0.0, cov)`, transforming destination `dst` to `(1 - cov) * dst`.
     - Pass 2 (surface fill): `color` and `alpha` blend factors `src = One`, `dst = One`, fragment outputs `cov * vec4(rgb_s * a_s, a_s)`, transforming destination to `(1 - cov) * dst + cov * (rgb_s * a_s, a_s)`.
   - Match the exact color-space convention (`sRGB` vs. linear) used by the active `wgpu` target format (e.g. `Bgra8UnormSrgb` vs `Unorm`) and `egui_wgpu` shader so punched fills match non-punched UI fills with zero tint shift.
   - Support crisp `0.0` corner radius for `TUI` and rounded corners for `Modern GUI`, respecting scissor/clip rects and `pixels_per_point`.
   - If the renderer is not `wgpu` (or inside headless `egui` tests), skip the GPU callback cleanly and emit standard `SourceOver` fill with no panic.

3. Layering & grain rules:
   - `Settings` modal: keep the outer dim scrim (`SourceOver`) AROUND the modal rect, emit punch-through strictly on the interior modal rect (never covering drop shadow regions), then draw uniform `grain`, border, text, and widgets normally via `SourceOver`.
   - Internal cards inside `Settings`: punch through the modal fill strictly inside the card rect so cards NEVER accumulate double opacity or double `grain`.
   - Menus, combo boxes, and dropdowns: emit punch-through strictly inside the popup background rect (excluding shadow) before uniform `grain`, border, and text/icons. Respect the configured `Floating Surfaces` opacity slider without forcing a hidden opaque floor (clamp only against pathological values if already clamped by the slider).
   - NEVER lower opacity on text, icons, glyphs, or checkboxes.

4. Tests & verification:
   - Add unit tests for `punch_through_surfaces` `Config` round-trip, rounded-rect SDF coverage helper (if shared in Rust), and headless `egui` rendering with `punch_through_surfaces = true` and `false` (no panics, bounds valid).
   - Validate WGSL shader compilation/syntax if possible with `cargo check` / `naga` tests, and explicitly note what requires live Windows visual verification (DWM `Plain Alpha` vs `Mica` / `Acrylic`, sRGB tint match, AA corners, shadow edges).
   - Run:
     `cargo fmt --check` (run `cargo fmt` only on modified files if needed)
     `cargo test -- ui::punch_through ui::settings_modal ui::styles ui::menu_bar config::`
     `cargo test`
   - Output a short summary of changed files and any rendering caveats to inspect visually on Windows.