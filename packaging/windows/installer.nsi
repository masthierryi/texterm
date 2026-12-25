; Installer of texterm for Windows (NSIS 3, Unicode).
;
; It installs only for who runs it, without asking for an administrator. What does not
; belong to texterm (TeX, Typst, Pandoc, dictionaries) does not come embedded: each item
; says where it comes from, starts unchecked and is downloaded from its own author.
; Their contracts are accepted by who installs, in the window of each; nothing is
; accepted here on behalf of anybody.
;
; In: the `DIST` folder with the program ready. Out: `OUT`. Who calls it is
; packaging/package.sh.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!include Sections.nsh

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\texterm"
!define APP_PATH "Software\Microsoft\Windows\CurrentVersion\App Paths\texterm.exe"

Name "texterm"
BrandingText "texterm ${VERSION}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\texterm"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
ShowInstDetails show

!define MUI_ICON "${LOGO}\logo.ico"
!define MUI_UNICON "${LOGO}\logo.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${HERE}\side.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "${HERE}\head.bmp"
!define MUI_HEADERIMAGE_RIGHT
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\texterm.exe"
!define MUI_FINISHPAGE_NOAUTOCLOSE

; The texts that come with NSIS in Portuguese are conversational ("pra", "seu").
!define MUI_WELCOMEPAGE_TITLE "texterm ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "$(WELCOME)"
!define MUI_LICENSEPAGE_TEXT_TOP " "
!define MUI_LICENSEPAGE_TEXT_BOTTOM "$(LICENSE)"
!define MUI_COMPONENTSPAGE_TEXT_TOP "$(COMPONENTS)"
!define MUI_COMPONENTSPAGE_TEXT_COMPLIST "$(COMPONENTS_LIST)"
!define MUI_COMPONENTSPAGE_TEXT_DESCRIPTION_INFO "$(COMPONENTS)"
!define MUI_DIRECTORYPAGE_TEXT_TOP "$(FOLDER)"
!define MUI_FINISHPAGE_TITLE "$(FINISHED)"
!define MUI_FINISHPAGE_TEXT "$(FINISHED_HELP)"
!define MUI_FINISHPAGE_RUN_TEXT "$(RUN)"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(REMOVE)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${DIST}\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; The first is the one that counts on a Windows in another language.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "PortugueseBR"

VIProductVersion "${VERSION4}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductName" "texterm"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileDescription" "texterm setup"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "LegalCopyright" "MIT OR Apache-2.0"

; Each text in both languages, side by side.
!macro TEXT name english portuguese
  LangString ${name} ${LANG_ENGLISH} "${english}"
  LangString ${name} ${LANG_PORTUGUESEBR} "${portuguese}"
