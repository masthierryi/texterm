---
name: texterm-infra
description: Conventions for cross-platform paths, PDFium loading, CLI bench, local history, and self-hosted yrs collaboration.
---

1. **Cross-Platform Paths & PDFium:** On Windows preserve `%APPDATA%\texterm` for configuration and `%LOCALAPPDATA%\texterm` for local data and caches, merging missing files from legacy locations. Elsewhere use `dirs::config_dir()` and `dirs::cache_dir()`. Resolve `pdfium.dll` / `libpdfium.so` / `libpdfium.dylib` next to `std::env::current_exe()` before system paths.
2. **Peak RSS (`--bench`):** Use `GetProcessMemoryInfo` (`PeakWorkingSetSize`) on Windows, `VmHWM` from `/proc/self/status` on Linux, and `libc::getrusage(RUSAGE_SELF)` on macOS.
3. **Self-Hosted Collab (`texterm serve`):** Default `--bind` MUST be `127.0.0.1:8420` (warn on `0.0.0.0`). Use `rusqlite` (`bundled`, WAL mode) + `yrs` (`StateVector`, `encode_diff_v1`, `Update::decode_v1`). Store comments and Track Changes in synced metadata maps—never mutate `.tex` files with comment syntax.
