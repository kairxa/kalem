; M10: the AI flavour's NSIS hooks (tauri.ai.conf.json > bundle.windows.nsis.installerHooks).
; kalem-mcp.exe runs on its own (an AI app starts it over stdio), so an update or an uninstall
; could find it running and fail to replace it. Tauri's own CheckIfAppIsRunning (Restart Manager,
; matched by PATH: only the copy in this install folder) closes it first; in passive mode (the
; updater's) it is force-closed, and the AI app reconnects (the release notes say so). Its labels
; are made unique from the line it is inserted at, so this doesn't clash with the template's call.

!macro NSIS_HOOK_PREINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\kalem-mcp.exe" "${PRODUCTNAME}"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\kalem-mcp.exe" "${PRODUCTNAME}"
!macroend
