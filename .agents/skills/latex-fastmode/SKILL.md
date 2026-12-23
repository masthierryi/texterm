---
name: latex-fastmode
description: Rules for Fast Mode LaTeX parsing, HeightMap layout, and live preview rendering.
---

When modifying Fast Mode (`crates/interface/src/preview/` or `HeightMap` in `crates/editor/src/editor/heights.rs`):
- Keep `HeightMap` vertical offsets and line spacing non-overlapping across nested blocks and math environments.
- Preserve existing `latex_rust` math rendering and click-to-jump source line mappings.
- Validate changes against `examples/thesis_benchmark/main.tex` when present.
