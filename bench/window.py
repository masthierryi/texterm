#!/usr/bin/env python3
"""Measures the program with its window: time to open, memory and CPU while idle.

    bench/window.py target/dist/texterm examples/thesis_benchmark/main.tex

The idea: to look from outside, as who uses it. A virtual screen (Xvfb) is photographed
until the image stops changing, and Linux tells the memory and the CPU of the process.
Each opening uses an empty home folder, so there is no cache nor setting of anybody.

There is no graphics card on the virtual screen: the processor draws, and the memory that
would stay on the card enters the count. The numbers serve to compare versions on the
same machine, not to say how much the program takes on another.

Needs: Linux, Xvfb, xdotool and Pillow. Out: a table in Markdown.
"""
import os
import pathlib
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

from PIL import ImageChops, ImageGrab

RUNS = 5
SCREEN = ":97"
ASLEEP = ["typst", "markdown", "fast_mode", "pdf_viewer", "autocomplete", "snippets", "linter",
          "folding", "symbols", "equations", "tables", "references", "templates", "images",
          "tikz", "spelling", "grammar", "history", "git"]
SLEEP = "\n[modules]\n" + "".join(f"{module} = false\n" for module in ASLEEP)
# Name, whether it opens the document, settings and the key to time instead of the
# opening.
CASES = [
    ("Start page", False, "", None),
    ("A LaTeX file", True, "", None),
    ("The same, in Fast Mode", True, "inline_preview = true\n", None),
    ("The same, every module asleep but LaTeX", True, SLEEP, None),
    ("The same, with its PDF; time from `F8`", True, "", "F8"),
]


def start(program, document, settings):
    home = pathlib.Path(tempfile.mkdtemp(prefix="texterm-bench-"))
    (home / "config/texterm").mkdir(parents=True)
    hints = "show_hints_on_startup = " + ("false\n" if document else "true\n")
    (home / "config/texterm/config.toml").write_text("schema_version = 1\n" + hints + settings)
    env = dict(os.environ, HOME=str(home), DISPLAY=SCREEN, LIBGL_ALWAYS_SOFTWARE="1",
               XDG_CONFIG_HOME=str(home / "config"), XDG_DATA_HOME=str(home / "data"),
               XDG_CACHE_HOME=str(home / "cache"))
    env.pop("WAYLAND_DISPLAY", None)
    began = time.monotonic()
    command = [program] + ([document] if document else [])
    return subprocess.Popen(command, env=env, stderr=subprocess.DEVNULL), began, home


def opening(began):
    """When the first picture appeared, and when it became like the final one."""
    shots = []
    while time.monotonic() - began < 4:
        shots.append((time.monotonic() - began, ImageGrab.grab(xdisplay=SCREEN).convert("L")))
    last = shots[-1][1]
    first = next((t for t, image in shots if image.getbbox()), None)

    def settled(image):
        # The cursor blinks: half a percent of the screen may differ.
        changed = ImageChops.difference(image, last).histogram()
        return sum(changed[8:]) < last.width * last.height / 200

    return first, next(t for t, image in shots if settled(image))


def memory(pid):
    """MiB of the process alone, and MiB with its share of what is divided with others."""
    lines = pathlib.Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()[1:]
    sizes = {line.split(":")[0]: int(line.split()[1]) / 1024 for line in lines}
    return sizes["Private_Clean"] + sizes["Private_Dirty"], sizes["Pss"]


def processor(pid):
    fields = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def main(program, document):
    program, document = os.path.abspath(program), os.path.abspath(document)
    # Without -noreset the screen starts again and takes the program down when the
    # picture disconnects.
    screen = ["Xvfb", SCREEN, "-noreset", "-screen", "0", "1440x900x24"]
    screen = subprocess.Popen(screen, stderr=subprocess.DEVNULL)
    time.sleep(1)
    print(f"| Median of {RUNS} | First picture | Settled | Private memory | With its share | CPU at rest |")
    print("| --- | ---: | ---: | ---: | ---: | ---: |")
    try:
        for name, wants_file, settings, key in CASES:
            rows = []
            for run in range(RUNS):
                process, began, home = start(program, document if wants_file else None, settings)
                try:
                    first, ready = opening(began)
                    if key:
                        # With no window manager, nobody gives it the focus.
                        env = dict(os.environ, DISPLAY=SCREEN)
                        find = ["xdotool", "search", "--onlyvisible", "--name", "texterm", "windowfocus"]
                        subprocess.run(find, env=env, stdout=subprocess.DEVNULL)
                        time.sleep(1)
                        began = time.monotonic()
                        subprocess.run(["xdotool", "key", key], env=env)
                        first, ready = opening(began)
                        first = ready
                    time.sleep(9)  # until the cursor stops blinking
                    before, since = processor(process.pid), time.monotonic()
                    time.sleep(10)
                    busy = (processor(process.pid) - before) / (time.monotonic() - since) * 100
                    rows.append((first, ready, *memory(process.pid), busy))
                finally:
                    process.kill()
                    process.wait()
                    shutil.rmtree(home, ignore_errors=True)
            first, ready, private, share, busy = (statistics.median(column) for column in zip(*rows))
            print(f"| {name} | {first * 1000:.0f} ms | {ready * 1000:.0f} ms | {private:.0f} MiB "
                  f"| {share:.0f} MiB | {busy:.1f} % |", flush=True)
    finally:
        screen.kill()


if len(sys.argv) != 3:
    sys.exit(__doc__)
main(*sys.argv[1:])
