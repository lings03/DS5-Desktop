; Per-user installer for Windows x64. Build it with build.ps1.
;
; Command line, unchanged since the first releases because installed clients use
; it to update themselves:
;   /S          silent
;   /UPDATE     replace the program only: no prompts, no new shortcuts
;   /R          with /S, start the client afterwards
;   /ARGS ...   arguments for that start
;   /D=folder   install folder; last and unquoted

!ifndef VERSION | EXE | OUT
  !error "Pass /DVERSION= /DEXE= /DOUT="
!endif
!define /ifndef PRODUCT "DS5 Dongle"

; A test build must not touch the settings of the real client.
!if "${PRODUCT}" == "DS5 Dongle"
  !define DATA "com.ds5dongle.desktop"
!else
  !define DATA "${PRODUCT}"
!endif

!define PUBLISHER "ds5dongle"
!define EXENAME "ds5dongle-desktop.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT}"
!define FOLDER_KEY "Software\${PUBLISHER}\${PRODUCT}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Unicode true
SetCompressor /SOLID lzma
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
RequestExecutionLevel user
; By default a silent install skips a file it cannot write and reports success.
AllowSkipFiles off

Name "${PRODUCT}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\${PRODUCT}"
InstallDirRegKey HKCU "${FOLDER_KEY}" ""

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${PRODUCT}"
VIAddVersionKey "FileDescription" "${PRODUCT}"
VIAddVersionKey "LegalCopyright" ""
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!include MUI2.nsh
!include FileFunc.nsh

!define MUI_ICON "..\assets\app-icon\icon.ico"
!define MUI_UNICON "${MUI_ICON}"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_NOAUTOCLOSE
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXENAME}"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(desktopShortcut)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION DesktopShortcut

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES

!include /CHARSET=UTF8 languages.nsh

Var Update
Var PreviousFolder

!macro INIT
  ; NSIS matches the display language, then its primary language, which would
  ; show simplified Chinese in Hong Kong and Macao.
  System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
  ${If} $0 = 3076
  ${OrIf} $0 = 5124
    StrCpy $LANGUAGE ${LANG_TRADCHINESE}
  ${EndIf}
  ${GetOptions} $CMDLINE "/UPDATE" $0
  ${IfNot} ${Errors}
    StrCpy $Update 1
  ${EndIf}
!macroend

!macro CLOSE_APP un
; Waits up to $1 x 100 ms. $0 stays empty while the installed exe is in use.
Function ${un}WaitForExe
  ${Do}
    FileOpen $0 "$INSTDIR\${EXENAME}" a
    ${If} $0 != ""
      FileClose $0
      Return
    ${EndIf}
    Sleep 100
    IntOp $1 $1 - 1
  ${LoopWhile} $1 > 0
FunctionEnd

Function ${un}CloseApp
  ${IfNot} ${FileExists} "$INSTDIR\${EXENAME}"
    Return
  ${EndIf}
  ; A virus scanner may hold the file for a moment, and the client that started
  ; an update is still shutting down.
  StrCpy $1 10
  ${If} $Update = 1
    StrCpy $1 100
  ${EndIf}
  Call ${un}WaitForExe
  ${If} $0 != ""
    Return
  ${EndIf}
  ${If} $Update <> 1
    MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "$(appRunning)" /SD IDOK IDOK close
    Abort "$(closeFailed)"
    close:
  ${EndIf}
  ; Restart Manager looks processes up by this very file, so a portable copy
  ; keeps running. It asks first and forces (1) what does not react.
  System::Call 'rstrtmgr::RmStartSession(*i .r2, i 0, w .r3)'
  System::Call 'rstrtmgr::RmRegisterResources(i r2, i 1, *w "$INSTDIR\${EXENAME}", i 0, p 0, i 0, p 0)'
  System::Call 'rstrtmgr::RmShutdown(i r2, i 1, p 0)'
  System::Call 'rstrtmgr::RmEndSession(i r2)'
  StrCpy $1 50
  Call ${un}WaitForExe
  ${If} $0 == ""
    Abort "$(closeFailed)"
  ${EndIf}
FunctionEnd
!macroend
!insertmacro CLOSE_APP ""
!insertmacro CLOSE_APP "un."

; An existing shortcut is left alone: a taskbar pin made from it carries the
; same application ID, and a new one would no longer match.
!macro SHORTCUT file
  ${If} $Update <> 1
    ${IfNot} ${FileExists} "${file}"
    ${OrIf} $PreviousFolder != $INSTDIR
      CreateShortcut "${file}" "$INSTDIR\${EXENAME}"
    ${EndIf}
  ${EndIf}
!macroend

Function DesktopShortcut
  !insertmacro SHORTCUT "$DESKTOP\${PRODUCT}.lnk"
FunctionEnd

Function .onInit
  !insertmacro INIT
FunctionEnd

Section "" Install
  SetOutPath $INSTDIR
  ReadRegStr $PreviousFolder HKCU "${FOLDER_KEY}" ""

  ; Clients before 1.2.2 did not record their version. Note the one being
  ; replaced, but keep a version whose release notes are still unread.
  ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "DisplayVersion"
  ${If} $0 != ""
  ${AndIf} ${FileExists} "$INSTDIR\${EXENAME}"
  ${AndIfNot} ${FileExists} "$APPDATA\${DATA}\desktop-version.txt"
    CreateDirectory "$APPDATA\${DATA}"
    FileOpen $1 "$APPDATA\${DATA}\desktop-version.txt" w
    FileWrite $1 $0
    FileClose $1
  ${EndIf}

  Call CloseApp
  File "/oname=${EXENAME}" "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${FOLDER_KEY}" "" $INSTDIR
  WriteRegStr HKCU "${UNINSTALL_KEY}" "MainBinaryName" "${EXENAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" '"$INSTDIR\${EXENAME}"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  SectionGetSize ${Install} $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0

  ; "Start with Windows" may name another copy or folder.
  ReadRegStr $0 HKCU "${RUN_KEY}" "${PRODUCT}"
  ${If} $0 != ""
    WriteRegStr HKCU "${RUN_KEY}" "${PRODUCT}" '"$INSTDIR\${EXENAME}" --autostart'
  ${EndIf}

  !insertmacro SHORTCUT "$SMPROGRAMS\${PRODUCT}.lnk"
  ${If} ${Silent}
    Call DesktopShortcut
  ${EndIf}
SectionEnd

Function .onInstSuccess
  ${If} ${Silent}
    ${GetOptions} $CMDLINE "/R" $0
    ${IfNot} ${Errors}
      ${GetOptions} $CMDLINE "/ARGS" $0
      Exec '"$INSTDIR\${EXENAME}" $0'
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro INIT
FunctionEnd

Section "un.${PRODUCT}"
  SectionIn RO
  Call un.CloseApp
  Delete "$INSTDIR\${EXENAME}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"

  ${If} $Update <> 1
    Delete "$SMPROGRAMS\${PRODUCT}.lnk"
    Delete "$DESKTOP\${PRODUCT}.lnk"
    DeleteRegValue HKCU "${RUN_KEY}" "${PRODUCT}"
    DeleteRegValue HKCU "${APPROVED_KEY}" "${PRODUCT}"
    DeleteRegKey HKCU "${FOLDER_KEY}"
    DeleteRegKey /ifempty HKCU "Software\${PUBLISHER}"
  ${EndIf}
SectionEnd

Section /o "un.$(deleteData)"
  ${If} $Update <> 1
    RMDir /r "$APPDATA\${DATA}"
    RMDir /r "$LOCALAPPDATA\${DATA}"
  ${EndIf}
SectionEnd
