# texterm platform compatibility

| Platform | Status | Verification |
| --- | --- | --- |
| Windows | Tested | Primary development platform |
| macOS | Experimental | Not yet verified on real hardware |
| Ubuntu (Linux) | Experimental | Not yet verified on real hardware |

## Window appearance

Windows uses DWM for Mica and Acrylic where available. If the system disables transparency or the effect is unavailable, try plain alpha or a solid background. Settings and popup backgrounds stay opaque.

On macOS, check the alpha of the Metal view (`MTKView`) and its backing layer. Native vibrancy requires a separate visual effect view. Treat it as unverified. On Ubuntu, X11 transparency requires a compositor. Wayland behavior depends on the compositor and client-side decorations (CSD). Check NVIDIA driver and compositor combinations for opaque areas or flicker.

Grain is a reusable noise texture drawn over translucent surfaces. It works independently of native backdrop effects and requires no blur shader.

## TeX tools and Stop

Check that the launching environment can find `pdflatex`, `lualatex`, `xelatex`, `latexmk`, `biber` and `bibtex` as required by the chosen recipe. A macOS GUI launch may have a different `PATH` from a terminal. Check `/Library/TeX/texbin` and `/opt/homebrew/bin` or configure absolute executable paths. On case-sensitive Linux filesystems, match the spelling and case of input, bibliography and graphics filenames.

Stop targets the Windows Job Object with a process-tree fallback. On POSIX systems it targets the process group. A tool that detaches from the group may outlive the build.

## PDFium

Use a native library matching the running process architecture. Place it beside the executable and check system loader paths if loading fails.

| Platform | Library | Checks |
| --- | --- | --- |
| Windows | `pdfium.dll` | Match the executable architecture and install required runtimes. |
| macOS | `libpdfium.dylib` | Match Intel or ARM, including when using Rosetta. Check dependent libraries, `@rpath`, code signing and Gatekeeper. |
| Ubuntu | `libpdfium.so` | Match x86_64 or arm64. Check glibc compatibility and dependent library lookup via rpath or the system loader. |

## Input, dialogs and window controls

Check Cmd shortcuts on macOS against Ctrl bindings on Windows and Linux. Test Option combinations with an accent-producing keyboard layout. Verify native file dialogs on Windows and macOS, and XDG Desktop Portal or GTK dialogs on Ubuntu. Check custom titlebar hit areas around macOS traffic lights and Wayland CSD, especially after display scaling changes.

## SyncTeX

In-app jumps require the built-in PDF viewer. Literal UTF-8 accents such as `ç ã é` work. TeX escapes such as `\'a` and `\c{c}` rely on normalized matching within ±4 lines. If no reliable match is found, the cursor may remain on the approximate line.
