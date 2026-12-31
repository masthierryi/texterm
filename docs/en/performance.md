# Performance

Every number here has a command that repeats it. None says that texterm is faster than another editor:
for that, both would have to be measured on the same computer, with the same document, engine and cache
([comparisons](#comparisons)).

**Where.** texterm 0.6.1-beta.1, `dist` profile, December 28, 2026. A virtual machine with 2 cores of an
Intel Xeon at 2.30 GHz, 16 GB, no graphics card, Ubuntu 24.04, TeX Live 2023, Typst 0.15.1. **Without a card,
the processor draws**: on a common computer, what depends on the screen tends to be smaller. *Before* is
0.6.0-alpha.1, built with the same settings and measured in the same hour.

## Memory

| Median of 5 | Memory of its own, before | Now | Processor, idle |
| --- | ---: | ---: | ---: |
| Start page | 164 MiB | 148 MiB | 0.0 % |
| A LaTeX file | 164 MiB | 149 MiB | 0.0 % |
| The same, in Fast Mode | 164 MiB | 150 MiB | 0.0 % |
| The same, with only LaTeX awake | 153 MiB | 137 MiB | 0.0 % |
| The same, with the PDF | 177 MiB | 171 MiB | 0.0 % |

The drop comes from the graphics memory: smaller blocks to begin with, and no second softening of the edges,
which egui already softens. "Of its own" is what only the program uses. Most of an idle window is not the
editor: of about 60 MiB the program asks for while running, 48 are of the driver that stands for the graphics
card, 8 of the English dictionary, and about 4 of the editor (measured with `heaptrack` in an earlier version of
this month).

**Why sleeping modules barely change it.** A module is loaded when it is first used, so one that was never used
was not in the memory. Putting all to sleep but LaTeX saves 12 MiB here, almost all of it a dictionary; each
other dictionary costs from 8 to 20 MiB.

**On Windows**, December 30, 2026: Windows 10, GeForce RTX 2060, `release` profile, private memory 11 s after
opening a short Markdown file, without a dictionary installed.

| Awake | Private memory |
| --- | ---: |
| Only Markdown in Fast Mode | 247 MiB |
| The same and one more module, for each of 20 modules | 245 to 249 MiB |
| All | 246 to 249 MiB |

The difference is smaller than the one between two equal openings. The first windows of the round used 19 MiB more,
whatever was awake.

## Opening

| Until the window is ready, median of 5 in each round | Before, 2 rounds | Now, 3 rounds |
| --- | ---: | ---: |
| Start page | 406 to 514 ms | 328 to 385 ms |
| A LaTeX file | 332 to 400 ms | 257 to 388 ms |
| The same, in Fast Mode | 416 to 471 ms | 275 to 363 ms |
| The PDF, from `F8` | 100 to 125 ms | 57 to 67 ms |

The rounds differ because the machine is shared, and for a plain LaTeX file the two versions overlap. Every
opening is the first one, with an empty home folder: the time includes writing the settings and the templates. Idle, the program draws nothing, with or without a PDF; the cursor blinks for ten seconds after the
last key.

```sh
bench/window.py target/dist/texterm examples/thesis_benchmark/main.tex
```

## Size

| | Before | Now |
| --- | ---: | ---: |
| The program, Linux | 44.2 MB | 57.7 MB |

Direct sessions between networks (iroh) are 10.2 MB of the difference, about 230 crates more in the build, and
some 3.5 minutes more in the first one. `--no-default-features` leaves them out. Sleeping, they open nothing.

## A letter

From the key to the drawing ready for the card, with the whole program and a window of 1440 × 900. At 60 frames a
second there are 16.7 ms for everything.

| Lines | Where | Before | Now |
| ---: | --- | ---: | ---: |
| 681 | Code | 0.46 ms | 0.50 ms |
| 681 | Fast Mode | 0.76 ms | 0.77 ms |
| 681 | Page beside the code | 1.14 ms | 1.16 ms |
| 20,401 | Code | 0.35 ms | 0.38 ms |
| 20,401 | Fast Mode | 4.99 ms | 5.00 ms |
| 20,401 | Page beside the code | 5.96 ms | 6.04 ms |

Medians of five runs, one version after the other. A run in five was up to 50 % slower: the machine is shared.
A frame in which nothing changes costs from 0.1 to 0.7 ms.

```sh
cargo test --release frame_speed -- --ignored --nocapture
```

The document is a single file; a real thesis is divided in chapters of some hundreds of lines. With 20,401 lines,
Fast Mode reads the whole text again on each letter, but only interprets the paragraph that changed.

## Building

| Median of 5 | Before | Now |
| --- | ---: | ---: |
| First build, with an empty cache | 795 ms | 707 ms |
| Build after an edit | 321 ms | 309 ms |

A difference of this size is the noise of the machine. The example thesis has 9 pages. The time is almost all of
TeX. texterm adds the reading of the document and the copy of the PDF, and takes out the passes that would
change nothing.

```sh
target/dist/texterm --bench examples/thesis_benchmark/main.tex
```

**Compile on save.** With auto save, the build starts 800 ms after the last key (`auto_save_delay_ms`).

**Typst.** From saving to the PDF ready, in a document of 200 sections: **124 ms**, median of 3. A new process
each time took 750 ms. About 100 ms of it are a fixed wait of `typst watch` itself. Before a build, texterm waits
twice what the last one cost, between 60 and 250 ms; it used to be always 250.

```sh
cargo test --release -p texterm-editor only_what_changed_is_compiled_again -- --ignored --nocapture
```

## Jumps

Exactness, with real TeX, in documents that were not used to adjust it. Each document is compiled twice, the second
time with one color for each word, and the color says where the word came from:

| | Exact place |
| --- | ---: |
| From the PDF to the text, LaTeX | 99.80 % |
| From the text to the PDF, LaTeX | 99.88 % |
| Typst and Markdown, without a map | about 96 % |

| Time of a jump | First version | Since 0.6.0 |
| --- | ---: | ---: |
| Typst, 129 pages | 331 s | 55 ms |
| LaTeX, 175 pages | 558 ms | 74 ms |

Measured in 0.6.0-alpha.1; the code of the jumps has not changed since.

```sh
cargo test --release -p texterm-interface accuracy -- --ignored --nocapture
```

## Other paths

| | Before | Since 0.6.0 | Measure |
| --- | ---: | ---: | --- |
| Checking the structure of 1 MB of LaTeX | 28.7 ms | 3.8 ms | `scan_speed` |
| Reviewing the grammar of 902 KB | — | 44 ms | `grammar_speed` |
| Writing a revision of a session, 40 files | 27 ms | 3 ms | `storage_speed` |
| Color emoji, for each frame | — | 0.02 to 0.04 ms | `emoji_speed` |

## What was not measured

- **AI**: the time belongs to the model.
- **A session on a real network**: only between processes of one computer.
- **Windows** in this version. The numbers of
  [bench/COMPARISON.md](https://github.com/masthierryi/texterm/blob/main/bench/COMPARISON.md) are from the alpha
  0.1.0, on another machine.

## Comparisons

To compare with Overleaf, VS Code or TeXworks, by hand:

1. The same project, `examples/thesis_benchmark`, on the same computer; for Overleaf, note the plan and the speed
   of the network.
2. The same engine and recipe, with an empty cache the first time and a full one the others.
3. Record the screen and count the frames from the save key to the new page. Five times at least, and publish all.
4. Memory: the sum of the processes of the program, with the same file and the same PDF open.
