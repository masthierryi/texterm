#!/bin/bash
# Instala o pacote que está em PASTA, roda o programa instalado e o remove:
#
#   packaging/try.sh windows|linux PASTA
set -euo pipefail
cd "$2"
if [ "$1" = linux ]; then
    folder=$(mktemp -d)
    tar -xzf texterm-*-linux-x64.tar.gz -C "$folder"
    folder=$(echo "$folder"/texterm-*)
    "$folder/install.sh" --yes
    installed=$HOME/.local/bin/texterm
    remove() { "$folder/install.sh" --uninstall; }
else
    setup=$(echo ./texterm-*-windows-x64-setup.exe)
    "$setup" //S
    installed=$LOCALAPPDATA/Programs/texterm/texterm.exe
    remove() { "$LOCALAPPDATA/Programs/texterm/uninstall.exe" //S; sleep 10; }
fi
"$installed" --version | grep -E '^texterm [0-9]+\.'
"$installed" --help | grep -q serve
remove
if [ -e "$installed" ]; then
    echo "the program is still there"
    exit 1
fi
