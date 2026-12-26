; Installeur Windows de Schola Sumeriana (NSIS 3).
; S'installe pour l'utilisateur courant, sans droits d'administrateur.
;
; À lancer par build.ps1 ou build.sh, qui fournissent :
;   VERSION  version du programme, par exemple 0.1.0
;   BINARY   chemin de schola-sumeriana.exe
;   OUTPUT   chemin de l'installeur à produire

Unicode true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"

!define NAME "Schola Sumeriana"
!define EXE "schola-sumeriana.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ScholaSumeriana"

Name "${NAME}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Schola Sumeriana"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
BrandingText "${NAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1036 "ProductName" "${NAME}"
VIAddVersionKey /LANG=1036 "FileDescription" "Installation de ${NAME}"
VIAddVersionKey /LANG=1036 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "LegalCopyright" "Licence MIT"

!define MUI_ICON "schola-sumeriana.ico"
!define MUI_UNICON "schola-sumeriana.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "bandeau.bmp"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "Ce programme va installer ${NAME} ${VERSION}, une application pour apprendre à lire et à tracer le cunéiforme sumérien.$\r$\n$\r$\nAucun droit d'administrateur n'est nécessaire.$\r$\n$\r$\nCliquez sur Suivant pour continuer."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer ${NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "${NAME} demande une version 64 bits de Windows."
        Abort
    ${EndIf}
FunctionEnd

; Un programme ouvert verrouille son fichier : on demande de le fermer.
!macro WAIT_CLOSED UN
Function ${UN}WaitClosed
    retry:
    IfFileExists "$INSTDIR\${EXE}" 0 free
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE}" a
    IfErrors busy
    FileClose $0
    Goto free
    busy:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Fermez ${NAME}, puis réessayez." /SD IDCANCEL IDRETRY retry
    Abort
    free:
FunctionEnd
!macroend
!insertmacro WAIT_CLOSED ""
!insertmacro WAIT_CLOSED "un."

Section "${NAME}" MAIN
    SectionIn RO
    Call WaitClosed
    SetOutPath "$INSTDIR"
    File "/oname=${EXE}" "${BINARY}"
    File "/oname=LICENCE.txt" "..\..\LICENSE"
    SetOutPath "$INSTDIR\licences-polices"
    File "..\..\assets\fonts\OFL-*.txt"
    SetOutPath "$INSTDIR"
    CreateShortCut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"

    WriteUninstaller "$INSTDIR\desinstaller.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${NAME}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXE}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\desinstaller.exe"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\desinstaller.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section /o "Raccourci sur le Bureau" DESKTOP
    CreateShortCut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${EXE}"
SectionEnd

LangString DESC_MAIN ${LANG_FRENCH} "Le programme et son raccourci dans le menu Démarrer."
LangString DESC_DESKTOP ${LANG_FRENCH} "Ajoute aussi un raccourci sur le Bureau."
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${MAIN} $(DESC_MAIN)
    !insertmacro MUI_DESCRIPTION_TEXT ${DESKTOP} $(DESC_DESKTOP)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; La progression, dans %APPDATA%\schola-sumeriana, est toujours conservée.
Section "Uninstall"
    Call un.WaitClosed
    Delete "$INSTDIR\${EXE}"
    Delete "$INSTDIR\LICENCE.txt"
    Delete "$INSTDIR\licences-polices\OFL-*.txt"
    RMDir "$INSTDIR\licences-polices"
    Delete "$INSTDIR\desinstaller.exe"
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\${NAME}.lnk"
    Delete "$DESKTOP\${NAME}.lnk"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
