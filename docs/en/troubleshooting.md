# Troubleshooting

## The PDF does not come out

| Sign | What to do |
| --- | --- |
| *Not found on the PATH nor in the usual folders* | Install what is missing ([which one](install.md)) and try again, without a restart. In an unusual folder, point to it in **Settings > LaTeX** or **Typst and Markdown** |
| A LaTeX package is missing | TeX Live: `tlmgr install name`. MiKTeX downloads it alone, except in offline mode |
| Markdown does not become a PDF | Pandoc reads the text, but another program draws the pages: install LaTeX, Typst, WeasyPrint or wkhtmltopdf |
| The build never ends | TeX may wait for an answer nobody will give. **Stop** ends every process; the last line of the log says where |
| An error that makes no sense | **Compiler > Clean aux rebuild**. If the saved preamble is the reason, turn it off in **Settings > LaTeX** |
| It works in the terminal and not here | texterm compiles outside the folder of the project. A document that reads its own auxiliary files by a fixed path needs a [recipe](configuration.md#recipes) |

## The PDF comes out, but does not appear

PDFium is missing. It comes with the published program: `pdfium.dll`, `libpdfium.so` or
`libpdfium.dylib` beside the executable. Who compiles the code runs `packaging/pdfium.sh`.

## A jump lands in the wrong place

In LaTeX, compile again: the map belongs to the last PDF. Typst and Markdown have no map, and a jump
can miss in what the document generates (contents, numbering, the text of a function).

## The window

- **Black or slow, on Linux.** texterm draws with the graphics card. Check its driver; in a virtual
  machine, `LIBGL_ALWAYS_SOFTWARE=1 texterm` uses the processor.
- **It does not open, or the drawing is broken.** texterm chooses DirectX 12, Vulkan or Metal, and tries
  OpenGL by itself when that fails. To choose by hand, set the variable `WGPU_BACKEND` to `gl`, `vulkan`
  or `dx12` before opening it.
- **Transparency does not work.** On Windows it follows the transparency option of the system; on
  Linux it needs a compositor.
- **I hid everything.** `F1` to `F4` bring the panels back. `Ctrl+Shift+P` opens the list of
  commands and `Ctrl+,` the settings, always.
- **Back to factory.** Close the program and rename the [settings folder](configuration.md). It is
  created again.

## Turning modules off did not lower the memory

It is expected: a module only loads when it is used, so what you never opened was not in the memory.
The [numbers](performance.md#memory) show what fills an idle window.

## Everything is underlined, or nothing is

The dictionary of the language is not installed, or the text is in another one: **Settings >
Editor**. To accept a word, right-click it.

## The AI does not answer

The model has to be running: `ollama serve` and `ollama pull llama3.2`. In **Settings > AI
Assistant**, refresh the list of models. Offline mode refuses services from outside, but not a model
on this computer.

## A direct session does not connect

Both sides need the internet, and the host has to open the door when the guest knocks. With
`collab_relay = "none"` it only connects when a direct path exists; go back to `public` to tell the
two cases apart. Some companies and universities block what is not the web: try
[Tailscale](collaboration.md#which-network) or a relay of your own on port 443.

## A key is asked again each time

The system has no credential store open. On Linux, install and unlock GNOME Keyring or KWallet;
without one, a key lasts until the program closes.

## I lost something

- Not saved, and the program fell: on opening again, it offers the recovered text.
- Changed and saved: **File > Version History**.
- Updated, and an option is gone: look for `config.toml.v0.bak` in the settings folder.

## Reporting a problem

**Help > About** shows the version. Open an [issue](https://github.com/masthierryi/texterm/issues)
with the smallest document that repeats the problem. The copied log already hides your name, keys
and addresses; look at it anyway. A security flaw is reported in private:
[SECURITY.md](https://github.com/masthierryi/texterm/blob/main/SECURITY.md).
