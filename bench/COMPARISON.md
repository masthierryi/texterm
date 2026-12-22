# Benchmark Comparison — Multi-File Thesis (`examples/thesis_benchmark/main.tex`)

## Test Environment
- **OS:** Windows x86_64
- **CPU:** Intel Xeon E5-2640 v4 (`Intel64 Family 6 Model 79 Stepping 1`)
- **RAM:** 15.9 GB
- **TeX Distribution:** TeX Live 2026
- **texterm build:** `0.1.0-alpha.3` (`--release`, headless `--bench` and GUI tested separately)

## 1. Headless CLI Benchmark (`texterm --bench`, median of 5 runs)

| Measurement (5 runs) | Debug (`cargo run`) | Release (`--release`) |
|---|---:|---:|
| Config + theme + snippet load | 17.214 ms | 3.188 ms |
| Fast Mode `HeightMap` + math layout | 181.185 ms | 17.334 ms |
| Full build (`latexmk`, engine-bound) | 11795.451 ms | 11460.680 ms |
| Incremental rebuild (`latexmk`, engine-bound) | 4090.628 ms | 4057.408 ms |
| Peak RSS (headless `texterm` process only) | 26.871 MiB | 16.402 MiB |

## 2. GUI Editor Comparison (Pre-Compiled PDF + Folder Open)

| Editor | Private RAM (MiB) | Total Working Set Sum (MiB) | Peak Working Set Sum (MiB) | Time to Display Pre-Compiled PDF | Live Side Preview Latency |
|---|---:|---:|---:|---:|---:|
| **texterm (`--release`)** | 151 | 213.1 | 222.7 | Instant | 17.3 ms layout (Fast Mode, no TeX) |
| **TeXworks** (2 processes) | 24.5\* | 83.1 (55.7 + 27.4) | 91.9 (64.3 + 27.6) | Instant | None |
| **VS Code + LaTeX Workshop** | 1339 | 1899.3\*\* | 2538.4* | ~2 s | 2–3 s (SnapTeX) |

\* LaTeX-Workshop, SnapTex, HyperSnips extensions so it would be equivalent to texterm; multi-process Electron sums overcount shared OS/Chromium DLL pages in `WorkingSet64`.

\*\* Only main.tex loaded, not all files in folder.

## Methodology & Trade-Off Notes
- **Units:** PowerShell `1MB` corresponds to `1,048,576` bytes (`MiB`).
- **Headless vs. GUI:** The `16.402 MiB` figure measures only the headless `--bench` CLI without a `wgpu` window, GPU swapchain, or PDFium context; GUI memory is reported separately.
- **Why TeXworks uses less RAM:** TeXworks uses Qt/Poppler without a GPU-accelerated `wgpu` rendering pipeline, Fast Mode caches, snippet/folding engines, or backdrop composition.
- **Why compile times are not compared across editors:** Overleaf executes on remote servers with different hardware/caching, and local editors invoke different default recipes and flags. `latexmk` timings above reflect external TeX engine cost on this machine, not editor latency.

# Compile-on-Save Benchmark (Preliminary)

* **Document:** `examples/thesis_benchmark`
* **Engine:** `pdfLaTeX`
* **TeX Distribution:** TeX Live 2026 (both in Overleaf and texterm)
* **texterm build:** `0.5.0-beta.1`
* **Network (Speedtest):** 607.47 Mbps download, 48.14 Mbps upload, 29 ms idle/upload ping, 40 ms download ping
* **Runs:** `n = 2` (frame-accurate video comparison using matching start/end visual cues)

| Run | texterm (raw) | texterm (s) | Overleaf (raw) | Overleaf (s) | Delta (Overleaf − texterm) |
| --- | --- | ---: | --- | ---: | ---: |
| 1 | `05.54 -> 09.48` | 3.94 | `16.49 -> 21.21` | 4.72 | +0.78 s |
| 2 | `50.33 -> 54.24` | 3.91 | `23.19 -> 27.56` | 4.37 | +0.46 s |
| **Mean** | — | **3.93** | — | **4.55** | **+0.62 s (13.6% faster, 1.16×)** |

*Caveats: Preliminary small sample (`n = 2`). Overleaf latency varies with server queue, subscription tier, and routing. Hardware specs, debounce inclusion, warm vs. cold cache state, and start/end event definition should be documented before drawing broader conclusions.*

