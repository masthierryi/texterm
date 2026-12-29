#!/bin/bash
# Builds what is delivered from a program that is already compiled:
#
#   packaging/package.sh SYSTEM PROGRAM PDFIUM PDFIUM_LICENSES out/
#
# SYSTEM is windows-x64, linux-x64, macos-arm64 or macos-x64. Windows gets a .zip and
# the installer, Linux a .tar.gz with install.sh, a Mac a .zip with texterm.app; every
# system gets SHA256SUMS.txt. On Windows and Linux dates, owners and order are fixed:
# the same commit and program give the same bytes.
set -euo pipefail
[ $# = 5 ] || { sed -n '2,10p' "$0"; exit 2; }
system=$1 program=$(realpath "$2") library=$(realpath "$3") pdfium=$(realpath "$4")
mkdir -p "$5"
out=$(realpath "$5")
cd "$(dirname "$0")/.."

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
name=texterm-$version-$system
when=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}
# Windows and macOS only take numbers: 0.5.0-alpha.1 becomes 0.5.0.1.
read -r major minor patch build _ <<<"$(echo "$version" | tr -c '0-9\n' ' ') 0 0"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dist=$work/$name
mkdir -p "$dist/licenses"
cp LICENSE LICENSE-APACHE THIRD_PARTY_NOTICES.md README.md "$dist/"
cp crates/interface/data/fonts/*.txt crates/interface/data/*LICENSE* \
    crates/core/data/themes/*.LICENSE "$dist/licenses/"
if [ -d "$pdfium" ]; then
    mkdir "$dist/licenses/pdfium"
    cp -R "$pdfium/." "$dist/licenses/pdfium/"
else
    cp "$pdfium" "$dist/licenses/PDFium.txt"
fi

case $system in
macos-*)
    # A program for the wrong kind of Mac is found here, and not by who downloads it.
    arch=${system#macos-}
    for file in "$program" "$library"; do lipo "$file" -verify_arch "${arch/x64/x86_64}"; done
    # The licences stay beside the application and also travel inside it.
    app=$dist/texterm.app/Contents
    mkdir -p "$app/MacOS" "$app/Resources"
    cp "$program" "$library" "$app/MacOS/"
    cp packaging/macos/texterm.icns "$app/Resources/"
    cp -R "$dist/licenses" "$dist"/LICENSE* "$dist/THIRD_PARTY_NOTICES.md" "$app/Resources/"
    sed -e "s/@VERSION@/$version/" -e "s/@NUMBERS@/$major.$minor.$patch/" \
        packaging/macos/Info.plist >"$app/Info.plist"
    # Apple silicon refuses a program with no signature. "-" signs it without an
    # identity, so macOS still asks before the first start: see docs/en/install.md.
    codesign --force --sign - "$app/MacOS/$(basename "$library")"
    codesign --force --sign - "$dist/texterm.app"
    rm -f "$out/$name.zip"
    ditto -c -k --norsrc --keepParent "$dist" "$out/$name.zip"
    ;;
linux-*)
    cp "$program" "$library" packaging/linux/* "$dist/"
    tar --sort=name --mtime="@$when" --owner=0 --group=0 --numeric-owner \
        -C "$work" -c "$name" | gzip -n -9 >"$out/$name.tar.gz"
    ;;
windows-*)
    cp "$program" "$library" "$dist/"
    # The installer and the zip keep the date of each file.
    find "$work" -exec touch -d "@$when" {} +
    makensis=$(command -v makensis || echo "/c/Program Files (x86)/NSIS/makensis.exe")
    path() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else echo "$1"; fi; }
    SOURCE_DATE_EPOCH=$when "$makensis" -V2 -NOCD \
        "-DVERSION=$version" "-DVERSION4=$major.$minor.$patch.$build" \
        "-DDIST=$(path "$dist")" "-DLOGO=$(path "$PWD/assets/logo")" \
        "-DHERE=$(path "$PWD/packaging/windows")" \
        "-DOUT=$(path "$out/$name-setup.exe")" packaging/windows/installer.nsi
    rm -f "$out/$name.zip"
    if command -v zip >/dev/null; then
        (cd "$work" && find "$name" -type f | LC_ALL=C sort | TZ=UTC zip -qX9 "$out/$name.zip" -@)
    else
        (cd "$work" && 7z a -tzip -mx=9 "$(path "$out/$name.zip")" "$name" >/dev/null)
    fi
    ;;
*) echo "unknown system: $system"; exit 2 ;;
esac
if command -v sha256sum >/dev/null; then sum=(sha256sum); else sum=(shasum -a 256); fi
(cd "$out" && "${sum[@]}" texterm-* >SHA256SUMS.txt && cat SHA256SUMS.txt)
