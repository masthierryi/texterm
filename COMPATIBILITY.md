# Compatibility

What was tried, where, and what was not. "Tested" means that somebody ran it, not that it should work.

## Systems

| System | Status | What was done for `0.6.1-beta.1` |
| --- | --- | --- |
| Windows 10 and 11, x64 | Main platform | Earlier alphas are used daily on it. This version was built for Windows and its installer was run in Wine 9: install, launch, install over, `--version`, uninstall. The window opened there with OpenGL and Vulkan; DirectX 12 of Wine fails, and the program changed to OpenGL by itself. It was not yet run on a real Windows machine by the authors of this change |
| Ubuntu 24.04, x64 | Experimental | The whole test suite; the TeX, Typst and Pandoc suites, where one test did not pass because the `latexmk` of that machine refuses the settings of a project; and the window in a virtual X11 display with software rendering. Not tried on a real desktop, nor on Wayland |
| Other Linux distributions | Untested | Needs glibc 2.39 or later, or a build from source |
| macOS, Apple Silicon and Intel | Not tried | The release workflow is written to build a package and run the tests on a Mac of GitHub; it had not run yet when this was written. The code was checked for this system by the compiler; nobody has opened the program on a real Mac |
| ARM, any system | Untested | |

## Engines

The tests that need real programs, run on Ubuntu 24.04 with TeX Live 2023, Typst 0.15 and Pandoc 3.1:

| | Compiles | Jumps by word |
| --- | --- | --- |
| pdfLaTeX, XeLaTeX, LuaLaTeX | yes | exact |
| BibTeX, Biber, MakeIndex | yes, run only when needed | |
| `latexmk` recipes | yes; needs Perl | exact |
| Beamer, memoir, abnTeX2, IEEEtran | yes | exact |
| Typst | yes | best effort |
| Pandoc with pdfLaTeX, XeLaTeX, LuaLaTeX, Typst, WeasyPrint, wkhtmltopdf | yes | best effort |
| ConTeXt, plain TeX, pTeX | only through a recipe of your own, untested | |

An earlier matrix of 16 tests also passed on Windows with TeX Live 2026. MiKTeX is supported (packages are installed on first use) and is not part of the automated tests.

## What the system must have

| Need | Windows | Linux |
| --- | --- | --- |
| A driver with OpenGL 3, Vulkan or DirectX 12 | with the graphics driver | Mesa is enough; without a card, `LIBGL_ALWAYS_SOFTWARE=1` |
| PDFium | comes in the package, `pdfium.dll` | comes in the package, `libpdfium.so` |
| A place for keys | Credential Manager | GNOME Keyring or KWallet; without one, a key lasts until the program closes |
| File dialogs | the system's | XDG Desktop Portal or GTK 3 |
| Transparency | DWM: Mica on Windows 11, Acrylic on 10 and 11 | a compositor |
| Color emoji | Segoe UI Emoji | Noto Color Emoji, or another color font |

PDFium must have the architecture of the program. `TEXTERM_PDFIUM_PATH` points to another copy.

## Differences to expect

- **Case of names.** A figure called `Fig.PNG` and written `fig.png` compiles on Windows and not on Linux.
- **Stop** ends the whole Job Object on Windows and the process group on Linux. A program that leaves its group survives.
- **Accents typed as commands** (`\'a`, `\c{c}`) are matched to the letters of the PDF by their normalized form.

## Services

| | Tried with |
| --- | --- |
| TeX, Typst, Pandoc, Git | The real programs |
| Credential store | The real one on Linux (GNOME Keyring) and the one of Wine; the real ones of Windows and macOS are in the CI |
| Session on one computer | Real processes |
| Direct session | Real processes and a real iroh relay, all on one computer. Not between two homes, nor through the public relays |
| Tailscale | An imitation of its answers |
| Crossref, arXiv, Zotero, Mendeley, GitHub, GitLab, Gitea, the template gallery | Imitations of the services |
| AI: Ollama, OpenAI, Gemini, OpenRouter | An imitation of the API |
