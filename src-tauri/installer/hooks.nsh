; Netfie Web Panel — NSIS Installer Hooks
; Checks Visual C++ 2015-2022 Redistributable (x64) on install and prompts
; whether to keep C:\Netfie\www, databases, and backups on uninstall.

!macro NSIS_HOOK_POSTINSTALL
  ; Verify VC++ 2015-2022 x64 runtime (needed by PHP and MariaDB)
  ReadRegDWORD $0 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ${If} $0 != 1
    MessageBox MB_ICONINFORMATION|MB_OK "Visual C++ 2015-2022 Redistributable (x64) was not detected.$\n$\nPHP FastCGI and MariaDB require it. You can install it from Microsoft's official site if services fail to start."
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Default is YES (keep user data safe)
  MessageBox MB_ICONQUESTION|MB_YESNO|MB_DEFBUTTON1 "Do you want to KEEP your local sites (C:\Netfie\www), databases, and backups?$\n$\nChoose YES to keep all your data (recommended).$\nChoose NO to permanently delete C:\Netfie." IDYES keep_data IDNO remove_data
  remove_data:
    RMDir /r "C:\Netfie"
  keep_data:
!macroend
