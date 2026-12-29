#!/bin/bash
# Installs the package found in FOLDER, runs the installed program and removes it:
#
#   packaging/try.sh SYSTEM FOLDER
set -euo pipefail
cd "$2"
case $1 in
linux-*)
    folder=$(mktemp -d)
    tar -xzf texterm-*-"$1".tar.gz -C "$folder"
    folder=$(echo "$folder"/texterm-*)
    "$folder/install.sh" --yes
    installed=$HOME/.local/bin/texterm
    remove() { "$folder/install.sh" --uninstall; }
    ;;
macos-*)
    folder=$(mktemp -d)
    ditto -x -k texterm-*-"$1".zip "$folder"
    app=$(echo "$folder"/texterm-*/texterm.app)
    codesign --verify --strict --verbose=2 "$app"
    plutil -lint "$app/Contents/Info.plist"
    installed=$app/Contents/MacOS/texterm
    remove() { rm -rf "$folder"; }
    ;;
*)
    setup=$(echo ./texterm-*-"$1"-setup.exe)
    "$setup" //S
    installed=$LOCALAPPDATA/Programs/texterm/texterm.exe
    remove() { "$LOCALAPPDATA/Programs/texterm/uninstall.exe" //S; sleep 10; }
    ;;
esac
"$installed" --version | grep -E '^texterm [0-9]+\.'
"$installed" --help | grep -q serve
remove
if [ -e "$installed" ]; then
    echo "the program is still there"
    exit 1
fi
