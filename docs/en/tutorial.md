# Tutorial

From zero to the first PDF in each format. Not installed yet? [Install](install.md).

## 1. The first page

![The start page](../../assets/screenshots/home.png)

Four ways in: a **blank project**, a **template**, a folder, or a loose file. A blank project asks
for the format (LaTeX, Typst or Markdown) and a name, and creates the folder with its main file.
`Ctrl+N` starts a loose document at any moment.

## 2. LaTeX

1. Create a blank LaTeX project, or take the template *Article*.
2. Type `sec` and `Tab` at the start of a line: a section appears with its title selected. `F11`
   shows the other snippets.
3. `F5` compiles. texterm reads the document, chooses the engine (pdfLaTeX, XeLaTeX or LuaLaTeX) and
   the bibliography program, and opens the PDF beside the text.
4. **Double-click a word of the PDF**: the cursor goes to that word. It works from the text to the
   PDF too.
5. Write a mistake on purpose (`\secton{x}`) and compile. `F7` opens the problems, and `Alt+F8` goes
   from one to the next.

Texterm translates build summaries and recognized diagnostics into the interface language.
The build log preserves the compiler's original output, which may be in English.

![Jumping between the PDF and the text](../../assets/screenshots/jumps.gif)

> [!TIP]
> `F6` is a **draft**: one pass, without pictures nor TikZ, to check the text quickly.

### A formula, in three ways

- **Snippets.** `mk` opens `$ $`; inside it, `//` becomes a fraction and `sr`, a square.
- **A window.** `Alt+E` builds the formula with a preview. `Alt+S` finds a symbol by its name ("not
  equal") or by its look.
- **By hand.** `\` opens the suggestions, with the drawing of each symbol.

`Ctrl+Shift+V` turns on **Fast Mode**: formulas, tables and figures are drawn in the text itself,
without compiling. Put the cursor in one and its code comes back.

![Typing a formula in Fast Mode](../../assets/screenshots/fast-mode.gif)

### A table

`Alt+T` opens a grid that works like a spreadsheet. Paste cells copied from Excel or LibreOffice,
merge, align and insert. With the cursor in a table of the document, the same keys open that table.

![The table editor](../../assets/screenshots/tables.gif)

### A reference

`Alt+R`, then part of the title, the author or the DOI. The entry goes to the `.bib` of the project
and the citation to the cursor. A library of Zotero or Mendeley answers in the same search ([how to
connect](configuration.md#zotero-and-mendeley)).

## 3. Typst

1. Create a blank Typst project.
2. Turn on **Compilation > Compile on save** and **File > Auto-Save**. The PDF follows what you
   type, because the `typst` program stays open between one build and the next.
3. The same shortcuts write the marks of Typst: `Ctrl+B` puts `*…*`, and `Alt+T` edits `#table`.

![Typst while typing](../../assets/screenshots/typst.gif)

## 4. Markdown

1. Create `notes.md`. Fast Mode shows it formatted: titles, lists, tasks, tables, code, formulas and
   notes.
2. `F5` makes the PDF with Pandoc. The engine and the appearance (GitHub, academic or yours) are in
   **Settings > Typst and Markdown**.
3. The PDF supports a subset of HTML in Markdown. Leave blank lines around Markdown blocks inside tags.

```markdown
<div align="center">

# Report

</div>

<details open><summary>Method</summary>

Text with a <mark>highlight</mark> and H<sub>2</sub>O.

</details>
```

In a PDF, `<details>` always shows its contents, with the summary in bold. A centered
`<div>` centers its contents. The GitHub appearance changes the look of the page. The PDF engine
determines how the document is drawn.

| PDF engine | HTML and custom styles |
| --- | --- |
| pdfLaTeX, XeLaTeX, LuaLaTeX | The filter converts supported tags to LaTeX. Use a `.tex` preamble for custom styles. |
| Typst | The filter converts supported tags to Typst. Use a `.typ` file with set and show rules. |
| WeasyPrint, wkhtmltopdf | Use inline `<style>` blocks or a custom `.css` file. CSS support varies by engine. |

For a custom stylesheet, select **Pandoc default** and an HTML engine, then set **Custom
style file**. This skips the GitHub and academic styles. Pandoc still supplies the HTML
template and the filter still removes scripts, frames and unsupported markup.

Offline Mode blocks remote images. A failed download leaves a warning and a placeholder.
For TeX engines, use PNG or PDF in place of SVG. The filter omits SVG images so that
compiling the document does not require shell escape.

## 5. A project with several files

Open the folder with `Ctrl+Alt+O`. The main document is found by itself; to fix another, right-click
it and choose **Set as main document**.

| Key | |
| --- | --- |
| `Ctrl+P` | Files, sections (`#`), labels (`@`), commands (`>`) and lines (`:`) of the whole project |
| `Ctrl+Shift+O` | The outline: the titles of the document, across its files |
| `Ctrl+Shift+X` | Moves the selection to a new file, included in its place |
| `Ctrl+Alt+S` | Saves a named version. **File > Version History** compares and restores |
| `F10` | Git |

## 6. Online collab

### Tailscale

The host needs the project and both devices need texterm. For other network options, see [Online collab](collaboration.md).

1. Install and connect [Tailscale](https://tailscale.com/download) on both computers. Confirm that
   the guest can access the host through the tailnet or an authorized device share.
2. On the host, open the project, save pending edits and enable **Collaboration** in
   **Settings > Modules**. Open **Tools > Host / Collaboration Settings**.
3. Select **Tailscale** under **Network**. Leave **Only these accounts** empty for this test, or
   enter the guest's Tailscale login. Keep the default TCP port `8420` if it is available and
   permitted by the host firewall and tailnet rules. Select **Start session**.
4. Send the copied invite privately. On the guest computer, enable **Collaboration**, open
   **Tools > Join Hosted Project**, paste the invite and select **Join**.
5. Enjoy.
6. The guest selects **Tools > Exit Session**. The host selects **End session** when finished.

### Direct 

The host needs the project and both devices need only texterm. 

1. On the host, open the project, save pending edits and enable **Collaboration** in
   **Settings > Modules**. Open **Tools > Host / Collaboration Settings**.
2. Select **Direct** under **Network**. Keep the default TCP port if it is available and
   permitted by the host firewall and tailnet rules. Select **Start session**.
3. Send the copied invite. On the guest computer, enable **Collaboration**, open
   **Tools > Join Hosted Project**, paste the invite and select **Join**.
4. In the host, accept the guests joining after confirming the security code.
5. Enjoy. 

The default public relay helps establish the encrypted connection. Compare the code shown to the guest with the host's approval dialog before selecting **Allow**. See [Online collab](collaboration.md#which-network) for relay choices, port details and security considerations, folder/cloud protection and git syncing. 



## 7. Make it yours

- `F1` to `F4` hide the left, bottom, top and right panels, as `h j k l` in Vim. **Settings >
  Layout** changes the side of each one.
- `Alt+Shift+T` changes the colors, shown on the whole window while you choose.
- **Settings > Appearance** changes the style: Code, the terminal one (TUI), or a package you
  import, such as Modern, Orchard, Studio, Blocks and Doll.
- **Settings > Modules** puts to sleep what you do not use.

![Changing the style](../../assets/screenshots/styles.gif)

The rest is in [Configuration](configuration.md).
