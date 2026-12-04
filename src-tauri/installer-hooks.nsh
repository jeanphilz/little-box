; Ajouts au désinstallateur de Tauri.

; Avant de désinstaller (pas pendant une mise à jour) : remettre les réglages
; Windows que little-box a modifiés.
!macro NSIS_HOOK_PREUNINSTALL
  ; Ne rien laisser en pause, y compris pendant une mise à jour.
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --resume-paused'
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --restore-windows-settings'
  ${EndIf}
!macroend
