#!/usr/bin/env python3
"""Writes gallery/index.toml, the list that "More templates" reads.

A template is a folder of gallery/ with main.tex, main.typ or main.md, whose first lines say
its name and what it is for. The index adds the files and the SHA-256 of each, which the
program checks before it writes anything. With --check, fails if the index is old.
"""
import hashlib
import pathlib
import re
import sys

GALLERY = pathlib.Path(__file__).parent.parent / "gallery"


def index():
    text = "# Written by tools/gallery.py.\nversion = 1\n"
    for main in sorted(GALLERY.glob("*/main.*")):
        folder, head = main.parent, main.read_text(encoding="utf-8")
        name, about = re.match(r"\W+name: (.+)\n\W+about: (.+)\n", head).groups()
        text += f'\n[[template]]\nid = "{folder.name}"\nname = "{name}"\nabout = "{about}"\nfiles = [\n'
        for file in sorted(path for path in folder.rglob("*") if path.is_file()):
            digest = hashlib.sha256(file.read_bytes()).hexdigest()
            text += f'  {{ path = "{file.relative_to(folder).as_posix()}", sha256 = "{digest}" }},\n'
        text += "]\n"
    return text


file = GALLERY / "index.toml"
if sys.argv[1:] == ["--check"]:
    sys.exit(None if file.read_text(encoding="utf-8") == index() else "run tools/gallery.py")
file.write_text(index(), encoding="utf-8", newline="\n")
