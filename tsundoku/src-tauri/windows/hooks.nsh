; Tsundoku's own steps in its per-user installer, which Tauri's NSIS template calls (bundle > windows > nsis >
; installerHooks in tauri.conf.json).

!macro NSIS_HOOK_PREUNINSTALL
  ; Before its files go: what this copy registered for magnet links, .torrent files (Settings > Torrents) and Windows
  ; notifications goes too, so Windows never opens them or keeps a notification icon for a program that's gone. The exe
  ; removes only what names itself, and starts nothing. An update keeps it: the new version starts at once and
  ; registers again anyway.
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --remove-handlers'
    ; Then the bandwidth service, if Exact Bandwidth was turned on: Windows asks for permission, and declining leaves it.
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --remove-bandwidth-service'
  ${EndIf}
!macroend
