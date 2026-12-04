; Additions to the Tauri uninstaller.

; Before uninstalling (not during an update): restore the Windows settings that
; little-box has changed.
!macro NSIS_HOOK_PREUNINSTALL
  ; Leave nothing paused, including during an update.
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --resume-paused'
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --restore-windows-settings'
  ${EndIf}
!macroend
