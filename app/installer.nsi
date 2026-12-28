; Flash STT : installation par utilisateur, sans droits administrateur.
; Compiler après le build release :
;   "C:\Program Files (x86)\NSIS\makensis.exe" app\installer.nsi
Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!define APPNAME "Flash STT"
!define VERSION "0.3.2"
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

Function Log
  Pop $0
  FileOpen $9 "$TEMP\fstt-install.log" a
  FileSeek $9 0 END
  FileWrite $9 "$0$\r$\n"
  FileClose $9
FunctionEnd

Section "Flash STT"
  ; L'app ouverte verrouille l'exe : fermeture correcte, forcée en secours,
  ; puis attente de sa disparition. On ne dépend pas du code de retour de
  ; taskkill : tasklist seul dit si le processus est encore là.
  Push "debut"
  Call Log
  ; L'ancienne version 3.1 (flash-stt-v3.exe, %LOCALAPPDATA%\Flash STT) est
  ; un programme différent aux yeux de Windows : sans cette étape, elle
  ; cohabiterait avec la nouvelle et se relancerait au démarrage.
  nsExec::Exec 'taskkill /IM flash-stt-v3.exe'
  Pop $0
  Sleep 1000
  nsExec::Exec 'taskkill /F /IM flash-stt-v3.exe'
  Pop $0
  ${If} ${FileExists} "$LOCALAPPDATA\Flash STT\uninstall.exe"
    nsExec::Exec '"$LOCALAPPDATA\Flash STT\uninstall.exe" /S'
    Pop $0
    ; Le désinstalleur NSIS se copie et rend la main tout de suite : le vrai
    ; ménage continue en tâche de fond, on lui laisse un instant.
    Sleep 3000
    RMDir /r "$LOCALAPPDATA\Flash STT"
    DetailPrint "L'ancienne version 3.1 a été retirée."
  ${EndIf}
  ; Son démarrage automatique ne doit pas survivre.
  DeleteRegValue HKCU "${RUNKEY}" "Flash STT"
  DeleteRegValue HKCU "${APPROVEDKEY}" "Flash STT"

  nsExec::Exec 'taskkill /IM flash-stt.exe'
  Pop $0
  Sleep 1500
  nsExec::Exec 'taskkill /F /IM flash-stt.exe'
  Pop $0
  StrCpy $1 0
  ${Do}
    nsExec::Exec 'tasklist /FI "IMAGENAME eq flash-stt.exe"'
    Pop $0
    Push "tasklist code : $0"
    Call Log
    ${If} $0 != 0
      ${ExitDo}
    ${EndIf}
    Sleep 500
    IntOp $1 $1 + 1
    ${If} $1 > 20
      MessageBox MB_OK|MB_ICONEXCLAMATION "Flash STT est encore ouvert. Ferme-le, puis attends quelques secondes : l'installation continuera toute seule."
      StrCpy $1 0
    ${EndIf}
  ${Loop}
  Push "app fermée"
  Call Log

  SetOutPath "$INSTDIR"
  ; Gros fichiers : extraction sous un nom temporaire puis renommage. Un
  ; antivirus qui scanne le fichier extrait ne bloque pas le renommage,
  ; alors qu'il fait souvent échouer une écriture directe de 221 Mo.
  ClearErrors
  File "/oname=flash-stt.tmp" "target\release\flash-stt.exe"
  ${If} ${Errors}
    Push "ERREUR exe"
    Call Log
    Quit
  ${EndIf}
  Delete /REBOOTOK "$INSTDIR\flash-stt.exe"
  Rename "$INSTDIR\flash-stt.tmp" "$INSTDIR\flash-stt.exe"
  ${If} ${Errors}
    Push "ERREUR renommage exe"
    Call Log
    Quit
  ${EndIf}
  ClearErrors
  File "/oname=cublas64_12.tmp" "dlls\cublas64_12.dll"
  ${If} ${Errors}
    Push "ERREUR cublas64"
    Call Log
    Quit
  ${EndIf}
  Delete /REBOOTOK "$INSTDIR\cublas64_12.dll"
  Rename "$INSTDIR\cublas64_12.tmp" "$INSTDIR\cublas64_12.dll"
  ClearErrors
  File "/oname=cublasLt64_12.tmp" "dlls\cublasLt64_12.dll"
  ${If} ${Errors}
    Push "ERREUR cublasLt"
    Call Log
    Quit
  ${EndIf}
  Delete /REBOOTOK "$INSTDIR\cublasLt64_12.dll"
  Rename "$INSTDIR\cublasLt64_12.tmp" "$INSTDIR\cublasLt64_12.dll"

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
