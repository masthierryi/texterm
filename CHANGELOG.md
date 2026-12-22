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
- **Automatic recipe,** the default for new installations: texterm reads the document and chooses pdfLaTeX, XeLaTeX or LuaLaTeX, and Biber, BibTeX and MakeIndex when they are needed. It needs neither Perl nor `latexmk`. Any recipe skips, or swaps, a bibliography program that the document does not use.
- **When another program changes an open file,** a window explains the choices: compare the two texts, keep yours or use the file on the disk.
- **Table window like a spreadsheet:** type over cells, arrows, Tab and Enter, headers that select rows and columns, copy and paste with Excel, undo, bold and italic, a right-click menu, tooltips and the LaTeX code. A tab builds matrices with a live preview.
- **Template gallery** with covers, and a button that opens the folder of your own.
- **Fast Mode** draws several pictures in one figure (`\subfloat`, `\subcaptionbox` too), all citation commands with their pages, theorems by the name the document gives them, repeated and merged table columns, more text commands, `verbatim`, `minted`, Beamer blocks and ABNT environments. The table of contents is numbered and follows `\input`, `\include`, `\subfile` and `\import`. Commands that are not drawn keep their syntax colors, and spacing commands look like comments.
- **AI suggestions** of several lines. Tab takes them, `Ctrl+Right` takes a word, typing the same letters goes on with them and Esc closes them. When none comes, the status bar says why.
- Project tree: several files at once with Ctrl and Shift, a menu on the empty area, the Delete key, and hidden folders, deleted files included, which can be put back.
- Editor: selection by words and lines with double and triple click, line numbers that select lines, `Ctrl+G`, `Ctrl+Shift+K`, `Shift+Alt+Down`, copy and cut of the whole line, PageUp and PageDown, and a find bar with a counter that marks every match.
- PDF: a scroll bar, a field for the page number, a visible button for its own window and pages in the middle of the pane.
- The live preview strip can be resized, and its text grows with it.
- Search in every cheatsheet. The log can hide the name of the user.

### Changed

- Jumps between text and PDF are marked in a color of their own, strong pink by default. A double click in the PDF moves the keyboard to the text; the other way it stays in the text unless Settings says otherwise.
- Run saves every edited file first. While it runs, Stop is where Run was and Draft Run stays in place, disabled.
- The recipe chosen in the menu is the one that Run uses next.
- "Show advanced settings" is only in General and works for all tabs. The theme gallery is folded, with light, dark and system separated.
- The session chat was redrawn: bubbles, several lines, `@` for people and files, and Esc closes it.
- Snippets no longer start inside a `\command`; autocomplete does.
- `?` no longer opens the PDF shortcuts.

- Settings list the common options first. **Show advanced settings** lists all of them, and the search always finds them. Only two options left: `git_enabled`, which repeated `git_mode`, and `pdf_last_clean_on_error`, which nothing read.
- TikZ externalization, which enables shell escape, never turns on by itself: recipes marked `optimized` used to do it.
- The AI key moved from `config.toml` to its own file in the local data folder.
- The code is split into five crates. See `AGENTS.md`.

### Fixed

- **Jumps in Beamer slides.** In three presentations, exact jumps from the PDF went from 40.6 % to 100 % of 456 words. Beamer was missing from the earlier measurements.
- The PDF no longer swings up and down after a jump to a page shorter than the pane.
- A file that cannot be saved shows its message once, suggests "Save as" and no longer blocks the program from closing.
- Ending or changing a session took seconds in large folders: 3,000 files went from 12.3 s to 0.75 s in a debug build. The isolated copy includes the PDFs that are figures of the document.
- Dragging from below the last line selects text, and a right click keeps the selection.
- Text selected in the log can be copied with `Ctrl+C`.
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
