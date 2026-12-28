Unicode true
RequestExecutionLevel user
!include "x64.nsh"
!include "LogicLib.nsh"
Name "AgentWebCam 0.2.0-alpha.2"
OutFile "AgentWebCamSetup-v0.2.0-alpha.2-win-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\AgentWebCam\0.2.0-alpha.2"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\AgentWebCam-0.2.0-alpha.2"
SetCompressor /SOLID lzma
SetCompressorDictSize 8
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Function .onInit
  ${IfNot} ${RunningX64}
    SetErrorLevel 50
    Abort
  ${EndIf}
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\AgentWebCam\0.2.0-alpha.2"
  IfFileExists "$INSTDIR\*.*" 0 +4
  MessageBox MB_OK "This version already exists. Remove it before installing again." /SD IDOK
  SetErrorLevel 1638
  Abort
FunctionEnd
Section
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "payload\agentwebcam.exe"
  File "payload\ffmpeg.exe"
  File "payload\ffprobe.exe"
  File "payload\LICENSE.txt"
  File "payload\NOTICE.txt"
  File "payload\README.md"
  File "payload\COMPONENTS.txt"
  File "payload\THIRD-PARTY.txt"
  File "Test-Camera.ps1"
  SetOutPath "$INSTDIR\software"
  File "payload\agentwebcam.exe"
  File "payload\d3d10warp.dll"
  File "payload\dxil.dll"
  File "payload\libEGL.dll"
  File "payload\libGLESv2.dll"
  File "payload\opengl32.dll"
  File "payload\libgallium_wgl.dll"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\AgentWebCam Alpha 2"
  SetOutPath "$DOCUMENTS"
  CreateShortCut "$SMPROGRAMS\AgentWebCam Alpha 2\AgentWebCam.lnk" "$INSTDIR\agentwebcam.exe" "gui"
  CreateShortCut "$SMPROGRAMS\AgentWebCam Alpha 2\Software graphics.lnk" "$INSTDIR\software\agentwebcam.exe" "gui"
  CreateShortCut "$SMPROGRAMS\AgentWebCam Alpha 2\Camera-free demo.lnk" "$INSTDIR\software\agentwebcam.exe" "gui --demo"
  WriteRegStr HKCU "${KEY}" "DisplayName" "AgentWebCam 0.2.0-alpha.2"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "0.2.0-alpha.2"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
SectionEnd
Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\AgentWebCam Alpha 2\AgentWebCam.lnk"
  Delete "$SMPROGRAMS\AgentWebCam Alpha 2\Software graphics.lnk"
  Delete "$SMPROGRAMS\AgentWebCam Alpha 2\Camera-free demo.lnk"
  RMDir "$SMPROGRAMS\AgentWebCam Alpha 2"
  Delete "$INSTDIR\software\agentwebcam.exe"
  Delete "$INSTDIR\software\d3d10warp.dll"
  Delete "$INSTDIR\software\dxil.dll"
  Delete "$INSTDIR\software\libEGL.dll"
  Delete "$INSTDIR\software\libGLESv2.dll"
  Delete "$INSTDIR\software\opengl32.dll"
  Delete "$INSTDIR\software\libgallium_wgl.dll"
  RMDir "$INSTDIR\software"
  Delete "$INSTDIR\agentwebcam.exe"
  Delete "$INSTDIR\ffmpeg.exe"
  Delete "$INSTDIR\ffprobe.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\COMPONENTS.txt"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\Test-Camera.ps1"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