!macroend
!insertmacro TEXT WELCOME "Editor of LaTeX, Typst and Markdown.$\r$\n$\r$\nThe installation is for the current user and does not require an administrator. The next steps select the components and the folder." "Editor de LaTeX, Typst e Markdown.$\r$\n$\r$\nA instalação é feita para o usuário atual e não exige administrador. As próximas etapas selecionam os componentes e a pasta."
!insertmacro TEXT LICENSE "The program is free software. Select I Agree to continue." "O programa é software livre. Selecione Eu Concordo para continuar."
!insertmacro TEXT COMPONENTS "Select the components to install. Hover over an item to read its description." "Selecione os componentes a instalar. Posicione o ponteiro sobre um item para ler a descrição."
!insertmacro TEXT COMPONENTS_LIST "Components:" "Componentes:"
!insertmacro TEXT FOLDER "Select the installation folder." "Selecione a pasta de instalação."
!insertmacro TEXT FINISHED "Installation complete" "Instalação concluída"
!insertmacro TEXT FINISHED_HELP "texterm is in the Start menu.$\r$\n$\r$\nIf the TeX Live installer was selected, it continues in its own window." "O texterm está no menu Iniciar.$\r$\n$\r$\nSe o TeX Live foi selecionado, o instalador dele continua em janela própria."
!insertmacro TEXT RUN "Open texterm" "Abrir o texterm"
!insertmacro TEXT REMOVE "texterm will be removed from the folder below. The documents are not affected." "O texterm será removido da pasta abaixo. Os documentos não são afetados."
!insertmacro TEXT PROGRAM "texterm (required)" "texterm (obrigatório)"
!insertmacro TEXT PROGRAM_HELP "The program and the PDF library (PDFium)." "O programa e a biblioteca de PDF (PDFium)."
!insertmacro TEXT MENU "Start menu shortcut" "Atalho no menu Iniciar"
!insertmacro TEXT DESKTOP "Desktop shortcut" "Atalho na área de trabalho"
!insertmacro TEXT OPEN "Open with texterm" "Abrir com o texterm"
!insertmacro TEXT OPEN_HELP "Adds texterm to the Open with menu of .tex, .bib, .typ and .md files. The default program does not change." "Inclui o texterm no menu Abrir com dos arquivos .tex, .bib, .typ e .md. O programa padrão não muda."
!insertmacro TEXT TOOLS "Programs that produce the PDF" "Programas que geram o PDF"
!insertmacro TEXT TOOLS_HELP "texterm works without them, but only as an editor with a preview. Each one is downloaded from its author." "O texterm funciona sem eles, mas só como editor com prévia. Cada um é baixado do próprio autor."
!insertmacro TEXT TEXLIVE_HELP "LaTeX, complete (recommended). Downloads the official installer from tug.ctan.org. It may take hours and over 8 GB." "LaTeX, completo (recomendado). Baixa o instalador oficial de tug.ctan.org. Pode levar horas e ocupar mais de 8 GB."
!insertmacro TEXT MIKTEX_HELP "LaTeX, small: downloads each package on first use. An alternative to TeX Live, installed by winget (MiKTeX.MiKTeX)." "LaTeX, pequeno: baixa cada pacote no primeiro uso. Alternativa ao TeX Live, instalada pelo winget (MiKTeX.MiKTeX)."
!insertmacro TEXT TYPST_HELP "Compiles .typ files. Installed by winget (Typst.Typst)." "Compila arquivos .typ. Instalado pelo winget (Typst.Typst)."
!insertmacro TEXT PANDOC_HELP "Reads Markdown. It does not produce a PDF alone: it also needs LaTeX or Typst. Installed by winget (JohnMacFarlane.Pandoc)." "Lê Markdown. Sozinho não gera PDF: precisa também do LaTeX ou do Typst. Instalado pelo winget (JohnMacFarlane.Pandoc)."
!insertmacro TEXT WORDS "Spelling dictionaries" "Dicionários de ortografia"
!insertmacro TEXT WORDS_HELP "Downloaded from github.com/wooorm/dictionaries, each with its license. More languages in Settings > Editor." "Baixados de github.com/wooorm/dictionaries, cada um com a sua licença. Outros idiomas em Configurações > Editor."
!insertmacro TEXT FOUND "already installed" "já instalado"
!insertmacro TEXT IN_USE "texterm is open. Close it and select Retry." "O texterm está aberto. Feche-o e selecione Repetir."
!insertmacro TEXT NOT_DONE "could not be installed. Open its official page?" "não pôde ser instalado. Abrir a página oficial?"
!insertmacro TEXT WORDS_FAILED "The dictionary could not be downloaded. It can be installed later in Settings > Editor." "Não foi possível baixar o dicionário. Ele pode ser instalado depois em Configurações > Editor."
!insertmacro TEXT KEEP "Also delete the settings, snippets, dictionaries and version history?" "Excluir também as configurações, os snippets, os dicionários e o histórico de versões?"

Section "$(PROGRAM)" SEC_PROGRAM
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; A new version over the old one: the open file cannot be replaced.
  ${While} ${FileExists} "$INSTDIR\texterm.exe"
    ClearErrors
    Delete "$INSTDIR\texterm.exe"
    ${If} ${Errors}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(IN_USE)" /SD IDCANCEL IDRETRY +2
      Abort
    ${EndIf}
  ${EndWhile}
  File "${DIST}\texterm.exe"
  File "${DIST}\pdfium.dll"
  File "${DIST}\LICENSE"
  File "${DIST}\LICENSE-APACHE"
  File "${DIST}\THIRD_PARTY_NOTICES.md"
  RMDir /r "$INSTDIR\licenses"
  File /r "${DIST}\licenses"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "texterm"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\texterm.exe"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "texterm"
  WriteRegStr HKCU "${UNINSTALL}" "URLInfoAbout" "https://github.com/masthierryi/texterm"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  SetDetailsPrint none
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  SetDetailsPrint both
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" "$0"
  ; `texterm` in Run and in `start texterm`, without touching the PATH.
  WriteRegStr HKCU "${APP_PATH}" "" "$INSTDIR\texterm.exe"
SectionEnd

Section "$(MENU)" SEC_MENU
  CreateShortcut "$SMPROGRAMS\texterm.lnk" "$INSTDIR\texterm.exe"
SectionEnd

Section /o "$(DESKTOP)" SEC_DESKTOP
  CreateShortcut "$DESKTOP\texterm.lnk" "$INSTDIR\texterm.exe"
SectionEnd

Section "$(OPEN)" SEC_OPEN
  WriteRegStr HKCU "Software\Classes\texterm.document" "" "texterm"
  WriteRegStr HKCU "Software\Classes\texterm.document\DefaultIcon" "" "$INSTDIR\texterm.exe,0"
  WriteRegStr HKCU "Software\Classes\texterm.document\shell\open\command" "" '"$INSTDIR\texterm.exe" "%1"'
  !macro OPEN_WITH extension
    WriteRegNone HKCU "Software\Classes\${extension}\OpenWithProgids" "texterm.document"
  !macroend
  !insertmacro OPEN_WITH ".tex"
  !insertmacro OPEN_WITH ".bib"
  !insertmacro OPEN_WITH ".typ"
  !insertmacro OPEN_WITH ".md"
  ${RefreshShellIcons}
SectionEnd

