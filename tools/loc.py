#!/usr/bin/env python3
"""Conta as linhas de código de cada módulo.

O tamanho é um orçamento: o núcleo precisa caber em um fim de semana de leitura,
e uma linha a mais tem de valer o que custa. Só conta o que se lê para entender o
programa: fora os testes, os comentários e as linhas em branco.

  tools/loc.py           a tabela por módulo e os maiores arquivos
  tools/loc.py --check   falha se o total passar de LIMIT ou se um arquivo não
                         começar dizendo o que resolve; quem precisa de mais
                         linhas muda o LIMIT no mesmo commit, à vista
"""
import collections
import pathlib
import re
import subprocess
import sys

LIMIT = 70_500
ROOT = pathlib.Path(__file__).resolve().parent.parent
TEST = re.compile(r"\s*#\[(cfg\((test|any\(test, .*)\)|test|tokio::test.*)\]$")


def count(text):
    """Código, comentários e testes. O rustfmt fecha um item na mesma coluna em
    que o abriu, e é assim que se acha o fim de um teste."""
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
