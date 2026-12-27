; Older clients did not record their running version. Save the installed
; version before NSIS overwrites DisplayVersion, never the version being
; installed. Preserve any unacknowledged history from a previous upgrade.
!macro NSIS_HOOK_PREINSTALL
  ${IfNot} ${FileExists} "$APPDATA\${BUNDLEID}\desktop-version.txt"
    ReadRegStr $R0 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $R0 != ""
    ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      CreateDirectory "$APPDATA\${BUNDLEID}"
      ClearErrors
      FileOpen $R1 "$APPDATA\${BUNDLEID}\desktop-version.txt" w
      ${IfNot} ${Errors}
        FileWrite $R1 "$R0"
        FileClose $R1
      ${EndIf}
    ${EndIf}
    ClearErrors
  ${EndIf}
!macroend
