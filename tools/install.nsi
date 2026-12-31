; The Windows installer. tools/pack.py builds it. It is for one user and needs no administrator.
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kestrel"

Name "Sparrow"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Kestrel"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
BrandingText "Sparrow ${VERSION}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\kestrel-launcher.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Sparrow"
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Your profiles, worlds and settings stay in $LOCALAPPDATA\Kestrel. Delete that folder yourself if you don't want them any more."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Only what Sparrow's packages bring. The folder may hold other things.
!macro Clear
  ; The program can't be deleted while it runs, so try it first.
  retry:
  ClearErrors
  Delete "$INSTDIR\kestrel-launcher.exe"
  IfErrors 0 free
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Close Sparrow and Minecraft, then try again." /SD IDCANCEL IDRETRY retry
  SetErrorLevel 2
  Abort "Sparrow is still open. Nothing was changed."
  free:
  RMDir /r "$INSTDIR\addon"
  RMDir /r "$INSTDIR\licenses"
  RMDir /r "$INSTDIR\before"
  RMDir /r "$INSTDIR\next"
  Delete "$INSTDIR\update.json"
!macroend

Section "Sparrow"
  SectionIn RO
  !insertmacro Clear
  SetOutPath "$INSTDIR"
  File /r "${FILES}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ; The name until 2026-12-30. The folders keep it, so that nothing gets lost.
  Delete "$SMPROGRAMS\Kestrel.lnk"
  IfFileExists "$DESKTOP\Kestrel.lnk" 0 +3
    Delete "$DESKTOP\Kestrel.lnk"
    CreateShortcut "$DESKTOP\Sparrow.lnk" "$INSTDIR\kestrel-launcher.exe"
  CreateShortcut "$SMPROGRAMS\Sparrow.lnk" "$INSTDIR\kestrel-launcher.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Sparrow"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\kestrel-launcher.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd
Section /o "Shortcut on the desktop"
  CreateShortcut "$DESKTOP\Sparrow.lnk" "$INSTDIR\kestrel-launcher.exe"
SectionEnd

Section "Uninstall"
  !insertmacro Clear
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Sparrow.lnk"
  Delete "$DESKTOP\Sparrow.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
