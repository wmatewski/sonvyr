Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!ifndef VERSION
  !define VERSION "0.1.0"
!endif
Name "Sonvyr"
OutFile "${__FILEDIR__}\..\target\Sonvyr-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Sonvyr"
InstallDirRegKey HKCU "Software\Sonvyr" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\sonvyr.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Sonvyr"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${__FILEDIR__}\..\target\release\sonvyr.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Sonvyr" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "DisplayName" "Sonvyr"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "Publisher" "Sonvyr contributors"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "DisplayIcon" "$INSTDIR\sonvyr.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr" "NoRepair" 1
  CreateDirectory "$SMPROGRAMS\Sonvyr"
  CreateShortcut "$SMPROGRAMS\Sonvyr\Sonvyr.lnk" "$INSTDIR\sonvyr.exe"
  CreateShortcut "$SMPROGRAMS\Sonvyr\Uninstall Sonvyr.lnk" "$INSTDIR\Uninstall.exe"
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
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sonvyr"
  DeleteRegKey HKCU "Software\Sonvyr"
SectionEnd
