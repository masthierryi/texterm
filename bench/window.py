#!/usr/bin/env python3
"""Mede o programa com janela: quanto demora a abrir, quanta memória e quanta CPU parado.

    bench/window.py target/dist/texterm examples/thesis_benchmark/main.tex

Ideia central: olhar de fora, como quem usa. Uma tela virtual (Xvfb) é fotografada até
a imagem parar de mudar, e o Linux diz a memória e a CPU do processo. Cada abertura usa
uma pasta pessoal vazia, então não há cache nem ajuste de ninguém no meio.

Não há placa de vídeo na tela virtual: quem desenha é o processador, e a memória que
ficaria na placa entra na conta. Os números servem para comparar versões na mesma
máquina, não para dizer quanto o programa ocupa em outra.

Pede: Linux, Xvfb, xdotool e Pillow. Sai: uma tabela em Markdown.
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
# Nome, se abre o documento, ajustes e a tecla a contar, em vez da abertura.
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
    """Quando apareceu a primeira imagem, e quando ela ficou como a final."""
    shots = []
    while time.monotonic() - began < 4:
        shots.append((time.monotonic() - began, ImageGrab.grab(xdisplay=SCREEN).convert("L")))
    last = shots[-1][1]
    first = next((t for t, image in shots if image.getbbox()), None)

    def settled(image):
        # O cursor pisca: meio por cento da tela pode ser diferente.
        changed = ImageChops.difference(image, last).histogram()
        return sum(changed[8:]) < last.width * last.height / 200

    return first, next(t for t, image in shots if settled(image))


def memory(pid):
    """MiB só do processo, e MiB com a parte dele do que é dividido com outros."""
    lines = pathlib.Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()[1:]
    sizes = {line.split(":")[0]: int(line.split()[1]) / 1024 for line in lines}
    return sizes["Private_Clean"] + sizes["Private_Dirty"], sizes["Pss"]


def processor(pid):
    fields = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def main(program, document):
    program, document = os.path.abspath(program), os.path.abspath(document)
    # Sem -noreset, a tela recomeça e derruba o programa quando a foto se desconecta.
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
                        # Sem gerenciador de janelas, ninguém dá o foco a ela.
                        env = dict(os.environ, DISPLAY=SCREEN)
                        find = ["xdotool", "search", "--onlyvisible", "--name", "texterm", "windowfocus"]
                        subprocess.run(find, env=env, stdout=subprocess.DEVNULL)
                        time.sleep(1)
                        began = time.monotonic()
                        subprocess.run(["xdotool", "key", key], env=env)
                        first, ready = opening(began)
                        first = ready
                    time.sleep(9)  # até o cursor parar de piscar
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
