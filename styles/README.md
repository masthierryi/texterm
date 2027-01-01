# texterm — UI styles

Optional UI style packages for [texterm](https://github.com/masthierryi/texterm).

> [!NOTE]
> UI styles are currently distributed in this repository and may be moved to a dedicated styles repository in the future. The installation flow (`Settings > Appearance > Import Style`) will remain unchanged.

## Installation

1. **Download** the style ZIP you want from [Releases](../../releases) (or the `dist/` folder).
2. Open texterm and go to **Settings > Appearance > Import Style**.
3. Select the downloaded `.zip` file.
4. Click **Install and use** — the style switches live without restarting the app.

You can switch between installed styles at any time in **Settings > Appearance**.

### Command line

From this directory, run `texterm --import-style orchard`. From the repository root,
run `texterm --import-style styles/orchard`. An explicit `.zip` suffix is also accepted.
The command validates the local ZIP, installs and activates the style, and replaces
an installed package with the same ID. It does not download anything or copy the ZIP.
Installed files and settings live in the Texterm configuration directory, outside the
program directory. The original ZIP is left unchanged.

---

## Built-in defaults

Code and TUI ship inside the binary from `crates/interface/data/`. Optional styles use the same package format in `styles/<id>/`. Edit the folder and run `python3 tools/styles.py` to regenerate its ZIP. See [RICING.md](../RICING.md) for the format.

### 1. TUI *(built-in default)*

Neovim-inspired character-cell layout, sharp `0 px` corners, `1 px` borders, terminal-style popups, and uniform row heights.

| Editor + PDF + Project Tree | Settings |
| :---: | :---: |
| ![TUI — Editor, PDF, Project Tree](./images/tui-1.jpg) | ![TUI — Settings](./images/tui-2.jpg) |

### 2. Code *(built-in default)*

Compact IDE / VS Code-inspired layout with framed panes, integrated tabs, crisp borders, and dense panel ergonomics.

| Editor + PDF + Project Tree | Settings |
| :---: | :---: |
| ![Code — Editor, PDF, Project Tree](./images/code-1.jpg) | ![Code — Settings](./images/code-2.jpg) |

---

## Additional styles

Download the ZIP for each style and import it via **Settings > Appearance > Import Style**.


### 3. Orchard

Warm, organic palette and softer spacing for long writing sessions.

| Editor + PDF + Project Tree | Settings |
| :---: | :---: |
| ![Orchard — Editor, PDF, Project Tree](./images/orchard-1.jpg) | ![Orchard — Settings](./images/orchard-2.jpg) |

### 4. Studio

Focused, studio-like minimal chrome with balanced contrast for split-screen setups.

| Editor + PDF + Project Tree | Settings |
| :---: | :---: |
| ![Studio — Editor, PDF, Project Tree](./images/studio-1.jpg) | ![Studio — Settings](./images/studio-2.jpg) |

### 5. Doll

Playful, rounded pastel styling with soft surfaces and friendly accents.

| Editor + PDF + Project Tree | Settings |
| :---: | :---: |
| ![Doll — Editor, PDF, Project Tree](./images/doll-1.jpg) | ![Doll — Settings](./images/doll-2.jpg) |

### 6. Blocks

Chunky, high-contrast block styling with distinct borders and bold focus states.

| Editor + PDF + Project Tree | Settings |
| :---: | :---: |
| ![Blocks — Editor, PDF, Project Tree](./images/blocks-1.jpg) | ![Blocks — Settings](./images/blocks-2.jpg) |

### 7. Modern GUI

VS Code-inspired framed panes, tab integration with the active pane, proportional UI typography, and elevated Settings cards.

| Editor + PDF + Project Tree | Settings |
| :---: | :---: |
| ![Modern GUI — Editor, PDF, Project Tree](./images/modern-1.jpg) | ![Modern GUI — Settings](./images/modern-2.jpg) |


---

## Creating your own style

Check [CUSTOMIZING.md](../../CUSTOMIZING.md)

Licensed under [MIT](LICENSE).
