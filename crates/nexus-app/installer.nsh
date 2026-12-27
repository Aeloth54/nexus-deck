; The installer closes Nexus by force: with it closed, nothing else would give back the taskbar of
; Windows that the bar had hidden.
!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" give-back-taskbar'
!macroend

; An update goes through here too, and must leave the automatic start alone.
!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" give-back-taskbar'
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" forget-autostart'
  ${EndIf}
!macroend
