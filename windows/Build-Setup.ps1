[CmdletBinding()]
param([Parameter(Mandatory)][string]$Application,[string]$Cache=$env:TEMP)
$ErrorActionPreference='Stop'
$Application=(Resolve-Path -LiteralPath $Application).Path
$hdr=[IO.File]::ReadAllBytes($Application)
if ($hdr.Length -lt 2 -or $hdr[0] -ne 0x4D -or $hdr[1] -ne 0x5A) {throw "Application is not a valid Windows PE executable: $Application"}
function Get-PinnedArchive($Url,$Sha) {
  $dest=Join-Path $Cache ($Sha+[IO.Path]::GetExtension($Url))
  if (!(Test-Path -LiteralPath $dest)) { Invoke-WebRequest -UseBasicParsing $Url -OutFile $dest }
  if ((Get-FileHash $dest -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Sha.ToLowerInvariant()) {throw "Digest mismatch for $Url"}
  return $dest
}
$media=Get-PinnedArchive 'https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-27-12-42/ffmpeg-n8.1.4-49-gaa9f7a5289-win64-lgpl-8.1.zip' 'ae34a86fcfe3f81ecbe611890fd3bcc77ce0f9cf2005dedac19d5d14fd8297b5'
$mesa=Get-PinnedArchive 'https://github.com/pal1000/mesa-dist-win/releases/download/26.0.3/mesa3d-26.0.3-release-msvc.7z' 'de1ec45c906164de2c046288a8969e83cf2d51d031dc8dfd1f9371bb31cd6755'
$stage=New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString('N')))
$p=New-Item -ItemType Directory -Path (Join-Path $stage.FullName 'payload')
Copy-Item $Application (Join-Path $p.FullName 'agentwebcam.exe')
Copy-Item "$PSScriptRoot\setup.nsi","$PSScriptRoot\Test-Camera.ps1" $stage.FullName
Copy-Item "$PSScriptRoot\COMPONENTS.txt","$PSScriptRoot\..\rust\NOTICE.txt","$PSScriptRoot\..\rust\README.md" $p.FullName
cargo tree --manifest-path "$PSScriptRoot\..\rust\Cargo.toml" --locked --edges normal --prefix none --format '{p} {l}' | Select-Object -Skip 1 | Set-Content -Encoding UTF8 (Join-Path $p.FullName 'THIRD-PARTY.txt')
if ($LASTEXITCODE) {throw 'Dependency list failed'}
7z e $media '-r' 'ffmpeg.exe' 'ffprobe.exe' 'LICENSE.txt' "-o$($p.FullName)" -y | Out-Null
if ($LASTEXITCODE) {throw 'Media extraction failed'}
7z e $mesa 'x64/d3d10warp.dll' 'x64/dxil.dll' 'x64/libEGL.dll' 'x64/libGLESv2.dll' 'x64/opengl32.dll' 'x64/libgallium_wgl.dll' "-o$($p.FullName)" -y | Out-Null
if ($LASTEXITCODE) {throw 'Graphics extraction failed'}
$compiler="${env:ProgramFiles(x86)}\NSIS\makensis.exe"
if (!(Test-Path $compiler)) {$compiler=(Get-Command makensis.exe).Source}
& $compiler /V2 (Join-Path $stage.FullName 'setup.nsi')
if ($LASTEXITCODE) {throw 'Setup build failed'}
$file=Get-Item "$($stage.FullName)\AgentWebCamSetup-*.exe"
$dest=Join-Path $PSScriptRoot $file.Name
Copy-Item $file.FullName $dest
((Get-FileHash $dest).Hash.ToLowerInvariant()+'  '+$file.Name) | Set-Content -Encoding ASCII "$dest.sha256"
Remove-Item -LiteralPath $stage.FullName -Recurse -Force
