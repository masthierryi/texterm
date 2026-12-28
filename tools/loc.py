#!/usr/bin/env python3
"""Counts the lines of code of each module.

The size is a budget: the core has to fit in a weekend of reading, and one more line has
to be worth what it costs. Only what is read to understand the program counts: tests,
comments and blank lines stay out.

  tools/loc.py           the table by module and the largest files
  tools/loc.py --check   fails if the total goes over LIMIT or if a file does not start by
                         saying what it solves; who needs more lines changes LIMIT in the
                         same commit, in sight
"""
import collections
import pathlib
import re
import subprocess
import sys

LIMIT = 78_000
ROOT = pathlib.Path(__file__).resolve().parent.parent
TEST = re.compile(r"\s*#\[(cfg\((test|any\(test, .*)\)|test|tokio::test.*)\]$")


def count(text):
    """Code, comments and tests. rustfmt closes an item in the same column where it
    opened, and that is how the end of a test is found."""
    code = comments = tests = 0
    until = None
    for line in text.split("\n"):
        bare = line.strip()
        if until is not None:
            tests += bool(bare)
            closes = line == until + "}" or (line.startswith(until) and line.endswith(";")
                                             and line[len(until):len(until) + 1].isalpha())
            until = None if closes or line == until + "};" else until
        elif TEST.match(line):
            tests += 1
            until = line[: len(line) - len(line.lstrip())]
        elif bare.startswith("//"):
            comments += 1
        else:
            code += bool(bare)
    return code, comments, tests


def main():
    names = subprocess.check_output(["git", "ls-files", "*.rs"], cwd=ROOT, text=True).split()
    modules, files, silent = collections.defaultdict(lambda: [0, 0, 0]), [], []
    for name in names:
        text = (ROOT / name).read_text(encoding="utf-8")
        parts = pathlib.PurePath(name).with_suffix("").parts
        is_test = "tests" in parts or parts[-1].endswith("tests")
        counted = count(text)
        if is_test:
            counted = (0, 0, sum(counted))
        elif not re.match(r"(#!\[.*\]\n)*(//!.*\n){3}", text):
            silent.append(name)
        crate = parts[1] if parts[0] == "crates" else "app"
        module = parts[3] if parts[0] == "crates" and len(parts) > 3 else parts[-1]
        for i, n in enumerate(counted):
            modules[(crate, module)][i] += n
        files.append((counted[0], name))
    total = [sum(row[i] for row in modules.values()) for i in range(3)]
    if "--check" in sys.argv:
        problems = [f"{name}: does not open by saying what it solves" for name in silent]
        if total[0] > LIMIT:
            problems.append(f"{total[0]} lines of code, over the limit of {LIMIT}")
        sys.exit("\n".join(problems) or 0)
    print(f"{'module':34}{'code':>8}{'comments':>10}{'tests':>8}")
    for crate in dict.fromkeys(crate for crate, _ in sorted(modules)):
        rows = {m: row for (c, m), row in modules.items() if c == crate}
        print(f"{crate:34}" + "{:8}{:10}{:8}".format(*map(sum, zip(*rows.values()))))
        for module, row in sorted(rows.items(), key=lambda item: -item[1][0]):
            print(f"  {module:32}" + "{:8}{:10}{:8}".format(*row))
    print(f"{'total':34}" + "{:8}{:10}{:8}".format(*total))
    print("\nlargest files")
    for lines, name in sorted(files, reverse=True)[:12]:
        print(f"{lines:8}  {name}")


if __name__ == "__main__":
    main()
