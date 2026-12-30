; Windows installer for Voice Training Pro. Build with packaging/windows/build-installer.ps1
; or: makensis -DVERSION=1.4.0 -DEXE=path\to\app.exe -DOUTFILE=setup.exe installer.nsi
Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!ifndef VERSION
  !error "Pass -DVERSION=x.y.z"
!endif
!ifndef EXE
  !error "Pass -DEXE=path to voice-training-pro.exe"
!endif
!ifndef OUTFILE
  !define OUTFILE "voice-training-pro-${VERSION}-x86_64-windows-setup.exe"
!endif
!ifndef ROOT
  !define ROOT "..\.."
!endif

!define APP "Voice Training Pro"
!define BIN "voice-training-pro.exe"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoiceTrainingPro"
!define KEY "Software\VoiceTrainingPro"

Name "${APP}"
OutFile "${OUTFILE}"
; Installs for the current user, so no administrator rights are needed.
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "${KEY}" "InstallDir"
BrandingText "${APP} ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APP} Setup"
VIAddVersionKey "CompanyName" "Voice Training Pro contributors"
VIAddVersionKey "LegalCopyright" "MIT License"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!define MUI_ICON "voice-training-pro.ico"
!define MUI_UNICON "voice-training-pro.ico"
!define MUI_ABORTWARNING
!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "${KEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Installer Language"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${BIN}"
!define MUI_LICENSEPAGE_BUTTON "$(^NextBtn)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${ROOT}\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "PortugueseBR"

LangString SecApp ${LANG_ENGLISH} "${APP} (required)"
LangString SecApp ${LANG_SPANISH} "${APP} (obligatorio)"
LangString SecApp ${LANG_FRENCH} "${APP} (obligatoire)"
LangString SecApp ${LANG_GERMAN} "${APP} (erforderlich)"
LangString SecApp ${LANG_PORTUGUESEBR} "${APP} (obrigatório)"
LangString SecStart ${LANG_ENGLISH} "Start menu shortcut"
LangString SecStart ${LANG_SPANISH} "Acceso directo en el menú Inicio"
LangString SecStart ${LANG_FRENCH} "Raccourci du menu Démarrer"
LangString SecStart ${LANG_GERMAN} "Verknüpfung im Startmenü"
LangString SecStart ${LANG_PORTUGUESEBR} "Atalho no menu Iniciar"
LangString SecDesk ${LANG_ENGLISH} "Desktop shortcut"
LangString SecDesk ${LANG_SPANISH} "Acceso directo en el escritorio"
LangString SecDesk ${LANG_FRENCH} "Raccourci sur le bureau"
LangString SecDesk ${LANG_GERMAN} "Desktop-Verknüpfung"
LangString SecDesk ${LANG_PORTUGUESEBR} "Atalho na área de trabalho"
LangString SecData ${LANG_ENGLISH} "Also delete my settings, history, packs and recordings"
LangString SecData ${LANG_SPANISH} "Borrar también mis ajustes, historial, paquetes y grabaciones"
LangString SecData ${LANG_FRENCH} "Supprimer aussi mes réglages, mon historique, mes packs et mes enregistrements"
LangString SecData ${LANG_GERMAN} "Auch Einstellungen, Verlauf, Pakete und Aufnahmen löschen"
LangString SecData ${LANG_PORTUGUESEBR} "Apagar também minhas configurações, histórico, pacotes e gravações"
LangString Running ${LANG_ENGLISH} "${APP} is running. Close it and choose Retry."
LangString Running ${LANG_SPANISH} "${APP} está abierto. Ciérralo y pulsa Reintentar."
LangString Running ${LANG_FRENCH} "${APP} est ouvert. Fermez-le puis cliquez sur Réessayer."
LangString Running ${LANG_GERMAN} "${APP} läuft noch. Schließe die App und wähle Wiederholen."
LangString Running ${LANG_PORTUGUESEBR} "${APP} está aberto. Feche-o e escolha Repetir."

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
  SetShellVarContext current
