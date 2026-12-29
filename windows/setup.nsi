Unicode true
RequestExecutionLevel user
!include "x64.nsh"
!include "LogicLib.nsh"
Name "AgentWebCam 0.2.0-alpha.4"
OutFile "AgentWebCamSetup-v0.2.0-alpha.4-win-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\AgentWebCam\0.2.0-alpha.4"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\AgentWebCam-0.2.0-alpha.4"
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
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\AgentWebCam\0.2.0-alpha.4"
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam" "Value"
  ${If} $0 == "Deny"
    MessageBox MB_ICONEXCLAMATION|MB_YESNO "Windows policy currently disables camera access for apps. Install synthetic/diagnostic tools anyway?" /SD IDYES IDYES +2
    Abort
  ${EndIf}
  ReadRegStr $1 HKCU "Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam" "Value"
  ${If} $1 == "Deny"
    MessageBox MB_ICONEXCLAMATION|MB_YESNO "Your user privacy settings currently disable camera access. Install anyway?" /SD IDYES IDYES +2
    Abort
  ${EndIf}
  ReadRegStr $2 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone" "Value"
  ${If} $2 == "Deny"
    MessageBox MB_ICONEXCLAMATION|MB_OK "Windows policy disables microphone access. Audio recording options will remain unavailable." /SD IDOK
  ${EndIf}
  ReadRegStr $3 HKCU "Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone" "Value"
  ${If} $3 == "Deny"
    MessageBox MB_ICONEXCLAMATION|MB_OK "Your user privacy settings disable microphone access. Audio recording options will remain unavailable." /SD IDOK
  ${EndIf}
  IfFileExists "$INSTDIR\*.*" 0 +4
  MessageBox MB_OK "This version already exists. Remove it before installing again." /SD IDOK
  SetErrorLevel 1638
  Abort
FunctionEnd
Section
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "payload\agentwebcam.exe"
  File "payload\agentwebcam-gui.exe"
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
  File "payload\agentwebcam-gui.exe"
  File "payload\d3d10warp.dll"
  File "payload\dxil.dll"
  File "payload\libEGL.dll"
  File "payload\libGLESv2.dll"
  File "payload\opengl32.dll"
  File "payload\libgallium_wgl.dll"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\AgentWebCam Alpha 3"
  SetOutPath "$DOCUMENTS"
  CreateShortCut "$SMPROGRAMS\AgentWebCam Alpha 3\AgentWebCam.lnk" "$INSTDIR\agentwebcam-gui.exe" ""
  CreateShortCut "$SMPROGRAMS\AgentWebCam Alpha 3\Software graphics.lnk" "$INSTDIR\software\agentwebcam-gui.exe" ""
  CreateShortCut "$SMPROGRAMS\AgentWebCam Alpha 3\Camera-free demo.lnk" "$INSTDIR\software\agentwebcam-gui.exe" "--demo"
  WriteRegStr HKCU "${KEY}" "DisplayName" "AgentWebCam 0.2.0-alpha.4"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "0.2.0-alpha.4"
  WriteRegStr HKCU "${KEY}" "Publisher" "SemperSupra"
  WriteRegStr HKCU "${KEY}" "URLInfoAbout" "https://github.com/SemperSupra/AgentWebCam"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd
Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\AgentWebCam Alpha 3\AgentWebCam.lnk"
  Delete "$SMPROGRAMS\AgentWebCam Alpha 3\Software graphics.lnk"
  Delete "$SMPROGRAMS\AgentWebCam Alpha 3\Camera-free demo.lnk"
  RMDir "$SMPROGRAMS\AgentWebCam Alpha 3"
  Delete "$INSTDIR\software\agentwebcam.exe"
  Delete "$INSTDIR\software\agentwebcam-gui.exe"
  Delete "$INSTDIR\software\d3d10warp.dll"
  Delete "$INSTDIR\software\dxil.dll"
  Delete "$INSTDIR\software\libEGL.dll"
  Delete "$INSTDIR\software\libGLESv2.dll"
  Delete "$INSTDIR\software\opengl32.dll"
  Delete "$INSTDIR\software\libgallium_wgl.dll"
  RMDir "$INSTDIR\software"
  Delete "$INSTDIR\agentwebcam.exe"
  Delete "$INSTDIR\agentwebcam-gui.exe"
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
