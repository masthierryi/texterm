#!/usr/bin/env python3
"""Fails when a change breaks one of the promises of the program:

    python3 bench/guard.py target/release/texterm examples/thesis_benchmark

It opens a project in a virtual screen, as a person would, with every module awake, and
looks from outside. The idea is to catch a step backwards, not to measure: the limits
leave room for a slow machine. `bench/window.py` is the one that measures.

- No network. `strace` sees every connection of the program and of what it starts; the
  only addresses allowed are of this computer.
- The window, the memory and the processor at rest stay under LIMITS.
- The program file stays under its size.

Asks for: Linux, Xvfb, strace and Pillow. Out: one line per promise, and 1 if one broke.
"""
import os
import pathlib
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

from PIL import ImageGrab

SCREEN = ":95"
LIMITS = {"window, s": 4.0, "private memory, MiB": 320, "processor at rest, %": 5, "program, MB": 80}


def launch(command, home):
    env = dict(os.environ, HOME=str(home), DISPLAY=SCREEN, LIBGL_ALWAYS_SOFTWARE="1",
               XDG_CONFIG_HOME=str(home / "config"), XDG_DATA_HOME=str(home / "data"),
               XDG_CACHE_HOME=str(home / "cache"))
    env.pop("WAYLAND_DISPLAY", None)
    return subprocess.Popen(command, env=env, stderr=subprocess.DEVNULL, start_new_session=True)


def settings(home):
    """Every module awake, also those that start asleep."""
    names = re.findall(r'info\(\w+, "(\w+)"', pathlib.Path(__file__).parent.parent.joinpath(
        "crates/core/src/modules.rs").read_text(encoding="utf-8"))
    folder = home / "config/texterm"
    folder.mkdir(parents=True)
    folder.joinpath("config.toml").write_text(
        "schema_version = 2\nshow_hints_on_startup = false\n[modules]\n"
        + "".join(f"{name} = true\n" for name in names))


def connections(program, project, home):
    log = home / "strace.txt"
    command = ["strace", "-f", "-qq", "-e", "trace=connect,sendto", "-o", str(log), program, project]
    process = launch(command, home)
    time.sleep(12)
    os.killpg(process.pid, signal.SIGKILL)  # strace outlives a polite request
    process.wait()
    found = set()
    for line in log.read_text(errors="replace").splitlines():
        address = re.search(r'sin6?_port=htons\((\d+)\).*?(?:inet_addr\("|inet_pton\(AF_INET6, ")([^"]+)', line)
        if address and not address[2].startswith("127.") and address[2] != "::1":
            found.add(f"{address[2]}:{address[1]}")
    return sorted(found)


def at_rest(program, project, home):
    began = time.monotonic()
    process = launch([program, project], home)
    try:
        while not ImageGrab.grab(xdisplay=SCREEN).convert("L").getbbox():
            if time.monotonic() - began > 30:
                sys.exit("no window in 30 s")
            time.sleep(0.02)
        window = time.monotonic() - began
        time.sleep(14)

        def busy():
            fields = pathlib.Path(f"/proc/{process.pid}/stat").read_text().rsplit(")", 1)[1].split()
            return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

        before = busy()
        time.sleep(5)
        processor = (busy() - before) / 5 * 100
        lines = pathlib.Path(f"/proc/{process.pid}/smaps_rollup").read_text().splitlines()[1:]
        sizes = {line.split(":")[0]: int(line.split()[1]) / 1024 for line in lines}
        return window, sizes["Private_Clean"] + sizes["Private_Dirty"], processor
    finally:
        process.kill()
        process.wait()


def open_screen():
    command = ["Xvfb", SCREEN, "-noreset", "-screen", "0", "1440x900x24"]
    screen = subprocess.Popen(command, stderr=subprocess.DEVNULL)
    time.sleep(1)
    return screen


def main(program, project):
    program, project = os.path.abspath(program), os.path.abspath(project)
    screen = open_screen()
    home = pathlib.Path(tempfile.mkdtemp(prefix="texterm-guard-"))
    try:
        settings(home)
        away = connections(program, project, home)
        # A new one: what the last window drew stays in the old.
        screen.kill()
        screen.wait()
        screen = open_screen()
        size = os.path.getsize(program) / 1e6
        found = dict(zip(LIMITS, (*at_rest(program, project, home), size)))
    finally:
        screen.kill()
        shutil.rmtree(home, ignore_errors=True)
    print(f"{'broken' if away else 'ok':8}network at startup: {', '.join(away) or 'none'}")
    for name, limit in LIMITS.items():
        state = "ok" if found[name] <= limit else "broken"
        print(f"{state:8}{name}: {found[name]:.1f} (limit {limit})")
    sys.exit(bool(away) or any(found[name] > limit for name, limit in LIMITS.items()))


if len(sys.argv) != 3:
    sys.exit(__doc__)
main(*sys.argv[1:])
