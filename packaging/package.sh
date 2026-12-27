#!/bin/bash
# Monta o que se entrega a partir do programa já compilado:
#
#   packaging/package.sh windows texterm.exe pdfium.dll   LICENCAS_DO_PDFIUM saida/
#   packaging/package.sh macos-arm64|macos-x64 texterm libpdfium.dylib LICENCAS_DO_PDFIUM saida/
#   packaging/package.sh linux   texterm     libpdfium.so LICENCAS_DO_PDFIUM saida/
#
# Sai, em saida/: no Windows, um .zip e o instalador; no Linux, um .tar.gz com o
# install.sh; no macOS, um .tar.gz nativo. No Linux, datas, donos e ordem são fixos: o mesmo commit e
# o mesmo programa dão os mesmos bytes.
set -euo pipefail
[ $# = 5 ] || { sed -n '2,9p' "$0"; exit 2; }
system=$1 program=$(realpath "$2") library=$(realpath "$3") pdfium=$(realpath "$4")
mkdir -p "$5"
out=$(realpath "$5")
cd "$(dirname "$0")/.."

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
[ "$version" ] || version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case "$system" in
    macos-arm64|macos-x64) name=texterm-$version-$system ;;
    linux|windows) name=texterm-$version-$system-x64 ;;
    *) exit 2 ;;
esac
when=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dist=$work/$name
mkdir -p "$dist/licenses"
cp "$program" "$library" LICENSE LICENSE-APACHE THIRD_PARTY_NOTICES.md README.md "$dist/"
cp crates/interface/data/fonts/*.txt crates/interface/data/*LICENSE* \
    crates/core/data/themes/*.LICENSE "$dist/licenses/"
if [ -d "$pdfium" ]; then
    mkdir "$dist/licenses/pdfium"
    cp -R "$pdfium/." "$dist/licenses/pdfium/"
else
    cp "$pdfium" "$dist/licenses/PDFium.txt"
fi

# No macOS, usar as ferramentas BSD e conferir os dois binários antes de publicar.
if [[ $system == macos-* ]]; then
    arch=arm64
    [[ $system != macos-x64 ]] || arch=x86_64
    for file in "$dist/texterm" "$dist/libpdfium.dylib"; do
        lipo "$file" -verify_arch "$arch"
    done
    COPYFILE_DISABLE=1 tar -czf "$out/$name.tar.gz" -C "$work" "$name"
    (cd "$out" && shasum -a 256 "$name.tar.gz" >SHA256SUMS.txt)
    exit 0
fi

[ "$system" != linux ] || cp packaging/linux/* "$dist/"
# O instalador e o zip guardam a data de cada arquivo.
find "$work" -exec touch -d "@$when" {} +

if [ "$system" = linux ]; then
    tar --sort=name --mtime="@$when" --owner=0 --group=0 --numeric-owner \
        -C "$work" -c "$name" | gzip -n -9 >"$out/$name.tar.gz"
else
    makensis=$(command -v makensis || echo "/c/Program Files (x86)/NSIS/makensis.exe")
    path() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else echo "$1"; fi; }
    # O Windows só aceita quatro números: 0.5.0-alpha.1 vira 0.5.0.1.
    numbers=$(echo "$version" | tr -c '0-9\n' ' ')
    read -r major minor patch build _ <<<"$numbers 0 0"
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
fi
(cd "$out" && sha256sum texterm-*-x64* >SHA256SUMS.txt && cat SHA256SUMS.txt)
