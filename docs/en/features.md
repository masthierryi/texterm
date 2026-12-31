# Features

What texterm does, by subject, with the limits of each part. What stayed out is in
[Scope](scope.md), and [every command](commands.md) has its own line: how to open it, and whether it goes online.
[How each feature works](how-it-works.md) has the use, the options and what is behind each one.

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

## ⚡ Fast Mode

![Fast Mode](../../assets/screenshots/fast.png)

The document drawn in the text itself, without compiling: sections, formulas, tables, figures,
theorems, lists, bibliography, contents and, in Markdown, what GitHub shows. The cursor enters a
block and its code comes back.

**Page view**: a sheet in place of the code, to write on it, or beside it, to read.

![A page beside the code](../../assets/screenshots/page-beside.png)

*Limit:* it is not TeX. The breaks are the ones written in the text, not the ones TeX would compute,
and what it does not know appears as code.

## 🔧 Building

- **Automatic**: engine, bibliography and index are chosen by reading the document, without Perl nor
  `latexmk`. Your own recipes are in [recipes.toml](configuration.md#recipes).
- Auxiliary files stay out of the project: only the PDF comes back.
- As many passes as TeX asks for; the bibliography only when it changed.
- **Draft** (`F6`): one pass, without the figures, TikZ and listings you choose to skip.
- Problems with file and line, walked with `Alt+F8`, explained in the language of the interface; the
  whole log beside.
- Typst keeps its program open, and the wait before each build follows what the document costs.

## 📄 PDF

One page or all in a column, selection, links, colors of the theme or inverted, an aged paper
for long readings, and a window of its own for a second monitor. Compiling again changes neither the page nor the scrolling.

**A double click on a word leads to the same word on the other side.** Measured with real TeX in
documents that were not used to adjust it: 99.80 % exact from the PDF to the text, 99.88 % the other
way. In Typst and Markdown, about 96 % in 36 documents.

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

## 👥 Online collab

The same text at the same time, with cursors, margin comments, suggestions, chat and, if the host
allows it, builds for who has no TeX. No account, and no server of ours. See [Online collab](collaboration.md).

## 🤖 AI, only if you want it

Off from the start. A chat (`F9`), suggestions while typing, and **Explain with AI** on a problem,
with a local model ([Ollama](https://ollama.com)) or a service that speaks the API of OpenAI.

**It never writes in the document by itself.** Every suggested code opens as a comparison, and only
**Accept** changes the text, as one edit you can undo.

![A correction as a comparison](../../assets/screenshots/proposal.png)

*Limit:* tested against an imitation server, not with real models.

## 🎨 Looks

Seven styles of interface, each with a dark and a light theme of its own; more than thirty color
themes, and the ones of [Zed](https://zed.dev); panels on any side; color emoji; English and
Portuguese; Mica and Acrylic on Windows. Optional sounds.

![The terminal style](../../assets/screenshots/tui.png)
