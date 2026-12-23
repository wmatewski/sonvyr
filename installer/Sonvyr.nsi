Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!ifndef VERSION
  !define VERSION "0.1.0"
!endif
Name "Sonvyr"
OutFile "..\target\Sonvyr-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Sonvyr"
InstallDirRegKey HKCU "Software\Sonvyr" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Icon "..\assets\sonvyr.ico"
UninstallIcon "..\assets\sonvyr.ico"
!define MUI_ICON "..\assets\sonvyr.ico"
!define MUI_UNICON "..\assets\sonvyr.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\sonvyr.exe"
!define MUI_FINISHPAGE_RUN_PARAMETERS "--setup-soloist"
!define MUI_FINISHPAGE_RUN_TEXT "Open Sonvyr to install and configure Spotify Soloist"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Sonvyr"
  SectionIn RO
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "..\target\release\sonvyr.exe"
  File "..\target\release\vcruntime140.dll"
  File "..\target\release\vcruntime140_1.dll"
  File "..\assets\sonvyr.ico"
  File "..\assets\Inter-LICENSE.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Sonvyr" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "DisplayName" "Sonvyr"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "Publisher" "Sonvyr contributors"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "DisplayIcon" "$INSTDIR\sonvyr.ico"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "NoRepair" 1
  CreateDirectory "$SMPROGRAMS\Sonvyr"
  CreateShortcut "$SMPROGRAMS\Sonvyr\Sonvyr.lnk" "$INSTDIR\sonvyr.exe"
  CreateShortcut "$SMPROGRAMS\Sonvyr\Uninstall Sonvyr.lnk" "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Spotify Soloist (download from Spotify)"
  DetailPrint "Downloading Spotify Soloist from Spotify..."
  ExecWait '"$INSTDIR\sonvyr.exe" --install-soloist' $R0
  ${If} $R0 != 0
    DetailPrint "Soloist download failed. Retry in Sonvyr Settings > Playback."
    IfSilent +2
    MessageBox MB_OK|MB_ICONINFORMATION "Sonvyr is installed. Soloist could not be downloaded. Retry from Settings > Playback when online."
  ${EndIf}
SectionEnd

Function .onInstSuccess
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\sonvyr.exe"'
  ${EndIf}
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\Sonvyr\Sonvyr.lnk"
  Delete "$SMPROGRAMS\Sonvyr\Uninstall Sonvyr.lnk"
  RMDir "$SMPROGRAMS\Sonvyr"
  Delete "$INSTDIR\sonvyr.exe"
  Delete "$INSTDIR\vcruntime140.dll"
  Delete "$INSTDIR\vcruntime140_1.dll"
  Delete "$INSTDIR\sonvyr.ico"
  Delete "$INSTDIR\Inter-LICENSE.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr"
  DeleteRegKey HKCU "Software\Sonvyr"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\Sonvyr.Desktop"
SectionEnd
