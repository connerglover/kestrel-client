; The Windows installer. tools/pack.py builds it. It is for one user and needs no administrator.
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kestrel"

Name "Kestrel"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Kestrel"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
BrandingText "Kestrel ${VERSION}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\kestrel-launcher.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Kestrel"
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Your profiles, worlds and settings stay in $LOCALAPPDATA\Kestrel. Delete that folder yourself if you don't want them any more."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Only what Kestrel's packages bring. The folder may hold other things.
!macro Clear
  ; The program can't be deleted while it runs, so try it first.
  retry:
  ClearErrors
  Delete "$INSTDIR\kestrel-launcher.exe"
  IfErrors 0 free
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Close Kestrel and Minecraft, then try again." /SD IDCANCEL IDRETRY retry
  SetErrorLevel 2
  Abort "Kestrel is still open. Nothing was changed."
  free:
  RMDir /r "$INSTDIR\addon"
  RMDir /r "$INSTDIR\licenses"
  RMDir /r "$INSTDIR\before"
  RMDir /r "$INSTDIR\next"
  Delete "$INSTDIR\update.json"
!macroend

Section "Kestrel"
  SectionIn RO
  !insertmacro Clear
  SetOutPath "$INSTDIR"
  File /r "${STAGE}/*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Kestrel.lnk" "$INSTDIR\kestrel-launcher.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Kestrel"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\kestrel-launcher.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd
Section /o "Shortcut on the desktop"
  CreateShortcut "$DESKTOP\Kestrel.lnk" "$INSTDIR\kestrel-launcher.exe"
SectionEnd

Section "Uninstall"
  !insertmacro Clear
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Kestrel.lnk"
  Delete "$DESKTOP\Kestrel.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
