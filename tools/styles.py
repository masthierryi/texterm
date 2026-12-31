#!/usr/bin/env python3
"""Writes styles/<id>.zip, the files people import, from each folder styles/<id>/.

The files are stored and not compressed, in order and without a date: the same folder gives
the same bytes on every machine, whatever its version of zlib. With --check, fails if a ZIP
is old, is missing or has no folder.
"""
import io
import pathlib
import sys
import zipfile

STYLES = pathlib.Path(__file__).parent.parent / "styles"


def package(folder):
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w", zipfile.ZIP_STORED) as archive:
        files = [path for path in folder.rglob("*") if path.is_file()]
        for path in sorted(files, key=lambda path: path.relative_to(folder).as_posix()):
            entry = zipfile.ZipInfo(path.relative_to(folder).as_posix())
            entry.create_system = 3
            entry.external_attr = 0o100644 << 16
            archive.writestr(entry, path.read_bytes())
    return data.getvalue()


ready = {path.parent.with_suffix(".zip"): package(path.parent) for path in STYLES.glob("*/style.toml")}
found = set(STYLES.glob("*.zip"))
if sys.argv[1:] == ["--check"]:
    old = [path.name for path, data in sorted(ready.items()) if path not in found or path.read_bytes() != data]
    old += [f"{path.name} (no folder)" for path in sorted(found - ready.keys())]
    sys.exit(f"run tools/styles.py: {', '.join(old)}" if old else None)
for path, data in ready.items():
    path.write_bytes(data)
for path in found - ready.keys():
    path.unlink()
