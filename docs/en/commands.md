# Every feature

What each command does, how to open it and whether it uses the network. The key is the one of the
factory, and changes in [`keybinds.toml`](configuration.md#shortcuts). Every command also answers by its
name in the command palette (`Ctrl+Shift+P`). The explanations and the limits are in [Features](features.md), and
what is sent, and where to, in [Privacy and network](privacy.md).

A command whose module sleeps leaves the menus: see [Modules](configuration.md#modules).

## Files and projects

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

## Writing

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

## Inserting

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Symbols...** | **Insert**, `Alt+S` | Symbols by drawing or by name. | No |
| **Equation...** | **Insert**, `Alt+E` | An equation, with a preview while you write. | No |
| **Table...** | **Insert**, `Alt+T` | Tables and matrices as in a spreadsheet. It edits the one under the cursor. | No |
| **Reference...** | **Insert**, `Alt+R` | Cites from the project, Zotero and Mendeley, or finds an article and adds it. | Only a search outside the project: `api.crossref.org`, `export.arxiv.org`, `doi.org`, `api.zotero.org`, `api.mendeley.com` |
| **Writing helper...** | **Help**, beside the cheatsheets; `Alt+H` | Finds how to write something by what you want: *one equation on top of another*, *two pictures side by side*. Each way has its code for the open document, with **Insert**, and beside it the same in LaTeX or Typst. | No |
| **Paste Image from Clipboard** | **Insert**, `Ctrl+Alt+V` | Saves the picture and writes its figure. | No |
| **Edit drawing in another program** | **Insert** | The TikZ or CeTZ drawing at the cursor, in another program, such as TikZiT, which [you install apart](configuration.md#drawings). | No |

## Building and the PDF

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

## Fast Mode

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Fast Mode** | **Compilation**, `Ctrl+Shift+V`, or **Source / Fast** in the bars | The document drawn in the text itself, without compiling. | No |
| **Render** | `F5`, in Fast Mode | Shows the code, and draws it again. | No |
| **Page view** | **Compilation** | Writing on a sheet of paper. | No |
| **Page beside the code** | **Compilation** | The sheet at the right of the code. | No |
| **Live preview strip** | **View** | The formula under the cursor, below the text. | No |

## Working with others

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Suggest a change...** | **Edit** | A change to the selection, for someone to accept. The first time, it asks for the name that the others will see. | In a session, to its participants. Out of it, only when you send the project by Git or a cloud folder |
| **Suggestions...** | **Edit**, or **Review suggestions** in the notice | A notice says who suggested something. Opens the comparison, with **Accept**, **Reject**, **Skip** and the one before or after. **1 of 5** lists them all. | As above |
| **Host / Collaboration Settings** | **Tools** | Opens this project to others, who write at the same time. The module comes asleep. | Yes, to the participants: Tailscale, or a direct connection that may use a relay |
| **Join Hosted Project...** | **Tools** | Enters the session of someone else, with the invite. | Yes, to the host |
| **Session chat** | **Tools**, during a session | Messages between the participants. | Yes, to the participants |
| **Git Panel** | **Tools**, `F10` | Changes, commits, branches, history and conflicts. | Only fetch, pull and push, to the remote of the repository |
| **People with access** | In the Git panel | Who may read or write the repository, inviting and removing. | Yes, to the server of the repository |

## AI

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **AI Assistant** | **Tools**, `F9` | A chat about the document. What it writes opens as a comparison. The module comes asleep. | Yes, to the address you set. With Ollama, it stays in this computer |
| **AI completion** | **Tools**; `Alt+\` asks for one now | Suggests how the sentence goes on. `Tab` accepts. | As above |
| **Explain with AI** | On a problem | Asks about an error of the build. | As above |

## The window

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

## Help

| Feature | How to open | What it does | Goes online? |
| --- | --- | --- | --- |
| **Getting Started** | **Help** | The essential, in a few cards. | No |
| **Keybindings Cheatsheet** | **Help**, `F11` | Every shortcut, as it is now. | No |
| **Snippets Cheatsheet** | **Help**, `F11` | Every snippet, with what it writes. | No |
| **Interface & PDF Cheatsheet** | **Help** | The keys of the panels and of the PDF. | No |
| **Compilers and installation** | **Help** | Which programs each format needs. | No |
| **About texterm** | **Help** | The version, the licenses and the source code. | Only a click on a link, which opens the browser |
