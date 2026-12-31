# How each feature works

Each feature in three lines: how to **use** it, its **options**, and what is **behind** it. The limits are in
[Features](features.md), and every command, with whether it goes online, in [Every feature](commands.md).

Options are named as in [`config.toml`](configuration.md). What is in parentheses is the factory value or, in a
list, the first one is. Most of them are also in **Settings** (`Ctrl+,`), where the search finds them. Keys are the
factory ones, and [change in `keybinds.toml`](configuration.md#shortcuts).

## Writing

### Editor
- **Use:** type. `Alt+click` or `Ctrl+Alt+Up/Down` adds a cursor, except in Vim mode; `Alt+Up/Down` moves the line.
- **Options:** `indent_width` (4), `word_wrap`, `line_numbers`, `relative_line_numbers`, `show_column_guide`,
  `editor_font_family`, `editor_font_size`, `undo_grouping` (`smart`, `character`).
- **Behind:** the text is a rope, cheap to copy, so undo keeps whole copies instead of a list of changes. Every
  edit goes through one function. Only the lines in sight are measured and drawn.

### Vim mode
- **Use:** **Edit > Vim mode**, or a click on the name of the mode in the bar below.
- **Options:** `editor_mode` (`standard`, `vim`). The keys are in [Vim](commands.md#vim).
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

## Seeing the document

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

## Building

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

## Project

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

## With others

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

## The program

### Styles
- **Use:** **Settings > Appearance**. Code and TUI come with the program; the others are ZIPs of
  [`styles/`](https://github.com/masthierryi/texterm/tree/main/styles), brought by **Import Style…**.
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
- **Options:** `serve`, `--reset-style`, `--install-dictionary`, `--bench`, `--check-fast-mode`, `--version`, `--help`.
- **Behind:** a table in `cli.rs`, and `--help` prints it.
