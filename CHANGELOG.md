# Changelog

## Unreleased

### Added

- **The writing helper has what a first article needs:** a whole article to start from, title, abstract, sections, table of contents, paragraphs, bold and italic, formulas inside the text, list of references, language, margins and space between lines.

### Changed

- **The writing helper is a tab of the cheatsheets.** Each way shows its result, and one format at a time: the one of the document, or another chosen beside the search.

### Fixed

- The pictures of the writing helper show their letters.

## 0.6.2-beta.1

### Added

- `texterm --import-style NAME` installs and activates a local style ZIP.

- **Styles are packages:** a ZIP of text files and pictures, imported in Settings with a preview, without compiling. [RICING.md](RICING.md) has the format, and `styles/` the ones to download.
- **Suggestions of others are told by name,** and reviewed one after the other in the comparison itself.
- **The terminal style** has its symbol, `[∫_]`, search, equation, table and references in the menu bar, and SOURCE / FAST beside the mode.
- **[Every command](docs/en/features.md#commands)** in one page: what it does, how to open it and whether it goes online.
- **[How each feature works](docs/en/features.md#how-it-works):** the use, the options and what is behind each one, in few lines.
- **More of Vim:** `:wq`, `:x`, `:42`, `:s` and `:%s`, `?`, `*`, `#`, searches with regular expressions, `;` and `,`, `dj`, `dG`, `d}` and `<<`.
- **Writing helper** (`Alt+H`), beside the cheatsheets: say what you want, such as *one equation on top of another*, and insert the code, with the same in LaTeX or Typst beside it.

### Changed

- Style captures are available on demand. Automated tests exercise style rendering and packages without comparing reference images.

- **Only Code and TUI come with the program,** and new people start with Code. Modern, Orchard, Studio, Blocks and Doll are ZIPs. Who used one of them, or its theme, icons or font, keeps the choice, sees Code and is told which file to import; the options come back with it. The styles made from them (`styles/*.toml`) too.
- **The name of the computer is never used.** Before the first suggestion or session, texterm asks how you want to be called.
- While the window changes size, the panels follow it. The last drawing is kept only where the layout is slow.
- The tabs of Code have Source / Fast and the recipes, and no longer the button of the PDF. *Move selection to a new file* is in the right button of the text.
- An open menu bar hides the search and the recipes only where there is no room for both.
- The ruler of Studio has no numbers, and the clouds of Doll repeat in two sizes.
- In the terminal style, the bar of the PDF has the height and the line of the bars beside it, and the buttons of tables and matrices have signs.
- The formulas of Fast Mode are larger, so that they look the size of the text.
- **Suggestions open straight in the comparison,** without a window before it: author, reason, file and *1 of 5* above, with Accept, Reject and Skip. *1 of 5* lists them all.
- **The program for TikZ drawings is found by itself** (TikZiT, KTikZ or TikzEdt), or you paste its path in Settings. The settings and [the docs](docs/en/configuration.md#drawings) say that it is installed apart.

## 0.6.1-beta.1

Install over the earlier version. The first opening moves your keys from `secrets.toml` to the credential store of the system and deletes that file.

### Added

- **Blank projects** on the start page, in LaTeX, Typst or Markdown, beside the templates; and **more templates** from a gallery on the internet, asked only on a click.
- **Direct sessions.** People on any network, with nothing to install or configure, encrypted from end to end by [iroh](https://iroh.computer). Who has the invite knocks first, and you open or not. A relay of your own takes one `docker compose up` ([how](docs/en/collaboration.md)).
- **Only the accounts you list** enter a session on Tailscale, confirmed by it: the login of a university or company.
- **Suggested changes,** through Git or a cloud folder, one file for each person, or as a conversation in a session.
- **The AI explains an error** and proposes the correction. Every code it suggests opens as a comparison: nothing is written until you accept.
- **Mendeley,** beside Zotero: search, cite and copy the library.
- **People with access** to the repository on GitHub, GitLab, Gitea and Forgejo: list, invite and remove.
- **Import and export** of Word, LibreOffice, HTML and others, with Pandoc, with the list of what did not cross.
- **A drawing in its own program:** the TikZ or CeTZ at the cursor opens in TikZiT, KTikZ or another, and each save there comes back.
- **Outline** of the document across its files (`Ctrl+Shift+O`), and a selection that becomes a file of its own (`Ctrl+Shift+X`).
- **Checks between files:** references and citations that nothing defines, and commands whose package is missing, added with one click. Colors and completion in `.bib`.
- **Code,** a style with the arrangement of the usual code editors, and a guide to make an interface of your own from a screenshot.
- **Aged paper** for the PDF, only on the screen: the file does not change.
- **Packages for macOS,** Apple Silicon and Intel, built by the release workflow. Nobody has opened them on a real Mac yet.

### Changed

- **Styles with a personality.** Orchard is glass, Studio a drafting table and Doll a toy box; each opens with a dark and a light theme of its own and remembers its options.
- **Blocks is a room** of oak and stone: the tools are an inventory, each error takes half a heart and each warning half of the food, the lines of the document are experience, and the log is a chat.
- **The terminal style** is one line of words, like Neovim and zathura.
- The controls of the PDF are below the page, away from the buttons of the window. `pdf_bar = "top"` puts them back.
- **Keys and tokens** live in the Credential Manager, Keychain or Secret Service, one for each address.
- A `latexmkrc` never takes part in a session, not even with an option: `--allow-latexmkrc` is gone.
- **Everything in English:** the comments of the code, the scripts and the documentation, which has a Portuguese version for who uses the program. The pages are now in `docs/en` and `docs/pt`.
- `NETWORK.md` is back, with everything that uses the network, and tests that keep it true: one reads the code, and another opens the program and fails on any connection.

### Fixed

- Builds on GitHub for Windows, Linux and macOS.
- One save that Typst did not notice turned its fast path off until the program closed.
- Code shown in the windows is monospaced in every style.
- When the driver of DirectX, Vulkan or Metal fails, the program opens with OpenGL instead of not opening.
- **The page beside the code** in a narrow window: the formulas and tables are drawn in the text, which was left as code.
- The switch between Source and Fast always fits in the window, with any language and name of project.
- The covers of the start page are sharp, and the inner windows never cover the buttons of the window.
- A block inserted before other text ends on a line of its own.
- After a change of style, or with very many different letters on the screen, the strip with the formula and the page beside the code no longer show wrong letters.
- The chosen line of the finder is seen in Blocks.
- `Enter` joins a session, in the invite field.

### Faster and smaller

| What | Before | Now |
| --- | ---: | ---: |
| Pause before a Typst preview, short document | 250 ms | 60 ms |
| Memory of its own, with a document open | 164 MiB | 149 MiB |
| Window ready, in Fast Mode | 416 to 471 ms | 275 to 363 ms |
| The PDF on the screen, from `F8` | 100 to 125 ms | 57 to 67 ms |

A letter and a build of LaTeX take the same as before. The program grew from 44 to 58 MB on Linux: direct sessions are 10 of them, and about 230 crates in the build; `--no-default-features` leaves them out. [How it was measured](docs/en/performance.md).

## 0.6.0-alpha.1

Coming from an earlier alpha: install over it. Settings, shortcuts, recipes and color themes are converted, and each old file keeps a copy beside it (`config.toml.v0.bak`). A notice lists the copies.

### Added

- **Modules that sleep.** Twenty-five parts of the program, from Typst to the PDF viewer, turn off and on while it runs. A sleeping module opens no thread, watches no file, loads no dictionary and leaves no button. At least one format stays awake.
- **Panels on any side.** Project tree, chat, PDF, preview strip and problems go left, right, top or bottom, in **Settings > Layout**. `F1` to `F4` hide the left, bottom, top and right sides, as `h j k l` in Vim.
- **Five graphic styles** next to the TUI, each with its own fonts, icons and themes. They share one table of measures, and a TOML file adds another.
- **Fast Mode as pages:** a sheet in place of the code or beside it, with the page and column breaks of the text. Beside the code it is for reading: whole paragraphs, in the font of the interface.
- **Formulas on their own line inside theorems, proofs and lists** are drawn in Fast Mode, and count in the numbering of the equations.
- **HTML and CSS inside Markdown,** as in a README on GitHub, in Fast Mode and in the PDF of every engine. Scripts never run, and files outside the project are refused.
- **Typst stays open between builds.** From saving to the PDF on the screen: 750 ms before, about 130 ms now.
- **Grammar check,** offline, in Portuguese, English and Spanish.
- **Offline mode.** One switch refuses every request that would leave the computer. Settings list what uses the network, when and for what.
- **Zotero library** mirrored in `zotero.bib`, asked again only when it changes.
- **Color emoji** in every text, with the emoji font of the system.
- **Interface sounds,** synthesized; off by default.
- **Installers** for Windows and Linux. They offer TeX Live, MiKTeX, Typst, Pandoc and dictionaries, each from its author, and say what they are about to run.
- A command line with `--help`, `--version` and `--install-dictionary`.
- `docs/`: tutorial, features, configuration, troubleshooting, architecture, measurements, privacy and threat model, in Portuguese.

### Changed

- **One design for every surface.** Windows, panels, menus, the start page and the PDF header share one grid, one set of icons and one type scale. The texts of the interface are formal.
- **Shortcuts come from one table,** which also makes the menus, the palette and the cheatsheet. `Ctrl+Shift+P` runs any command; Fast Mode moved to `Ctrl+Shift+V`. The theme selector moved to `Alt+Shift+T`, and light and dark to `Alt+Shift+L`, because `Ctrl+Alt` types characters on some keyboards.
- **Snippets of every format live in one `snippets.toml`,** with a table for each. Your own words live in one `dictionary.toml`, whatever the dictionaries installed.
- **Templates are files** in the `templates` folder. Change them, delete some or all: they do not come back.
- Settings files are written with their comments in the language of the interface.
- In a formula, brackets grow with what is typed inside them.
- Errors mark the command that TeX rejected, and are explained in the language of the interface.
- Collaboration sessions are kept in SQLite, one row for each file. Old sessions are converted when opened.
- The AI and Zotero keys, passwords, invites and network addresses are masked in every log.
- Files that say their format version: `config.toml`, `keybinds.toml`, `recipes.toml`, `snippets.toml`, `themes.toml` and `dictionary.toml`.
- `HANDOFF.md`, `NETWORK.md` and `docs/collab.md` were replaced by pages in `docs/`. Older notes are in `docs/archive`.

### Fixed

- On Linux, `Ctrl+Alt+V` pastes the copied picture and `Ctrl+Shift+C` colors the text. Any shortcut with `Ctrl` and `C`, `X` or `V` now works on every system.
- Words with ligatures (`fi`, `ffi`) are whole in PDFs with bitmap fonts: the jump marks all of the word, and the copied text is right.
- Accents written as commands (`Th\'eorie`) are printed in the references of Fast Mode.
- Undo no longer spends a key on a step that changes nothing.
- Settings files with errors, a full disk and broken PDFs show a message and leave the window open.

### Faster

Nothing is drawn while nothing happens. With a PDF open the window was redrawn every second to look at the file; now the system says when it changes. The cursor stops blinking ten seconds after the last key.

| What | Before | Now |
| --- | ---: | ---: |
| Typst, from saving to the PDF | 750 ms | 130 ms |
| Jump in a 129-page Typst document | 331 s | 55 ms |
| Jump in a 175-page LaTeX document | 558 ms | 74 ms |
| A letter in Fast Mode, 20,401 lines | 7.6 ms | 5.0 ms |
| A letter in the editor, 681 lines | 1.07 ms | 0.45 ms |
| Structure check of 1 MB | 28.7 ms | 3.8 ms |
| Saving a session revision, 40 files | 27 ms | 3 ms |

How each one was measured: [Performance](docs/en/performance.md).

## 0.5.0-alpha.1

### Added

- **LaTeX, Typst and Markdown as equals.** Menus, shortcuts, snippets, colors, lists, folding, outline, insert windows, settings, log and spell check follow the open file, and what a format does not have is dimmed. The LaTeX menu is now Compiler. Typst and Markdown are modules with a switch each, and have a tab in Settings.
- **Markdown in Fast Mode:** headings, lists, tasks, quotes, tables, code, formulas, notes, citations and pictures. Markdown can be used for the PDF, for Fast Mode or for both.
- **Styles for Markdown PDFs:** GitHub, academic, Pandoc's own or your file. Settings show the program that writes the PDF and which kind of file it reads.
- Options of Typst in Settings: `--font-path`, `--root`, `--pdf-standard` and `--features`.
- **A new graphical interface,** arranged like IntelliJ: rounded panes over a frame of another shade, a main toolbar (menu, project, branch, recipe, run), bars of tool window buttons with an alert when there are problems, a trail to the open file in the status bar, and new icons. New installations start with it; the TUI style is unchanged and one click away.
- **Zed color themes.** One, Ayu and Gruvbox from Zed are included, and any Zed theme `.json` works in the `themes` folder. `Ctrl+Alt+T` opens a selector that shows each theme on the whole window while you move; Settings has a gallery. A light and a dark theme can follow the system, and `Ctrl+Alt+L` switches between them.
- Inter and JetBrains Mono come with the program, so the graphical style looks the same on every system.
- **A new SyncTeX engine.** Every printed word is paired with its source by reading the page as a whole, so repeated words, hyphens, footnotes, floats, formulas and the table of contents land on the exact word. On documents it was not tuned for (16,230 words), the exact word was found in 99.5 % of the jumps from the PDF and 99.6 % of those from the source; the previous engine reached 73 % and 88 %. Typst and Markdown have no such map: there it pairs only the words of the PDF with those of the source, as a best effort. In 36 documents, most of them converted from LaTeX, about 96 % of 23,354 words led to the exact place.
- **Insert menu:** symbols by name or meaning (`Alt+S`), equation builder with preview (`Alt+E`), tables with merged cells (`Alt+T`), references from the project, Crossref, arXiv and Zotero (`Alt+R`). Needed packages are added to the preamble.
- **Autocomplete** draws symbols and offers citations, labels, files, commands and environments of the project.
- **Spell check** offline in several languages at once, with corrections in the right-click menu. Dictionaries are downloaded in Settings > Editor.
- **Portuguese interface,** complete, and a language chooser in Settings > General. A `.toml` file in `locales` adds a language.
- **Templates** (File > New from template), and your own in the `templates` folder.
- Files dropped on the editor become figures and `\input`s.
- PDF links work. `Alt+Left` returns.
- The PDF can live in its own window (View menu), without borders and with the buttons, `Alt` gestures and transparency of the main one. Each window draws by itself: scrolling the PDF no longer redraws the editor, nor the other way.
- Session chat with `@mentions`; new comments and replies are announced.
- Markdown (Pandoc) and Typst files compile to PDF.
- `texterm thesis.tex` opens a file or folder.
- Up, Down, Home and End walk wrapped lines row by row. Typing a bracket or `$` over a selection wraps it; `)`, `]` and `}` use `\left` and `\right` in math.
- **Go to anything (`Ctrl+P`).** One search for files, commands, sections and labels of the whole project, with or without accents. `>` keeps commands, `#` sections, `@` labels.
- Vim: `x X s S A I D C r J ~ n N ^ % { } .` and counts before `G`.
- The PDF viewer reloads a PDF rebuilt by another program.
- **Automatic recipe,** the default for new installations: texterm reads the document and chooses pdfLaTeX, XeLaTeX or LuaLaTeX, and Biber, BibTeX and MakeIndex when they are needed. It needs neither Perl nor `latexmk`. Any recipe skips, or swaps, a bibliography program that the document does not use.
- **When another program changes an open file,** a window explains the choices: compare the two texts, keep yours or use the file on the disk.
- **Table window like a spreadsheet:** type over cells, arrows, Tab and Enter, headers that select rows and columns, copy and paste with Excel, undo, bold and italic, a right-click menu that also duplicates, moves, sorts and transposes, a size picker, tooltips and the code. It reads and writes LaTeX, Typst and Markdown tables, and imports CSV. A tab builds matrices with a live preview.
- **Template gallery** in three columns, with covers, a filter by format, 11 templates of LaTeX, 4 of Typst and 3 of Markdown, and a button that opens the folder of your own.
- **Fast Mode** draws several pictures in one figure (`\subfloat`, `\subcaptionbox` too), all citation commands with their pages, theorems by the name the document gives them, repeated and merged table columns, more text commands, `verbatim`, `minted`, Beamer blocks and ABNT environments. The table of contents is numbered and follows `\input`, `\include`, `\subfile` and `\import`. Commands that are not drawn keep their syntax colors, and spacing commands look like comments.
- **AI suggestions** of several lines, which continue the text instead of answering it, wrap as it does and push down what comes after. Models made to fill gaps get the text before and after the cursor. Tab takes them, `Ctrl+Right` takes a word, typing the same letters goes on with them and Esc closes them. When none comes, the status bar says why.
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

- **Adding a column or a row in the table window** no longer closes the program.
- The letter of a shortcut with `Alt` no longer goes into the window that it opens: `Alt+T` on a table replaced its first cell with "t".
- `a_ij` and zeros fill the matrix, and formulas are drawn larger in the windows of tables, equations and symbols.
- Pandoc is reported as missing only when it is. Other failures show their own message, and Pandoc is also found where its Windows installer puts it. The log of Typst and Markdown no longer names a LaTeX recipe.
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
