; Fusion Launcher NSIS installer hooks.
;
; The libtorrent torrent sidecar (fusion-torrent.exe) is a PyInstaller binary
; that dynamically links the Microsoft Visual C++ runtime. On a clean Windows
; without the VC++ 2015-2022 x64 redistributable, `import libtorrent` fails with
; an ImportError ("DLL load failed") and every download dies with
; "Torrent sidecar exited unexpectedly (code 1)".
;
; This hook installs the redistributable once, silently, when it is missing.
; The installer is bundled as a resource (tauri.sidecar.conf.json ->
; bundle.resources) at $INSTDIR\redist\vc_redist.x64.exe and removed afterwards.
;
; NOTE: vc_redist.x64.exe requires elevation. With a currentUser (non-elevated)
; install this triggers a UAC prompt; if the user declines or has no admin
; rights the runtime stays missing and P2P downloads will not work. Direct HTTP
; downloads and the rest of the app are unaffected.

!macro NSIS_HOOK_POSTINSTALL
  Push $0
  Push $1

  ; The x64 runtime registers in the 64-bit registry view; a 32-bit NSIS
  ; installer must switch views explicitly or it reads WOW6432Node and misses it.
  SetRegView 64
  ReadRegDWORD $1 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  SetRegView 32

  StrCmp $1 "1" fl_vcredist_done 0
    IfFileExists "$INSTDIR\redist\vc_redist.x64.exe" 0 fl_vcredist_done
      DetailPrint "Installing Microsoft Visual C++ Redistributable (required for downloads)..."
      ExecWait '"$INSTDIR\redist\vc_redist.x64.exe" /install /quiet /norestart' $0
      DetailPrint "Visual C++ Redistributable installer returned $0."
  fl_vcredist_done:

  ; The redistributable is only needed during install; do not leave it behind.
  Delete "$INSTDIR\redist\vc_redist.x64.exe"
  RMDir "$INSTDIR\redist"

  ; Make the first protocol activation possible before the app has ever run.
  ; Open the merged HKCR key read-only without following a registry link.
  ; Only ERROR_FILE_NOT_FOUND authorizes writing a new handler into HKCU.
  StrCpy $0 -1
  System::Call 'advapi32::RegOpenKeyExW(p -2147483648, w "fusion", i 8, i 1, *p .r1) i .r0'
  StrCmp $0 0 0 fl_protocol_check_absent
    System::Call 'advapi32::RegCloseKey(p r1)'
    Goto fl_protocol_done
  fl_protocol_check_absent:
  StrCmp $0 2 fl_protocol_register
    DetailPrint "Skipping fusion:// registration: registry lookup returned $0."
    Goto fl_protocol_done
  fl_protocol_register:
    WriteRegStr HKCU "Software\Classes\fusion" "" "URL:Fusion Protocol"
    WriteRegStr HKCU "Software\Classes\fusion" "URL Protocol" ""
    WriteRegStr HKCU "Software\Classes\fusion\shell\open\command" "" '$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\"'
    WriteRegStr HKCU "Software\Classes\fusion" "FusionLauncher.NsisOwner" "$INSTDIR\${MAINBINARYNAME}.exe"
  fl_protocol_done:

  Pop $1
  Pop $0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Push $0
  ReadRegStr $0 HKCU "Software\Classes\fusion" "FusionLauncher.NsisOwner"
  StrCmp $0 "$INSTDIR\${MAINBINARYNAME}.exe" 0 fl_deep_link_done
  ReadRegStr $0 HKCU "Software\Classes\fusion\shell\open\command" ""
  ; Remove only matching values written by this installer, never a subtree.
  StrCmp $0 '$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\"' 0 fl_deep_link_done
    DeleteRegValue HKCU "Software\Classes\fusion\shell\open\command" ""
    DeleteRegValue HKCU "Software\Classes\fusion" "FusionLauncher.NsisOwner"
    ClearErrors
    ReadRegStr $0 HKCU "Software\Classes\fusion" "URL Protocol"
    IfErrors fl_protocol_label
    StrCmpS $0 "" 0 fl_protocol_label
      DeleteRegValue HKCU "Software\Classes\fusion" "URL Protocol"
  fl_protocol_label:
    ReadRegStr $0 HKCU "Software\Classes\fusion" ""
    StrCmpS $0 "URL:Fusion Protocol" 0 fl_protocol_prune
      DeleteRegValue HKCU "Software\Classes\fusion" ""
  fl_protocol_prune:
    DeleteRegKey /ifempty HKCU "Software\Classes\fusion\shell\open\command"
    DeleteRegKey /ifempty HKCU "Software\Classes\fusion\shell\open"
    DeleteRegKey /ifempty HKCU "Software\Classes\fusion\shell"
    DeleteRegKey /ifempty HKCU "Software\Classes\fusion"
  fl_deep_link_done:
  Pop $0
!macroend
