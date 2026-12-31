# Features

Features, their limits, options and commands. See [Scope](scope.md) for exclusions.

## Contents

- Overview
  - [Three formats, one way of working](#overview-0)
  - [📝 Writing](#overview-1)
  - [⚡ Fast Mode](#overview-2)
  - [🔧 Building](#overview-3)
  - [📄 PDF](#overview-4)
  - [📁 Project](#overview-5)
  - [👥 Online collab](#overview-6)
  - [🤖 AI, only if you want it](#overview-7)
  - [🎨 Looks](#overview-8)
- How it works
  - [Writing](#guide-0)
  - [Seeing the document](#guide-1)
  - [Building](#guide-2)
  - [Project](#guide-3)
  - [With others](#guide-4)
  - [The program](#guide-5)
- Commands
  - [Files and projects](#command-0)
  - [Writing](#command-1)
  - [Inserting](#command-2)
  - [Building and the PDF](#command-3)
  - [Fast Mode](#command-4)
  - [Working with others](#command-5)
  - [AI](#command-6)
  - [The window](#command-7)
  - [Help](#command-8)

<a id="overview-0"></a>

## Three formats, one way of working

Menus, shortcuts, snippets, colors, insert windows and the build follow the open file. What a format
does not have is dimmed.

| | LaTeX | Typst | Markdown |
| --- | --- | --- | --- |
| PDF | Automatic, or by a recipe | `typst` | Pandoc, with LaTeX, Typst, WeasyPrint or wkhtmltopdf |
| Compile on save | ✅ | ✅ | ✅ |
| Fast Mode | ✅ | Its PDF is the preview | ✅ |
| Draft, saved preamble, TikZ cache | ✅ | — | — |
| Jumps between text and PDF | Word by word, with SyncTeX | Best effort | Best effort |

<a id="overview-1"></a>

## 📝 Writing

- Standard editing or **Vim** (Normal, Insert, Visual and commands).
- **Snippets** by format, with chained fields and context: one may count only in a formula, only in
  an environment, or only at the start of a line.
- **Completion** of commands, environments, drawn symbols, citations, labels, files and the commands
  of the project itself; in a `.bib`, of the types and fields of each entry.
- **Brackets that grow**: closing a parenthesis with a fraction inside turns both into `\left( …
  \right)`. Typing `(`, `[` or `$` over a selection wraps it.
- **Insert windows**: symbols (`Alt+S`), equations with a preview (`Alt+E`), tables and matrices as
  in a spreadsheet (`Alt+T`), references (`Alt+R`), pasted pictures (`Ctrl+Alt+V`) or dropped ones.
- **Writing helper** (`Alt+H`): say what you want, such as *one equation on top of another*, and it shows
  the code for the open document, ready to insert, beside the same in LaTeX or Typst.
- **A drawing in its own program.** *Insert > Edit drawing in another program* opens the TikZ or
  CeTZ drawing at the cursor in TikZiT, KTikZ or another, which
  [you install apart](configuration.md#drawings); each save there comes back as an edit here.
- **Outline** of the whole document, **folds**, and a selection that becomes a file of its own
  (right button, or `Ctrl+Shift+X`).
- **Spelling** in several languages at once, and **grammar** from a table of common mistakes in
  Portuguese, English and Spanish. Both offline.
- **Checks while you type**: environments and braces that do not close, missing files, repeated
  labels, references and citations that nothing defines, and commands whose package is missing,
  added with one click.

*Limit:* the checks stay silent when they cannot be sure, such as with a class they do not know.

<a id="overview-2"></a>

## ⚡ Fast Mode

![Fast Mode](../../assets/screenshots/fast.png)

The document drawn in the text itself, without compiling: sections, formulas, tables, figures,
theorems, lists, bibliography, contents and, in Markdown, what GitHub shows. The cursor enters a
block and its code comes back.

**Page view**: a sheet in place of the code, to write on it, or beside it, to read.

![A page beside the code](../../assets/screenshots/page-beside.png)

*Limit:* it is not TeX. The breaks are the ones written in the text, not the ones TeX would compute,
and what it does not know appears as code.

<a id="overview-3"></a>

## 🔧 Building

- **Automatic**: engine, bibliography and index are chosen by reading the document, without Perl nor
  `latexmk`. Your own recipes are in [recipes.toml](configuration.md#recipes).
- Auxiliary files stay out of the project: only the PDF comes back.
- As many passes as TeX asks for; the bibliography only when it changed.
- **Draft** (`F6`): one pass, without the figures, TikZ and listings you choose to skip.
- Problems with file and line, walked with `Alt+F8`, explained in the language of the interface; the
  whole log beside.
- Typst keeps its program open, and the wait before each build follows what the document costs.

<a id="overview-4"></a>

## 📄 PDF

One page or all in a column, selection, links, colors of the theme or inverted, an aged paper
for long readings, and a window of its own for a second monitor. Compiling again changes neither the page nor the scrolling.

**A double click on a word leads to the same word on the other side.** Measured with real TeX in
documents that were not used to adjust it: 99.80 % exact from the PDF to the text, 99.88 % the other
way. In Typst and Markdown, about 96 % in 36 documents.

<a id="overview-5"></a>

## 📁 Project

- **Local versions**, named (`Ctrl+Alt+S`) and automatic, compared and restored file by file,
  without Git.
- **Git** (`F10`): changes, commits, branches, history, conflicts and synchronization; and who has
  access to the repository on GitHub, GitLab, Gitea and Forgejo.
- **References** from the project, Crossref, arXiv, DOI, Zotero and Mendeley.
- **Templates**: eighteen with the program, a gallery of more, and yours.
- **Other programs**: import from Word, LibreOffice, HTML, EPUB and others and export to them, with Pandoc. What
  did not cross is listed.
- Recovery of unsaved text after a crash, and a side-by-side comparison when another program changes
  an open file.

*Limit:* Mendeley, the people of GitHub, GitLab and Gitea, and the gallery were tested against
imitations of those services, not against real accounts.

<a id="overview-6"></a>

## 👥 Online collab

The same text at the same time, with cursors, margin comments, suggestions, chat and, if the host
allows it, builds for who has no TeX. No account, and no server of ours. See [Online collab](collaboration.md).

<a id="overview-7"></a>

## 🤖 AI, only if you want it

Off from the start. A chat (`F9`), suggestions while typing, and **Explain with AI** on a problem,
with a local model ([Ollama](https://ollama.com)) or a service that speaks the API of OpenAI.

**It never writes in the document by itself.** Every suggested code opens as a comparison, and only
**Accept** changes the text, as one edit you can undo.

![A correction as a comparison](../../assets/screenshots/proposal.png)

*Limit:* tested against an imitation server, not with real models.

<a id="overview-8"></a>

## 🎨 Looks

Seven styles of interface, each with a dark and a light theme of its own; more than thirty color
themes, and the ones of [Zed](https://zed.dev); panels on any side; color emoji; English and
Portuguese; Mica and Acrylic on Windows. Optional sounds.

![The terminal style](../../assets/screenshots/tui.png)

## How it works

<a id="guide-0"></a>
<details>
<summary>Writing</summary>

### Editor
- **Use:** type. `Alt+click` or `Ctrl+Alt+Up/Down` adds a cursor, except in Vim mode; `Alt+Up/Down` moves the line.
- **Options:** `indent_width` (4), `word_wrap`, `line_numbers`, `relative_line_numbers`, `show_column_guide`,
  `editor_font_family`, `editor_font_size`, `undo_grouping` (`smart`, `character`).
- **Behind:** the text is a rope, cheap to copy, so undo keeps whole copies instead of a list of changes. Every
  edit goes through one function. Only the lines in sight are measured and drawn.

### Vim mode
- **Use:** **Edit > Vim mode**, or a click on the name of the mode in the bar below.
- **Options:** `editor_mode` (`standard`, `vim`). The keys are in [Vim](#command-vim).
- **Behind:** keys gather until they make a sentence, verb, count and target, so each new motion serves every verb.
  Patterns of Vim are translated to the `regex` library.

### Snippets
- **Use:** type the short word and `Tab`; `Tab` again walks through the fields. `F11` lists them.
- **Options:** [`snippets.toml`](configuration.md#snippets): your own, by format, with a context such as `math()`.
- **Behind:** a reader goes from the start of the document to the cursor and knows whether it is in a formula, an
  environment or a comment. Fields with the same number are mirrors. No code of a snippet is executed.

### Completion
- **Use:** it opens while typing; `Ctrl+Space` asks for it.
- **Options:** the module `autocomplete`.
- **Behind:** what comes before the cursor says what is wanted: inside `\cite{`, only citations. The names of the
  project are gathered in the background, with what was not saved yet.

### Brackets that grow
- **Use:** close a parenthesis with a fraction inside, or type `(` over a selection.
- **Options:** `math_delimiters` (`smart`, `always`, `plain`).
- **Behind:** on closing, the content is examined, and only something tall turns the pair into `\left( … \right)`.

### Writing helper
- **Use:** `Alt+H`, say what you want, **Insert**.
- **Options:** none.
- **Behind:** a table of intentions in both languages, `writing.txt`, with the code in LaTeX and Typst and the
  packages it needs. No AI and no network.

### Symbols, equations, tables
- **Use:** `Alt+S`, `Alt+E`, `Alt+T`. With the cursor on an equation or a table, its window opens it.
- **Options:** the modules `symbols`, `equations` and `tables`.
- **Behind:** the windows work on a formula or a grid, and write it in the format of the document. What a window
  cannot read whole it does not open, so nothing is lost on writing back.

### Pictures
- **Use:** `Ctrl+Alt+V` pastes one; or drop a file on the text.
- **Options:** `image_default_dir` (`images`), `image_default_width` (`0.5`), `image_placement` (`htbp`),
  `image_drop_figure`, `image_include_caption`, `image_include_label`.
- **Behind:** the picture is saved inside the project and its figure is written. A name already taken asks, showing
  both pictures.

### Drawings
- **Use:** cursor in a TikZ or CeTZ drawing, **Insert > Edit drawing in another program**.
- **Options:** `drawing_program` (empty: found by itself). The program is [installed apart](configuration.md#drawings).
- **Behind:** the drawing goes to a file apart; each save there replaces it here, as an edit you can undo. If it also
  changed here, the text stays and a notice says so.

### Outline and folds
- **Use:** `Ctrl+Shift+O` shows the titles; `Ctrl+Shift+[` folds; `Ctrl+Shift+X` moves the selection to a file.
- **Options:** `show_outline`; `fold_section`, `fold_tikz`, `fold_math` and the others `fold_…` say what can fold.
- **Behind:** one walk from the main file, following `\input` and `#include`, gives the titles of all files. A fold
  is a gap in what is shown: the text does not change.

### Find and go to
- **Use:** `Ctrl+F`, `Ctrl+H`; `Ctrl+P` finds files, titles, labels and text; `Ctrl+Shift+P` runs commands.
- **Options:** `search_match_case`, `search_match_accents`. In `Ctrl+P`, a first sign filters: `>` commands,
  `#` sections, `@` labels, `%` text, `:` a line.
- **Behind:** one list for everything, ordered again on each key. The text of the files is read by another thread.

### Spelling
- **Use:** it underlines; the right button proposes, and teaches a word.
- **Options:** `spell_check`, `spell_languages` (`pt`, `en`), [`dictionary.toml`](configuration.md#dictionary).
- **Behind:** Hunspell dictionaries, downloaded on a click and read here. A word is right if one of the languages
  accepts it. Commands, formulas and code are skipped.

### Grammar
- **Use:** it underlines common mistakes, such as *could of*, with the reason.
- **Options:** `grammar_check`.
- **Behind:** a table of short sequences of words, for Portuguese, English and Spanish. No model and no network.

### Checks while typing
- **Use:** problems appear in the text and in `F7`; a missing package has a button that adds it.
- **Options:** the module `linter`.
- **Behind:** few and certain errors, looked for in the background. References, citations and commands are compared
  with what the whole project defines.

</details>

<a id="guide-1"></a>
<details>
<summary>Seeing the document</summary>

### Fast Mode
- **Use:** `Ctrl+Shift+V`. The cursor enters a block and its code comes back; `F5` shows all the code.
- **Options:** `equation_alignment`, `title_alignment`, `caption_alignment`, `fast_blocks_opacity`,
  `fast_comment_opacity`. LaTeX and Markdown only.
- **Behind:** a reader of our own cuts the text into blocks and draws each in the place of its lines. It is not TeX:
  what it does not know stays as code. A block that did not change is not read again.

### Page view
- **Use:** **Compilation > Page view**, to write on a sheet, or **Page beside the code**, to read.
- **Options:** `page_view` (`off`, `single`, `beside`), `page_columns` (84), `page_share` (0.5).
- **Behind:** the drawing of Fast Mode over a sheet. Only the breaks written in the text appear.

### Live preview strip
- **Use:** **View > Live preview strip**: the formula or table under the cursor, below the text.
- **Options:** `live_preview_strip`.
- **Behind:** Fast Mode, for a single block, on each letter.

### PDF viewer
- **Use:** `F8`. With the focus on it: `F` fits the width, `H` the page, `M` one page or all, `I` inverts.
- **Options:** `pdf_view_mode` (`single`), `pdf_window`, `pdf_bar` (`bottom`, `top`), `pdf_invert_colors`,
  `pdf_recolor_enabled`, `pdf_aged_paper`, `pdf_scrollbar`.
- **Behind:** PDFium, in a thread of its own. The page in sight goes first and its neighbors are prepared. Colors and
  aged paper are only on the screen: the file does not change.

### Jumps between text and PDF
- **Use:** double click on a word of the PDF; `Ctrl+Alt+J` goes the other way.
- **Options:** `synctex_focus_editor`, `synctex_focus_pdf`, `synctex_color`.
- **Behind:** SyncTeX only knows the line. The words of the page are paired with the ones of the source, so the tenth
  copy of a word leads to the tenth. Later edits are followed. Typst and Markdown have no map, and only the words count.

</details>

<a id="guide-2"></a>
<details>
<summary>Building</summary>

### Compile
- **Use:** `Ctrl+Enter`.
- **Options:** `active_recipe` (`auto`, the name of [yours](configuration.md#recipes), `last_used`),
  `auto_compile_on_save`, `tex_distribution` (`Auto`, `MiKTeX`, `TeX Live`, `Custom`).
- **Behind:** `auto` reads the preamble to choose the engine and the bibliography program, without `latexmk`. It builds
  in a folder outside the project, runs again while TeX asks, and copies back only the PDF.

### Draft
- **Use:** `F6`.
- **Options:** `draft_show_images`, `draft_show_tikz`, `draft_show_tables`, `draft_show_listings`,
  `draft_resolve_references`.
- **Behind:** one pass of TeX, without the parts that are off. LaTeX only.

### Faster builds
- **Use:** turn the options on; then compile as always.
- **Options:** `precompile_preamble`, `tikz_externalize` (both off), `auto_prune_build_cache` (on).
- **Behind:** TeX writes its state after the preamble in a `.fmt`, and the next builds start there. TikZ pictures are
  kept compiled. The cache is cleaned after 50 days or 600 MB.

### Typst
- **Use:** open a `.typ` and compile. It needs the `typst` program.
- **Options:** `typst_program`, `typst_root`, `typst_font_path`, `typst_pdf_standard` (such as `a-2b`), `typst_features`.
- **Behind:** `typst watch` stays open between builds and typesets only what changed.

### Markdown to PDF
- **Use:** open a `.md` and compile. It needs Pandoc and one engine.
- **Options:** `markdown_engine` (`auto`, `lualatex`, `xelatex`, `pdflatex`, `typst`, `weasyprint`, `wkhtmltopdf`),
  `markdown_style` (`github`, `academic`, `plain`), `markdown_style_file`.
- **Behind:** Pandoc, with a filter of ours that draws the HTML of a README and refuses files outside the project.

### Problems
- **Use:** `F7` lists; `Alt+F8` goes to the next.
- **Options:** `show_problems_panel`, `hide_user`.
- **Behind:** the log is read once, following which file is open, and each known message becomes a clear text at the
  refused command. Your folder and keys are hidden in the log you copy.

</details>

<a id="guide-3"></a>
<details>
<summary>Project</summary>

### Files and saving
- **Use:** `Ctrl+Alt+O` opens a folder; `Ctrl+S` saves. **File > Create temp file** is for a quick text.
- **Options:** `auto_save` (off), with `auto_save_on_pause`, `auto_save_delay_ms` (800), `auto_save_on_switch`,
  `auto_save_on_focus_lost`; `open_last_project`, `hide_build_files`.
- **Behind:** a save writes a file beside and then takes the name, so a power cut leaves the old or the new, whole.
  Unsaved text goes to a recovery file at most every 15 seconds. Temporary files expire after three days.

### Local versions
- **Use:** `Ctrl+Alt+S` names one; **File > Version History** compares and restores.
- **Options:** `history_interval_mins` (20), `history_max_unpinned` (200).
- **Behind:** each content is kept once, named by its SHA-256, so a version costs only what changed. Restoring saves
  the current state first.

### Git
- **Use:** `F10`. **People with access**, inside it, invites and removes.
- **Options:** `git_mode` (`advanced`, `simple`), `git_sync_on_session_end`.
- **Behind:** the `git` you have installed. What may lose something keeps a version of the project first. The people
  come from the API of GitHub, GitLab, Gitea or Forgejo, with your token.

### References
- **Use:** `Alt+R`, search, cite. A pasted DOI or arXiv number is found directly.
- **Options:** `zotero_user`, `mendeley_app` ([how to connect](configuration.md#zotero-and-mendeley)).
- **Behind:** each library is read into the same kind of BibTeX entry and written in the `.bib` of the project. Zotero
  open on this computer answers without the internet.

### Templates
- **Use:** **File > New project**.
- **Options:** the folder [`templates/`](configuration.md#templates); `template_index`, the address of the gallery.
- **Behind:** ordinary files, written once and yours from then on. One from the gallery only enters if its SHA-256
  matches.

### Import and export
- **Use:** **File > Import** and **Export**: Word, LibreOffice, HTML, EPUB and others.
- **Options:** `pandoc_program` (empty: found by itself).
- **Behind:** Pandoc, inside its sandbox. Files outside the project are refused, and what did not cross is listed.

</details>

<a id="guide-4"></a>
<details>
<summary>With others</summary>

### Online collab
- **Use:** wake the module, then **Tools > Host / Collaboration Settings** or **Join Hosted Project**.
  [Step by step](collaboration.md).
- **Options:** `collab_bind_mode` (`Localhost`, `Tailscale`, `Direct`), `collab_port` (8420), `collab_logins`,
  `collab_relay` (`public`, `none`, an address), `collab_host_compile`, `collab_isolated_copy`, `display_name`.
- **Behind:** another process, `texterm serve`, on the computer of the host. The text is a CRDT (`yrs`), so
  simultaneous edits join without a conflict. **Direct** is an encrypted tunnel of [iroh](https://iroh.computer).

### Suggested changes
- **Use:** select and **Edit > Suggest a change**; others review in **Edit > Suggestions**.
- **Options:** `display_name`, the name they see.
- **Behind:** a file for each person, `suggestions/<name>.toml`, that travels by Git; in a session, a comment in the
  margin. It carries the words it replaces, to find them again. Only **Accept** changes the text.

### AI
- **Use:** wake the module. `F9` talks, and a problem has **Explain with AI**. With **Tools > AI completion** on, a
  suggestion comes when typing pauses or on `Alt+\`, and `Tab` takes it.
- **Options:** `ai_base_url` (Ollama, on this computer), `ai_model`, `ghost_text_enabled` (off),
  `ai_include_active_context`.
- **Behind:** any service that speaks the API of OpenAI. It receives your message, what you attach and, if allowed, the
  text around the cursor; for the suggestion while typing, also the titles, the first paragraph and the names that
  repeat. What it writes opens as a comparison, and only **Accept** changes the document.

</details>

<a id="guide-5"></a>
<details>
<summary>The program</summary>

### Styles
- **Use:** **Settings > Appearance**. Code and TUI come with the program; optional packages are ZIPs from
  [`styles/`](https://github.com/masthierryi/texterm/tree/main/styles), brought by **Import Style…**.
  To install and activate a local package without a window, run
  `texterm --import-style styles/orchard` from the repository root. The `.zip` suffix is optional.
  The package is installed in the Texterm configuration folder; the source ZIP is left unchanged.
- **Options:** `ui_style`, and the ones of each style, such as `corner_radius` and `border_width`.
- **Behind:** a package is only text files and pictures, read by the same code that draws Code. It has no code and no
  address, and is checked before anything is written. [Make one](https://github.com/masthierryi/texterm/blob/main/RICING.md).
  `texterm --reset-style` goes back to Code.

### Color themes
- **Use:** `Alt+Shift+T` chooses, with a preview; `Alt+Shift+L` changes between light and dark.
- **Options:** `theme`, `theme_mode` (`single`, `system`), `theme_light`, `theme_dark`,
  [`themes.toml`](configuration.md#colors).
- **Behind:** a theme says a few colors and the others are derived. Themes of Zed are read as they are.

### Panels
- **Use:** `F1` to `F4` hide the left, the bottom, the top and the right. **Settings > Layout** moves panels.
- **Options:** [`panels`](configuration.md#panels), `hide_keys`, `menu_bar_mode` (`hidden`, `hover`, `always`),
  `show_status_bar`.
- **Behind:** one list, from the edge to the middle; each panel takes its part and the editor gets the rest. Sizes are
  kept for each project.

### Modules
- **Use:** **Settings > Modules**.
- **Options:** the table [`[modules]`](configuration.md#modules). AI, collaboration and sounds come asleep.
- **Behind:** one bit for each. Asleep, a module opens no thread, loads nothing and leaves the menus.

### Settings files
- **Use:** `Ctrl+,`, or edit the [files](configuration.md): they count when saved.
- **Options:** `language` (`auto`), `advanced_tabs`.
- **Behind:** plain TOML. The program keeps your comments, and a file with a mistake is never replaced.

### Network and keys
- **Use:** **Settings > General > Network** has the offline mode and the list of who goes online.
- **Options:** `offline` (off), `offline_blocks_session` (on).
- **Behind:** every request passes one door, `network.rs`, and a test fails if one does not. Keys stay in the credential
  store of the system, never in a file. [Privacy](privacy.md).

### Command line
- **Use:** `texterm FILE` or `texterm FOLDER`.
- **Options:** `serve`, `--import-style ZIP_OR_NAME`, `--reset-style`, `--install-dictionary`, `--bench`, `--check-fast-mode`, `--version`, `--help`.
- **Behind:** a table in `cli.rs`, and `--help` prints it.

</details>

## Commands

<a id="command-0"></a>
<details>
<summary>Files and projects</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **New document** | **File**, `Ctrl+N` | An empty file, in the format you choose on saving. | No |
| **Create temp file** | **File** | A file to try something, outside the project. | No |
| **New project...** | **File** | A project from a template: the ones of the program, yours, or the gallery. | Only **More templates** and **Import**: the gallery address in the settings |
| **Open File...** | **File**, `Ctrl+O` | Opens a `.tex`, `.typ`, `.md`, `.bib` or other text file. | No |
| **Open Folder (Project)** | **File**, `Ctrl+Alt+O` | Opens a folder, with its tree and main document. | No |
| **Go to Anything** | `Ctrl+P` | Finds files, titles, labels and commands by typing. | No |
| **Command palette** | `Ctrl+Shift+P` | Runs any command of this page by its name. | No |
| **Reopen the closed tab** | `Ctrl+Shift+T`, or the command palette | Brings back the last tab that was closed. | No |
| **Save** | **File**, `Ctrl+S` | Writes the file. A comparison opens if another program changed it. | No |
| **Save As...** | **File**, `Ctrl+Shift+S` | Writes it with another name. | No |
| **Auto-Save** | **File** | Saves by itself when the typing pauses. | No |
| **Save Version...** | **File**, `Ctrl+Alt+S` | A named copy of the project in the local history. | No |
| **Version History...** | **File** | Compares the versions and restores file by file. | No |
| **Import (Word, LibreOffice, HTML, EPUB and others)...** | **File** | Turns the document of another program into LaTeX, Typst or Markdown, with Pandoc, and lists what did not cross. | No |
| **Export (Word, LibreOffice, HTML, EPUB and others)...** | **File** | The other way, with Pandoc. | Only if the document names an image of another address, which Pandoc fetches |
| **Project Tree** | **View**, `Ctrl+Shift+E` | The files: creating, renaming, moving, filtering and showing in the folder of the system. | No |
| **Quit** | **File**, `Ctrl+Q` | Closes the program, and asks about what was not saved. | No |

</details>

<a id="command-1"></a>
<details>
<summary>Writing</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Undo** | **Edit**, `Ctrl+Z` | Takes the last edit back. | No |
| **Redo** | **Edit**, `Ctrl+Y` | Does it again. | No |
| **Find** | `Ctrl+F` | Searches in the document. | No |
| **Replace...** | `Ctrl+H` | Changes what was found, one by one or all. | No |
| **Find next** | `Ctrl+F3` | The next match, without opening the search. | No |
| **Find previous** | `Ctrl+Shift+F3` | The match before. | No |
| **Go to line...** | `Ctrl+G` | Goes to a line by its number. | No |
| **Select the line** | `Ctrl+L` | Again, it takes the next line too. | No |
| **Duplicate line** | `Shift+Alt+Down` | Copies the line below. | No |
| **Delete line** | `Ctrl+Shift+K` | Takes the line out. | No |
| **Indent the lines** | `Ctrl+]` | One step to the right. | No |
| **Unindent the lines** | `Ctrl+[` | One step to the left. | No |
| **Line Comment** | `Ctrl+/` | Comments the lines, or brings them back. | No |
| **Bold** | **Edit**, `Ctrl+B` | With the marks of the format. | No |
| **Italic** | **Edit**, `Ctrl+I` | With the marks of the format. | No |
| **Text Color** | **Edit**, `Ctrl+Shift+C` | Colors the selection, in LaTeX and Typst. | No |
| **Smart Indent** | **Edit**, `Ctrl+Shift+I` | Indents what is inside each environment, in LaTeX. | No |
| **Show suggestions** | `Ctrl+Space` | Completes commands, citations, labels and files. | No |
| **Move selection to a new file...** | Right button on the text, `Ctrl+Shift+X` | The selection becomes a file, included in its place. | No |
| **Outline** | **View**, `Ctrl+Shift+O` | The titles of the whole document; a click goes to one. | No |
| **Fold** | `Ctrl+Shift+[`, or the arrow beside the line | Hides or shows a section or an environment. | No |
| **Fold All** | `Ctrl+Alt+[` | All of them. | No |
| **Unfold All** | `Ctrl+Alt+]` | Shows all again. | No |
| **Vim mode** | **Edit**, or the name of the mode in the bar below | Normal, Insert, Visual and commands. | No |
| **Spell check** | **Edit** | Underlines unknown words, in several languages at once. | Only **Download** of a dictionary: `raw.githubusercontent.com` |
| **Grammar check** | **Edit** | Underlines common mistakes, from a table in the program. | No |
| **Edit dictionary** | **File** | The words that you accept. | No |
| **Edit Snippets** | **File** | The short words that become longer text. | No |

<a id="command-vim"></a>

### Vim

Beside the motions, the operators `d c y > <`, the text objects, `.` and the registers:

| Keys | What they do |
| --- | --- |
| `:w` `:q` `:q!` | Save; close the tab; quit without saving. |
| `:wq` `:x` | Save and close the tab. |
| `:42` `:$` | Go to a line, or to the last one. |
| `/` `?` `n` `N` | Search down or up, and again in the same way or the other. |
| `*` `#` | The next or the previous place of the word under the cursor. |
| `:s/a/b/` `:%s/a/b/g` | Replace in the line, in the selected lines, or in the whole document. `:2,5s` and `:.,$s` name the lines; the flags are `g`, `i` and `I`. |
| `f` `t` `F` `T` `;` `,` | Find a character in the line, and again in the same way or the other. |
| `dj` `dk` `dG` `d}` `d{` | Delete the lines down, up or to the end, or up to the end or the start of the paragraph. The same with `c` and `y`. |
| `>>` `<<` `>j` `<G` | Indent and unindent lines. |

A search is a regular expression, written as in Vim: `\(a\|b\)`, `x\+`, `\<word\>`, or `(a|b)` after `\v`. In
the replacement, `&` is what was found, `\1` its first group and `\r` a new line. What finds nothing as an
expression is looked for as it was typed, so `/\section` and `/\begin{` find the commands.

</details>

<a id="command-2"></a>
<details>
<summary>Inserting</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Symbols...** | **Insert**, `Alt+S` | Symbols by drawing or by name. | No |
| **Equation...** | **Insert**, `Alt+E` | An equation, with a preview while you write. | No |
| **Table...** | **Insert**, `Alt+T` | Tables and matrices as in a spreadsheet. It edits the one under the cursor. | No |
| **Reference...** | **Insert**, `Alt+R` | Cites from the project, Zotero and Mendeley, or finds an article and adds it. | Only a search outside the project: `api.crossref.org`, `export.arxiv.org`, `doi.org`, `api.zotero.org`, `api.mendeley.com` |
| **Writing helper...** | **Help**, beside the cheatsheets; `Alt+H` | Finds how to write something by what you want: *one equation on top of another*, *two pictures side by side*. Each way has its code for the open document, with **Insert**, and beside it the same in LaTeX or Typst. | No |
| **Paste Image from Clipboard** | **Insert**, `Ctrl+Alt+V` | Saves the picture and writes its figure. | No |
| **Edit drawing in another program** | **Insert** | The TikZ or CeTZ drawing at the cursor, in another program, such as TikZiT, which [you install apart](configuration.md#drawings). | No |

</details>

<a id="command-3"></a>
<details>
<summary>Building and the PDF</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Full Run** | **Compilation**, `Ctrl+Enter` | Builds the PDF, with as many passes as it needs. | Only what the document asks for: packages of Typst (`packages.typst.org`), images of other addresses in Markdown, and MiKTeX, if set to install packages |
| **Draft Run** | **Compilation**, `F6` | One quick pass, without pictures, in LaTeX. | As in **Full Run** |
| **Compile on save** | **Compilation** | Builds each time the file is saved. | As in **Full Run** |
| **Edit Recipes** | **File**. The arrow beside Run chooses one | Your own steps for a build. | No |
| **Clean aux rebuild** | **Compilation** | Builds without what the last builds left. | As in **Full Run** |
| **Clear current project cache** | **Compilation** | Deletes the build files of this project, which are outside of it. | No |
| **Set as main document** | **Compilation** | Always builds this file, whichever is open. | No |
| **Clear the chosen main document** | **Compilation** | The main one is found by reading the project again. | No |
| **Problems Panel** | **View**, `F7` | Errors and warnings with file and line, and the whole log. | No |
| **Next problem** | `Alt+F8` | Goes to the next one in the text. | No |
| **Previous problem** | `Shift+Alt+F8` | Goes to the one before. | No |
| **PDF Viewer** | **View**, `F8` | The PDF beside the text. Its keys are in **Help > Interface & PDF Cheatsheet**. | Only a click on a link, which opens the browser |
| **PDF in its own window** | **View** | For a second monitor. | No |
| **Show in the PDF** | `Ctrl+Alt+J`, or the right button on the text | Goes to the word under the cursor. A double click in the PDF comes back. | No |

</details>

<a id="command-4"></a>
<details>
<summary>Fast Mode</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Fast Mode** | **Compilation**, `Ctrl+Shift+V`, or **Source / Fast** in the bars | The document drawn in the text itself, without compiling. | No |
| **Render** | `F5`, in Fast Mode | Shows the code, and draws it again. | No |
| **Page view** | **Compilation** | Writing on a sheet of paper. | No |
| **Page beside the code** | **Compilation** | The sheet at the right of the code. | No |
| **Live preview strip** | **View** | The formula under the cursor, below the text. | No |

</details>

<a id="command-5"></a>
<details>
<summary>Working with others</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Suggest a change...** | **Edit** | A change to the selection, for someone to accept. The first time, it asks for the name that the others will see. | In a session, to its participants. Out of it, only when you send the project by Git or a cloud folder |
| **Suggestions...** | **Edit**, or **Review suggestions** in the notice | A notice says who suggested something. Opens the comparison, with **Accept**, **Reject**, **Skip** and the one before or after. **1 of 5** lists them all. | As above |
| **Host / Collaboration Settings** | **Tools** | Opens this project to others, who write at the same time. The module comes asleep. | Yes, to the participants: Tailscale, or a direct connection that may use a relay |
| **Join Hosted Project...** | **Tools** | Enters the session of someone else, with the invite. | Yes, to the host |
| **Session chat** | **Tools**, during a session | Messages between the participants. | Yes, to the participants |
| **Git Panel** | **Tools**, `F10` | Changes, commits, branches, history and conflicts. | Only fetch, pull and push, to the remote of the repository |
| **People with access** | In the Git panel | Who may read or write the repository, inviting and removing. | Yes, to the server of the repository |

</details>

<a id="command-6"></a>
<details>
<summary>AI</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **AI Assistant** | **Tools**, `F9` | A chat about the document. What it writes opens as a comparison. The module comes asleep. | Yes, to the address you set. With Ollama, it stays in this computer |
| **AI completion** | **Tools**; `Alt+\` asks for one now | Suggests how the sentence goes on. `Tab` accepts. | As above |
| **Explain with AI** | On a problem | Asks about an error of the build. | As above |

</details>

<a id="command-7"></a>
<details>
<summary>The window</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Settings** | **File**, `Ctrl+,` | Every option, with a search. | No |
| **Import Style…** | **Settings > Appearance** | Installs an interface style from a ZIP. | No |
| **Offline mode** | **Settings > General > Network** | Refuses every request that would leave the computer. | No |
| **Theme...** | `Alt+Shift+T` | Chooses the colors, with a preview. | No |
| **Switch between light and dark** | `Alt+Shift+L` | The other theme of the pair. | No |
| **Edit Themes** | **File** | The file with your colors. | No |
| **Edit Keybindings** | **File** | The file with the shortcuts. | No |
| **menu bar** | **View** | Always in sight, only with the pointer over it, or hidden. | No |
| **Status Bar** | **View** | The bar below. | No |
| **Toggle Tabs** | the command palette | The tabs of the open files. | No |
| **Line Numbers** | **View** | The numbers beside the text. | No |
| **Relative Line Numbers** | **View** | Counted from the cursor, for Vim. | No |
| **Word Wrap** | **View**, `Alt+Z` | Long lines continue below. | No |
| **Larger text** | `Ctrl+Plus` | The size of the text. | No |
| **Smaller text** | `Ctrl+Minus` | The size of the text. | No |
| **Default text size** | `Ctrl+0` | Back to the usual size. | No |
| **Toggle left side** | `F1` | Hides or shows the panels of that side. | No |
| **Toggle bottom side** | `F2` | The same, below. | No |
| **Toggle top side** | `F3` | The same, above. | No |
| **Toggle right side** | `F4` | The same, at the right. | No |
| **Always on Top** | **View** | Keeps the window over the others. | No |

</details>

<a id="command-8"></a>
<details>
<summary>Help</summary>

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Getting Started** | **Help** | The essential, in a few cards. | No |
| **Keybindings Cheatsheet** | **Help**, `F11` | Every shortcut, as it is now. | No |
| **Snippets Cheatsheet** | **Help**, `F11` | Every snippet, with what it writes. | No |
| **Interface & PDF Cheatsheet** | **Help** | The keys of the panels and of the PDF. | No |
| **Compilers and installation** | **Help** | Which programs each format needs. | No |
| **About texterm** | **Help** | The version, the licenses and the source code. | Only a click on a link, which opens the browser |

</details>
