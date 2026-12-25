#!/bin/bash
# Downloads the PDFium that texterm ships and checks its SHA-256:
#
#   packaging/pdfium.sh windows-x64|linux-x64|macos-arm64|macos-x64 FOLDER
#
# Leaves the library (pdfium.dll, libpdfium.so or libpdfium.dylib) and a licenses
# folder in FOLDER. A new version is a new number and four new sums below.
set -euo pipefail
build=8206
case ${1:-} in
windows-x64) name=win-x64 library=bin/pdfium.dll sum=6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489 ;;
linux-x64) name=linux-x64 library=lib/libpdfium.so sum=d9a0530e58ba813240eb699ad47c1c699e4dd6f967941b4a76ca1e9e61f38d89 ;;
macos-arm64) name=mac-arm64 library=lib/libpdfium.dylib sum=ff8b91a67548f723170700a4b6ca68d4facf40c12996b503f33b7a8b440fbc45 ;;
macos-x64) name=mac-x64 library=lib/libpdfium.dylib sum=db2e919b147fb3135ee7a8c4ee6266facf0639c29c15f4b057b13d57a0101122 ;;
*) sed -n '2,7p' "$0"; exit 2 ;;
esac
mkdir -p "$2"
cd "$2"
curl -fLsS --retry 3 -o pdfium.tgz \
    "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$build/pdfium-$name.tgz"
# A Mac has shasum, the others have sha256sum.
if command -v sha256sum >/dev/null; then check=(sha256sum); else check=(shasum -a 256); fi
echo "$sum  pdfium.tgz" | "${check[@]}" -c -
rm -rf unpacked licenses
mkdir unpacked
tar -xzf pdfium.tgz -C unpacked
cp "unpacked/$library" .
mkdir licenses
cp unpacked/LICENSE licenses/
if [ -d unpacked/licenses ]; then cp unpacked/licenses/* licenses/; fi
rm -rf unpacked pdfium.tgz
