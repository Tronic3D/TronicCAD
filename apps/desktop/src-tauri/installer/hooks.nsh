; After an update Windows keeps showing the old program icon on an existing
; desktop shortcut, because Explorer caches icons by path. The shortcut is
; written again with the icon named explicitly, and the icon cache is told
; to refresh. A shortcut the user removed is not created here.
!macro NSIS_HOOK_POSTINSTALL
  ${If} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
    CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe" "" "$INSTDIR\${MAINBINARYNAME}.exe" 0
    !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
  ; SHCNE_ASSOCCHANGED with SHCNF_FLUSH: Explorer drops its cached icons.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
  nsExec::Exec '"$SYSDIR\ie4uinit.exe" -show'
  Pop $0
!macroend

; The update system keeps the previous program and leaves these beside the installed one.
; The installer does not know them, so without this they would stay behind.
!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\troniccad.previous"
  Delete "$INSTDIR\troniccad.incoming"
  Delete "$INSTDIR\troniccad.holding"
  Delete "$INSTDIR\troniccad.failed"
  RMDir "$INSTDIR"
!macroend
