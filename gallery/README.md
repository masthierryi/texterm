# Template gallery

What **More templates** shows in texterm. Each folder is a template: a main file (`main.tex`, `main.typ` or
`main.md`), what it needs, and a `cover.png`. Name and description are the first two lines:

```tex
% name: Lab report
% about: An experiment with measurements, a table and uncertainties.
```

**To send one**, add the folder, run `tools/gallery.py`, which writes `index.toml` with the SHA-256 of each
file, and open a pull request. Send only what you wrote, or what its license allows.

**A gallery of your group or university** is the same thing in any place on the web: copy this folder, run
`tools/gallery.py`, and put the address of your `index.toml` in `template_index`, in the settings of who will use it.
