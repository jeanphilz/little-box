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

; `/STORE=package!App`: this copy leaves for the one of the Microsoft Store, already
; installed (see `src/moving.rs`), and opens it.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ClearErrors
    ${GetOptions} $CMDLINE "/STORE=" $R9
    ${IfNot} ${Errors}
      Exec '"$WINDIR\explorer.exe" "shell:AppsFolder\$R9"'
    ${EndIf}
  ${EndIf}
!macroend
