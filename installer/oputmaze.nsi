; oputmaze installer (NSIS). Dibangun oleh GitHub Actions:
;   makensis /DVERSION=0.1.0 /DSRC=..\dist\oputmaze /DOUT=..\dist\setup.exe oputmaze.nsi
Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef SRC
  !define SRC "..\dist\oputmaze"
!endif
!ifndef OUT
  !define OUT "oputmaze-setup.exe"
!endif

Name "oputmaze ${VERSION}"
OutFile "${OUT}"
; Dipasang per pengguna, tanpa hak admin
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\oputmaze"
InstallDirRegKey HKCU "Software\oputmaze" "InstallDir"
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\brand\oputmaze.ico"
!define MUI_UNICON "..\assets\brand\oputmaze.ico"
!insertmacro MUI_PAGE_LICENSE "${SRC}\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\oputmaze.exe"
!define MUI_FINISHPAGE_SHOWREADME "$INSTDIR\README.md"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Indonesian"
!insertmacro MUI_LANGUAGE "English"

Section "oputmaze" SecMain
  SetOutPath "$INSTDIR"
  File /r "${SRC}\*.*"
  WriteRegStr HKCU "Software\oputmaze" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$SMPROGRAMS\oputmaze"
  CreateShortcut "$SMPROGRAMS\oputmaze\oputmaze.lnk" "$INSTDIR\oputmaze.exe"
  CreateShortcut "$SMPROGRAMS\oputmaze\Pasang kebutuhan (Python, ffmpeg, Claude Code).lnk" "powershell.exe" '-NoExit -ExecutionPolicy Bypass -File "$INSTDIR\scripts\setup-windows.ps1"'
  CreateShortcut "$SMPROGRAMS\oputmaze\Uninstall oputmaze.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\oputmaze.lnk" "$INSTDIR\oputmaze.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\oputmaze" "DisplayName" "oputmaze"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\oputmaze" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\oputmaze" "Publisher" "oputmaze contributors"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\oputmaze" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\oputmaze" "DisplayIcon" "$INSTDIR\oputmaze.exe"
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\oputmaze.lnk"
  RMDir /r "$SMPROGRAMS\oputmaze"
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\oputmaze"
  DeleteRegKey HKCU "Software\oputmaze"
SectionEnd
