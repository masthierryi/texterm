# Scope

What stayed out of this version, and why. What is neither here nor in [Features](features.md) was
not implemented; if another text of the project says otherwise, it is an error to report.

| Out | Why |
| --- | --- |
| A canvas to draw TikZ inside texterm | There are good programs for that, and [the drawing opens in them](features.md#️-writing) and comes back. A canvas of our own would be another program inside this one |
| Grammar with a language model or LanguageTool | [The comparison](#grammar) |
| A map of jumps for Typst and Markdown | Neither `typst` nor `pandoc` writes one. The jump pairs the words of the PDF with the ones of the text |
| Fast Mode for Typst | Its PDF appears in a fraction of a second; it is the preview |
| Typst inside the program, as a library | The preview would be some 100 ms faster, but the program would carry a compiler of its own version, and the PDF could differ from the one of the installed `typst` |
| A web client and a server of ours | A session is between the computers of who writes |
| Login of a university or company inside texterm | It would need a server registered with each one. [Tailscale](collaboration.md#which-network) already does that login, and texterm asks it who is there |
| Signed programs, MSIX | A certificate costs and belongs to a person or company. `SHA256SUMS.txt` allows checking the file |
| TeX, Typst and Pandoc inside the installer | They are large and have updates of their own. The installer offers each one from its origin |
| Smaller versions made with Cargo features | Taking code out would prevent changing one's mind; [modules sleep](configuration.md#modules) instead. The one exception is `p2p`, for who does not want iroh in the build |

## Grammar

| Option | For | Against |
| --- | --- | --- |
| [LanguageTool](https://languagetool.org) | Thousands of rules, 30 languages | A Java server of hundreds of MB beside the editor, or a request to the internet for each paragraph |
| [Harper](https://writewithharper.com) | Rust, fast, offline, Apache-2.0 | Only English |
| A table of rules in `data/grammar.txt` | One line for each mistake, 44 ms for 900 KB, Portuguese, English and Spanish, no network | Only finds what is in the table |

texterm has the third. It says little, and is seldom wrong when it speaks; a line in the table adds
a rule.
