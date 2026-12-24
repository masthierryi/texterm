#!/bin/bash
# Baixa a PDFium que o texterm distribui e confere o seu SHA-256:
#
#   packaging/pdfium.sh win-x64|linux-x64 PASTA
#
# Deixa em PASTA a biblioteca (pdfium.dll ou libpdfium.so) e a pasta licenses.
# Trocar de versão é trocar o número e os dois resumos abaixo.
set -euo pipefail
build=8206
case ${1:-} in
win-x64) library=bin/pdfium.dll sum=6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489 ;;
linux-x64) library=lib/libpdfium.so sum=d9a0530e58ba813240eb699ad47c1c699e4dd6f967941b4a76ca1e9e61f38d89 ;;
*) sed -n '2,7p' "$0"; exit 2 ;;
esac
mkdir -p "$2"
cd "$2"
curl -fLsS --retry 3 -o pdfium.tgz \
    "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$build/pdfium-$1.tgz"
echo "$sum  pdfium.tgz" | sha256sum -c -
rm -rf unpacked licenses
mkdir unpacked
tar -xzf pdfium.tgz -C unpacked
cp "unpacked/$library" .
mkdir licenses
cp unpacked/LICENSE licenses/
if [ -d unpacked/licenses ]; then cp unpacked/licenses/* licenses/; fi
rm -rf unpacked pdfium.tgz
