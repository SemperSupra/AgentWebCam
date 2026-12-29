# Alpha 3 requires local approval for each of the three operations. Deny unexpected requests.
# Use only on an approved local host with a non-sensitive changing test pattern.
[CmdletBinding()]
param([string]$CameraId,[string]$EvidenceDirectory)
$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot 'agentwebcam.exe'
if (!$CameraId) { & $exe list; exit $LASTEXITCODE }
if (!$EvidenceDirectory -or !(Test-Path -LiteralPath $EvidenceDirectory -PathType Container)) { throw 'Choose an existing private evidence directory.' }
$trial=[guid]::NewGuid().ToString('N')
$dir=New-Item -ItemType Directory -Path (Join-Path $EvidenceDirectory $trial)
$record=[ordered]@{trial=$trial;utc=[datetime]::UtcNow.ToString('o');binary=(Get-FileHash $exe).Hash;result='incomplete';physicalAcceptance='pending manual marker and disconnect checks'}
try {
  foreach ($n in 1,2) {
    $file=Join-Path $dir.FullName "$n.png"
    $r=& $exe snap --camera $CameraId --output $file | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or !$r.ok -or $r.data.synthetic -or $r.data.black -or $r.data.camera -cne $CameraId) {throw 'Snapshot check failed'}
    $record["frame$n"]=(Get-FileHash $file).Hash
    Start-Sleep -Milliseconds 500
  }
  if ($record.frame1 -eq $record.frame2) {throw 'Identical frames. Check the moving marker.'}
  $r=& $exe record --camera $CameraId --seconds 2 --output (Join-Path $dir.FullName 'trial.mp4') | ConvertFrom-Json
  if ($LASTEXITCODE -ne 0 -or !$r.ok -or $r.data.synthetic -or $r.data.frames -ne 20 -or $r.data.black) {throw 'Clip check failed'}
  $record.result='capture checks passed'
} finally {
  $record | ConvertTo-Json | Set-Content -Encoding UTF8 (Join-Path $dir.FullName 'receipt.json')
}
$record | ConvertTo-Json
