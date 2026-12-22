# Changelog

## Unreleased

### Added

- **A new graphical interface,** arranged like IntelliJ: rounded panes over a frame of another shade, a main toolbar (menu, project, branch, recipe, run), bars of tool window buttons with an alert when there are problems, a trail to the open file in the status bar, and new icons. New installations start with it; the TUI style is unchanged and one click away.
- **Zed color themes.** One, Ayu and Gruvbox from Zed are included, and any Zed theme `.json` works in the `themes` folder. `Ctrl+Alt+T` opens a selector that shows each theme on the whole window while you move; Settings has a gallery. A light and a dark theme can follow the system, and `Ctrl+Alt+L` switches between them.
- Inter and JetBrains Mono come with the program, so the graphical style looks the same on every system.
- **A new SyncTeX engine.** Every printed word is paired with its source by reading the page as a whole, so repeated words, hyphens, footnotes, floats, formulas and the table of contents land on the exact word. On documents it was not tuned for (16,230 words), the exact word was found in 99.5 % of the jumps from the PDF and 99.6 % of those from the source; the previous engine reached 73 % and 88 %. It also works without a map, as in Typst and Markdown.
- **Insert menu:** symbols by name or meaning (`Alt+S`), equation builder with preview (`Alt+E`), tables with merged cells (`Alt+T`), references from the project, Crossref, arXiv and Zotero (`Alt+R`). Needed packages are added to the preamble.
- **Autocomplete** draws symbols and offers citations, labels, files, commands and environments of the project.
- **Spell check** offline in several languages at once, with corrections in the right-click menu. Dictionaries are downloaded in Settings > Editor.
- **Portuguese interface,** complete, and a language chooser in Settings > General. A `.toml` file in `locales` adds a language.
- **Templates** (File > New from template), and your own in the `templates` folder.
- Files dropped on the editor become figures and `\input`s.
- PDF links work. `Alt+Left` returns.
- The PDF can live in its own window (View menu).
- Session chat with `@mentions`; new comments and replies are announced.
- Markdown (Pandoc) and Typst files compile to PDF.
- `texterm thesis.tex` opens a file or folder.
- Up, Down, Home and End walk wrapped lines row by row. Typing a bracket or `$` over a selection wraps it; `)`, `]` and `}` use `\left` and `\right` in math.
- **Go to anything (`Ctrl+P`).** One search for files, commands, sections and labels of the whole project, with or without accents. `>` keeps commands, `#` sections, `@` labels.
- Vim: `x X s S A I D C r J ~ n N ^ % { } .` and counts before `G`.
- The PDF viewer reloads a PDF rebuilt by another program.

### Changed

- Settings list the common options first. **Show advanced settings** lists all of them, and the search always finds them. Only two options left: `git_enabled`, which repeated `git_mode`, and `pdf_last_clean_on_error`, which nothing read.
- TikZ externalization, which enables shell escape, never turns on by itself: recipes marked `optimized` used to do it.
- The AI key moved from `config.toml` to its own file in the local data folder.
- The code is split into five crates. See `AGENTS.md`.

### Fixed

- Text in a language whose dictionary is not installed is no longer underlined whole. Logs and data files are not spell checked.
- Translucent panes let the same light through in the editor, the PDF and its status row.
- Precompiled preambles work when the user folder has a space (`C:\Users\John Doe`), and with memoir and abntex2 under LuaLaTeX.
- A finished build is no longer rejected as "Incomplete PDF or SyncTeX output" because of its map. An incomplete map only loses the map.
- A `.bbl` left in the project by another program is not used in the first pass.
- Externalized TikZ pictures are found by LuaLaTeX when the preamble is precompiled.
- The frame of the Problems panel no longer covers the PDF.
- Saving no longer overwrites changes made by another program without asking.
- Saving keeps symbolic links and file permissions on Linux and macOS.
- `%` inside `\url` no longer raises false errors.
- Long AI answers are not cut at 90 seconds.
- Outside a project, a file is never compiled through an unrelated document of a folder above.
- Deleting a folder closes the tabs of its files.
- Highlighted rows are readable, and the Fast Mode switch no longer overlaps its icon.

### Faster

- Fonts are scanned while the window opens. Pictures are decoded in the background.
- Typing no longer reads unchanged project files again.
- Release binaries use the `dist` profile, about a third smaller.
