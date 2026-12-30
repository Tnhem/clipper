; Clipper's installer. Build it with installer\build.ps1, which passes VERSION, EXE and OUT.
; Installs for the current user only, so it never asks for administrator rights.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "WinMessages.nsh"
!include "x64.nsh"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Clipper"
!define APP_KEY "Software\Classes\Applications\Clipper.exe"

Name "Clipper"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Clipper"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
BrandingText "Clipper ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Clipper"
VIAddVersionKey "FileDescription" "Clipper Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Open Clipper"
!define MUI_FINISHPAGE_RUN_FUNCTION OpenClipper
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Windows won't replace or delete a program while it's running.
!macro REQUIRE_CLOSED
  ${Do}
    ${IfNot} ${FileExists} "$INSTDIR\Clipper.exe"
      ${ExitDo}
    ${EndIf}
    ClearErrors
    FileOpen $0 "$INSTDIR\Clipper.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      ${ExitDo}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Clipper is open. Close it, then choose Retry." /SD IDCANCEL IDRETRY +3
      SetErrorLevel 2
      Quit
  ${Loop}
!macroend

Section "Clipper" SecClipper
  SectionIn RO
  !insertmacro REQUIRE_CLOSED
  SetOutPath "$INSTDIR"
  File "/oname=Clipper.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Clipper.lnk" "$INSTDIR\Clipper.exe"

  ; Settings > Apps
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Clipper"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Clipper.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0

  ; Offer Clipper under "Open with" for videos, without taking over as the default.
  WriteRegStr HKCU "${APP_KEY}" "FriendlyAppName" "Clipper"
  WriteRegStr HKCU "${APP_KEY}\shell\open\command" "" '"$INSTDIR\Clipper.exe" "%1"'
  !macro SUPPORT EXTENSION
    WriteRegStr HKCU "${APP_KEY}\SupportedTypes" "${EXTENSION}" ""
  !macroend
  !insertmacro SUPPORT ".mp4"
  !insertmacro SUPPORT ".mov"
  !insertmacro SUPPORT ".mkv"
  !insertmacro SUPPORT ".avi"
  !insertmacro SUPPORT ".webm"
  !insertmacro SUPPORT ".m4v"
  !insertmacro SUPPORT ".wmv"
  !insertmacro SUPPORT ".flv"
  !insertmacro SUPPORT ".ts"
SectionEnd

Section /o "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\Clipper.lnk" "$INSTDIR\Clipper.exe"
SectionEnd

Section "FFmpeg, which Clipper needs (downloads with winget)" SecFfmpeg
  DetailPrint "Installing FFmpeg. This can take a few minutes."
  nsExec::ExecToLog '"$LOCALAPPDATA\Microsoft\WindowsApps\winget.exe" install --id Gyan.FFmpeg --exact --source winget --silent --accept-source-agreements --accept-package-agreements'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONINFORMATION "FFmpeg couldn't be installed automatically. To do it yourself, open a terminal and run:$\r$\n$\r$\nwinget install Gyan.FFmpeg" /SD IDOK
  ${EndIf}
  ; Let programs started from now on find it.
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
SectionEnd

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Clipper needs 64-bit Windows." /SD IDOK
    Abort
  ${EndIf}
  ; Leave FFmpeg alone if it's already there.
  nsExec::Exec 'cmd /c where ffmpeg && where ffprobe'
  Pop $0
  ${If} $0 == 0
    SectionSetFlags ${SecFfmpeg} 0
    SectionSetText ${SecFfmpeg} ""
  ${EndIf}
FunctionEnd

Function OpenClipper
  ; Through Explorer, whose PATH already includes a freshly installed FFmpeg.
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\Clipper.exe"'
FunctionEnd

Section "Uninstall"
  !insertmacro REQUIRE_CLOSED
  Delete "$INSTDIR\Clipper.exe"
  Delete "$INSTDIR\Uninstall.exe"
  ; Only removes the folder if nothing else is in it.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Clipper.lnk"
  Delete "$DESKTOP\Clipper.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"
SectionEnd
