#!/bin/sh
# Installs texterm for who runs it, without an administrator:
#
#   ./install.sh               installs and asks about the missing programs
#   ./install.sh --yes         installs only texterm, without asking
#   ./install.sh --uninstall   removes texterm; the settings stay
#
# TeX, Pandoc and Typst do not come along. If they are missing, the script asks and uses
# the package manager of the system, showing the command first; that is what asks for
# the password. Nothing is downloaded from anywhere else.
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
share=${XDG_DATA_HOME:-$HOME/.local/share}
home=$share/texterm-app
bin=$HOME/.local/bin
icon=$share/icons/hicolor/256x256/apps/texterm.png
entry=$share/applications/texterm.desktop

# Portuguese or English, according to the system.
case ${LC_ALL:-${LC_MESSAGES:-${LANG:-}}} in pt*) pt=1 ;; *) pt= ;; esac
say() { if [ "$pt" ]; then printf '%s\n' "$2"; else printf '%s\n' "$1"; fi; }
ask() {
    [ "$yes" ] && return 1
    if [ "$pt" ]; then printf '%s [s/N] ' "$2"; else printf '%s [y/N] ' "$1"; fi
    read -r answer || return 1
    case $answer in [sSyY]*) return 0 ;; *) return 1 ;; esac
}

yes=
case ${1:-} in
'') ;;
--yes) yes=1 ;;
--uninstall)
    rm -rf "$home"
    rm -f "$bin/texterm" "$icon" "$entry"
    say "texterm was removed. The settings remain in ~/.config/texterm." \
        "O texterm foi removido. As configurações continuam em ~/.config/texterm."
    exit 0
    ;;
*)
    sed -n '2,7p' "$0"
    exit 2
    ;;
esac

[ -f "$here/texterm" ] || {
    say "Run this script from the folder of the package." "Rode este script na pasta do pacote."
    exit 1
}
mkdir -p "$home" "$bin" "$(dirname "$icon")" "$(dirname "$entry")"
# An open program cannot be overwritten, but it can be replaced.
install -m 755 "$here/texterm" "$home/texterm.new"
mv -f "$home/texterm.new" "$home/texterm"
install -m 644 "$here/libpdfium.so" "$here"/LICENSE* "$here/THIRD_PARTY_NOTICES.md" "$home/"
cp -R "$here/licenses" "$home/"
ln -sf "$home/texterm" "$bin/texterm"
install -m 644 "$here/texterm.png" "$icon"
# The whole path: not every desktop has ~/.local/bin on the PATH.
sed "s|^Exec=texterm|Exec=\"$home/texterm\"|" "$here/texterm.desktop" >"$entry"
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$(dirname "$entry")" 2>/dev/null || true
fi
"$home/texterm" --version
case :$PATH: in *":$bin:"*) ;; *)
    say "Add $bin to PATH to use texterm in the terminal." \
        "Acrescente $bin ao PATH para usar o texterm no terminal."
    ;;
esac

# packages <apt> <dnf> <pacman> <zypper>: installs with what there is.
packages() {
    if command -v apt-get >/dev/null; then
        set -- apt-get install "$1"
    elif command -v dnf >/dev/null; then
        set -- dnf install "$2"
    elif command -v pacman >/dev/null; then
        set -- pacman -S "$3"
    elif command -v zypper >/dev/null; then
        set -- zypper install "$4"
    else
        say "No known package manager was found." "Nenhum gerenciador de pacotes conhecido foi encontrado."
        return 1
    fi
    command=$*
    [ "${command##* }" != - ] || return 1
    if [ "$(id -u)" != 0 ]; then command="sudo $command"; fi
    printf '+ %s\n' "$command"
    # Each list of packages is one word for each package.
    # shellcheck disable=SC2086
    $command
}
missing() { ! command -v "$1" >/dev/null; }
failed() { say "It was not installed. See $1" "Não foi instalado. Veja $1"; }

if missing pdflatex && ask \
    "Install LaTeX (TeX Live)? It is large and may take a long time." \
    "Instalar o LaTeX (TeX Live)? É grande e pode demorar bastante."; then
    packages \
        "texlive-latex-extra texlive-fonts-recommended texlive-science texlive-lang-portuguese texlive-luatex texlive-xetex biber latexmk" \
        "texlive-scheme-medium biber latexmk" \
        "texlive-basic texlive-latexextra texlive-fontsrecommended texlive-mathscience texlive-luatex texlive-xetex texlive-binextra biber" \
        "texlive-scheme-medium texlive-biber" || failed https://tug.org/texlive/
fi
if missing pandoc && ask \
    "Install Pandoc, for Markdown? It does not produce a PDF alone: it also needs LaTeX or Typst." \
    "Instalar o Pandoc, para Markdown? Sozinho ele não gera PDF: precisa também do LaTeX ou do Typst."; then
    packages pandoc pandoc pandoc-cli pandoc || failed https://pandoc.org/installing.html
fi
if missing typst && ask "Install Typst?" "Instalar o Typst?"; then
    # Only some systems have it among their packages.
    if command -v snap >/dev/null && missing pacman; then
        printf '+ sudo snap install typst\n'
        sudo snap install typst || failed https://github.com/typst/typst/releases
    else
        packages - typst typst typst || failed https://github.com/typst/typst/releases
    fi
fi
dictionary() {
    ask "Download the spelling dictionary $2 from github.com/wooorm/dictionaries?" \
        "Baixar o dicionário $2 de github.com/wooorm/dictionaries?" || return 0
    "$home/texterm" --install-dictionary "$1" || failed https://github.com/wooorm/dictionaries
}
dictionary pt "Português (Brasil)"
dictionary en "English (US)"
say "Done. Open texterm from the applications menu." "Pronto. Abra o texterm pelo menu de aplicativos."