; winget shows its own window, with the license and the progress. Without it, or if it
; fails, the page of the author remains.
!macro WINGET name package page
  DetailPrint "winget install --exact --id ${package}"
  ClearErrors
  ExecWait '"$LOCALAPPDATA\Microsoft\WindowsApps\winget.exe" install --exact --id ${package}' $0
  ${If} ${Errors}
  ${OrIf} $0 <> 0
    MessageBox MB_YESNO|MB_ICONQUESTION "${name} $(NOT_DONE)$\r$\n${page}" /SD IDNO IDNO +2
    ExecShell "open" "${page}"
  ${EndIf}
!macroend

SectionGroup /e "$(TOOLS)" SEC_TOOLS
  Section /o "TeX Live" SEC_TEXLIVE
    DetailPrint "https://tug.ctan.org/systems/texlive/tlnet/install-tl-windows.exe"
    nsExec::ExecToLog '"$SYSDIR\curl.exe" --fail --location --silent --show-error --output "$TEMP\install-tl-windows.exe" https://tug.ctan.org/systems/texlive/tlnet/install-tl-windows.exe'
    Pop $0
    ${If} $0 == 0
      ; It takes hours: it goes on alone, in a window of its own.
      Exec '"$TEMP\install-tl-windows.exe"'
    ${Else}
      MessageBox MB_YESNO|MB_ICONQUESTION "TeX Live $(NOT_DONE)$\r$\nhttps://tug.org/texlive/windows.html" /SD IDNO IDNO +2
      ExecShell "open" "https://tug.org/texlive/windows.html"
    ${EndIf}
  SectionEnd
  Section /o "MiKTeX" SEC_MIKTEX
    !insertmacro WINGET "MiKTeX" "MiKTeX.MiKTeX" "https://miktex.org/download"
  SectionEnd
  Section /o "Typst" SEC_TYPST
    !insertmacro WINGET "Typst" "Typst.Typst" "https://github.com/typst/typst/releases"
  SectionEnd
  Section /o "Pandoc" SEC_PANDOC
    !insertmacro WINGET "Pandoc" "JohnMacFarlane.Pandoc" "https://pandoc.org/installing.html"
  SectionEnd
SectionGroupEnd

; Who downloads is the program itself, in the same way as in the settings.
!macro DICTIONARY language
  nsExec::ExecToLog '"$INSTDIR\texterm.exe" --install-dictionary ${language}'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONINFORMATION "$(WORDS_FAILED)" /SD IDOK
  ${EndIf}
!macroend

SectionGroup "$(WORDS)" SEC_WORDS
  Section /o "Português (Brasil)" SEC_PT
    !insertmacro DICTIONARY pt
  SectionEnd
  Section /o "English (US)" SEC_EN
    !insertmacro DICTIONARY en
  SectionEnd
SectionGroupEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_PROGRAM} $(PROGRAM_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_OPEN} $(OPEN_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_TOOLS} $(TOOLS_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_TEXLIVE} $(TEXLIVE_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_MIKTEX} $(MIKTEX_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_TYPST} $(TYPST_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_PANDOC} $(PANDOC_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_WORDS} $(WORDS_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_PT} $(WORDS_HELP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_EN} $(WORDS_HELP)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; What is already on the computer appears like this, and is not installed again.
!macro DETECT program section name
  SearchPath $0 "${program}"
  ${If} $0 != ""
    SectionSetText ${section} "${name} ($(FOUND))"
    SectionSetFlags ${section} ${SF_RO}
  ${EndIf}
!macroend

Function .onInit
  !insertmacro DETECT "pdflatex.exe" ${SEC_TEXLIVE} "TeX Live"
  !insertmacro DETECT "pdflatex.exe" ${SEC_MIKTEX} "MiKTeX"
  !insertmacro DETECT "typst.exe" ${SEC_TYPST} "Typst"
  !insertmacro DETECT "pandoc.exe" ${SEC_PANDOC} "Pandoc"
FunctionEnd

Section "Uninstall"
  ; One by one: the folder may have been chosen with other things inside.
  Delete "$INSTDIR\texterm.exe"
  Delete "$INSTDIR\pdfium.dll"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\LICENSE-APACHE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  RMDir /r "$INSTDIR\licenses"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\texterm.lnk"
  Delete "$DESKTOP\texterm.lnk"
  !macro FORGET extension
    DeleteRegValue HKCU "Software\Classes\${extension}\OpenWithProgids" "texterm.document"
  !macroend
  !insertmacro FORGET ".tex"
  !insertmacro FORGET ".bib"
  !insertmacro FORGET ".typ"
  !insertmacro FORGET ".md"
  DeleteRegKey HKCU "Software\Classes\texterm.document"
  DeleteRegKey HKCU "${APP_PATH}"
  DeleteRegKey HKCU "${UNINSTALL}"
  ${RefreshShellIcons}
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(KEEP)" /SD IDNO IDNO +3
  RMDir /r "$APPDATA\texterm"
  RMDir /r "$LOCALAPPDATA\texterm"
SectionEnd