FunctionEnd

Function un.onInit
  !insertmacro MUI_UNGETLANGUAGE
  SetShellVarContext current
FunctionEnd

; Wait until the old executable can be replaced.
!macro RemoveOld
  ${Do}
    ClearErrors
    ${If} ${FileExists} "$INSTDIR\${BIN}"
      Delete "$INSTDIR\${BIN}"
    ${EndIf}
    ${IfNot} ${Errors}
      ${Break}
    ${EndIf}
    IfSilent 0 +3
    SetErrorLevel 2
    Quit
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" IDRETRY +2
    Abort
  ${Loop}
!macroend

Section "$(SecApp)"
  SectionIn RO
  SetOutPath "$INSTDIR"
  !insertmacro RemoveOld
  File "/oname=${BIN}" "${EXE}"
  File "/oname=README.md" "${ROOT}\README.md"
  File "/oname=LICENSE.txt" "${ROOT}\LICENSE"
  !insertmacro MUI_LANGDLL_SAVELANGUAGE
  File "/oname=CHANGELOG.md" "${ROOT}\CHANGELOG.md"
  Delete "$INSTDIR\CLIP-MATCH.md"
  Delete "$INSTDIR\${BIN}.old"
  SetOutPath "$INSTDIR\docs"
  File "${ROOT}\docs\*.md"
  SetOutPath "$INSTDIR\docs\images"
  File "${ROOT}\docs\images\*"
  SetOutPath "$INSTDIR"
  File "/oname=FONT-LICENSES.txt" "${ROOT}\assets\fonts\OFL.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\${BIN},0"
  WriteRegStr HKCU "${UNINST}" "Publisher" "Voice Training Pro contributors"
  WriteRegStr HKCU "${UNINST}" "URLInfoAbout" "https://github.com/B8S1L/voice-training-pro"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" "$0"
SectionEnd

Section "$(SecStart)"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${BIN}"
SectionEnd

Section /o "$(SecDesk)"
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${BIN}"
SectionEnd

Section "un.$(SecApp)"
  SectionIn RO
  !insertmacro RemoveOld
  ; Only files this installer wrote are removed.
  Delete "$INSTDIR\${BIN}.old"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\CLIP-MATCH.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\docs\ARCHITECTURE.md"
  Delete "$INSTDIR\docs\CLIP-MATCH.md"
  Delete "$INSTDIR\docs\GUIDE.md"
  Delete "$INSTDIR\docs\INSTALL.md"
  Delete "$INSTDIR\docs\PACKS.md"
  Delete "$INSTDIR\docs\PRIVACY.md"
  Delete "$INSTDIR\docs\SCREENSHOTS.md"
  Delete "$INSTDIR\docs\TROUBLESHOOTING.md"
  Delete "$INSTDIR\docs\images\editor.jpg"
  Delete "$INSTDIR\docs\images\harmonics.jpg"
  Delete "$INSTDIR\docs\images\history.jpg"
  Delete "$INSTDIR\docs\images\lobby.jpg"
  Delete "$INSTDIR\docs\images\logo.png"
  Delete "$INSTDIR\docs\images\pitch.jpg"
  Delete "$INSTDIR\docs\images\practice.jpg"
  Delete "$INSTDIR\docs\images\prompts.jpg"
  Delete "$INSTDIR\docs\images\show.jpg"
  Delete "$INSTDIR\docs\images\spectrogram.jpg"
  Delete "$INSTDIR\docs\images\winner.jpg"
  RMDir "$INSTDIR\docs\images"
  RMDir "$INSTDIR\docs"
  Delete "$INSTDIR\FONT-LICENSES.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "${UNINST}"
  DeleteRegKey HKCU "${KEY}"
SectionEnd

Section /o "un.$(SecData)"
  RMDir /r "$APPDATA\voice-training-pro"
  RMDir /r "$LOCALAPPDATA\voice-training-pro"
SectionEnd
