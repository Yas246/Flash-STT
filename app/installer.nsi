; Flash STT : installation par utilisateur, sans droits administrateur.
; Compiler après le build release :
;   "C:\Program Files (x86)\NSIS\makensis.exe" app\installer.nsi
Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!define APPNAME "Flash STT"
!define VERSION "0.3.1"
!define APPID "com.flashstt.app"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define APPROVEDKEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flash STT"

; Le logo partout : fenêtre de l'installeur, Ajout/Suppression, désinstalleur.
!define MUI_ICON "icons\icon.ico"
!define MUI_UNICON "icons\icon.ico"
!define MUI_FINISHPAGE_RUN "flash-stt.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer Flash STT"

Name "${APPNAME}"
OutFile "..\_release\Flash-STT-Setup-x64.exe"
RequestExecutionLevel user
SetCompressor /SOLID lzma

InstallDir "$LOCALAPPDATA\Programs\Flash STT"
InstallDirRegKey HKCU "Software\${APPNAME}" "InstallDir"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1036 "ProductName" "${APPNAME}"
VIAddVersionKey /LANG=1036 "FileDescription" "Dictée vocale 100 % locale pour Windows"
VIAddVersionKey /LANG=1036 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=1036 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "LegalCopyright" "Licence MIT"

Section "Flash STT"
  ; L'app ouverte verrouille l'exe : fermeture correcte d'abord, forcée ensuite.
  nsExec::Exec 'taskkill /IM flash-stt.exe'
  Pop $0
  ${If} $0 == 0
    DetailPrint "Flash STT a été fermé pour l'installation."
    Sleep 2000
    nsExec::Exec 'taskkill /F /IM flash-stt.exe'
    Pop $0
  ${EndIf}

  SetOutPath "$INSTDIR"
  File "/oname=flash-stt.exe" "..\target\release\flash-stt.exe"
  File "dlls\cublas64_12.dll"
  File "dlls\cublasLt64_12.dll"

  CreateShortCut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\flash-stt.exe"
  CreateShortCut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\flash-stt.exe"

  WriteUninstaller "$INSTDIR\Uninstall ${APPNAME}.exe"
  WriteRegStr HKCU "Software\${APPNAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\flash-stt.exe"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "${APPNAME}"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall ${APPNAME}.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall ${APPNAME}.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /F /IM flash-stt.exe'
  Pop $0
  Sleep 500
  Delete "$INSTDIR\flash-stt.exe"
  Delete "$INSTDIR\cublas64_12.dll"
  Delete "$INSTDIR\cublasLt64_12.dll"
  Delete "$INSTDIR\Uninstall ${APPNAME}.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$DESKTOP\${APPNAME}.lnk"
  ; Le démarrage automatique ne doit pas pointer sur un exe parti.
  DeleteRegValue HKCU "${RUNKEY}" "${APPID}"
  DeleteRegValue HKCU "${APPROVEDKEY}" "${APPID}"
  DeleteRegKey HKCU "${UNKEY}"
  DeleteRegKey HKCU "Software\${APPNAME}"
  ; Les données (réglages, historique, modèles) sont conservées.
SectionEnd
