[CmdletBinding()]
param(
    [string]$PythonCommand = "py",
    [switch]$SkipTests
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if (-not $IsWindows) {
    throw "AgentWebCam Windows release artifacts must be built on a local Windows host."
}

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$BuildRoot = Join-Path $RepoRoot ".build\package-foundry"
$VenvRoot = Join-Path $BuildRoot "venv"
$PyInstallerWork = Join-Path $BuildRoot "pyinstaller"
$SpecRoot = Join-Path $BuildRoot "spec"
$PortableStage = Join-Path $BuildRoot "portable"
$ArtifactRoot = Join-Path $RepoRoot "artifacts"
$EntryPoint = Join-Path $PSScriptRoot "agentwebcam_entry.py"

function Invoke-Checked {
    param(
        [Parameter(Mandatory)]
        [string]$FilePath,

        [Parameter(ValueFromRemainingArguments)]
        [string[]]$ArgumentList
    )

    & $FilePath @ArgumentList
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed with exit code $LASTEXITCODE: $FilePath $($ArgumentList -join ' ')"
    }
}

function Write-Sha256File {
    param([Parameter(Mandatory)][string]$Path)

    $item = Get-Item -LiteralPath $Path
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $item.FullName).Hash.ToLowerInvariant()
    $checksumPath = "$($item.FullName).sha256"
    Set-Content -LiteralPath $checksumPath -Value "$hash  $($item.Name)" -Encoding ascii -NoNewline
    return $checksumPath
}

$pythonPrefixArgs = @()
if ($PythonCommand -eq "py") {
    $pythonPrefixArgs = @("-3")
}

Push-Location $RepoRoot
try {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $BuildRoot, $ArtifactRoot
    New-Item -ItemType Directory -Force $BuildRoot, $PyInstallerWork, $SpecRoot, $PortableStage, $ArtifactRoot | Out-Null

    Invoke-Checked $PythonCommand @pythonPrefixArgs "-m" "venv" $VenvRoot
    $VenvPython = Join-Path $VenvRoot "Scripts\python.exe"

    Invoke-Checked $VenvPython "-m" "pip" "install" "--upgrade" "pip"
    Invoke-Checked $VenvPython "-m" "pip" "install" "-e" ".[build,test]"

    if (-not $SkipTests) {
        Invoke-Checked $VenvPython "-m" "pytest" "-q"
    }

    $version = (& $VenvPython -c "import tomllib, pathlib; print(tomllib.loads(pathlib.Path('pyproject.toml').read_text(encoding='utf-8'))['project']['version'])").Trim()
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($version)) {
        throw "Unable to read the project version from pyproject.toml."
    }

    $pythonBits = (& $VenvPython -c "import struct; print(struct.calcsize('P') * 8)").Trim()
    if ($LASTEXITCODE -ne 0 -or $pythonBits -ne "64") {
        throw "Use a 64-bit Python interpreter to create the win-x64 artifacts."
    }

    $exeName = "AgentWebCam-v$version-win-x64.exe"
    $exePath = Join-Path $ArtifactRoot $exeName

    $pyInstallerArgs = @(
        "-m", "PyInstaller",
        "--noconfirm",
        "--clean",
        "--onefile",
        "--console",
        "--name", [IO.Path]::GetFileNameWithoutExtension($exeName),
        "--distpath", $ArtifactRoot,
        "--workpath", $PyInstallerWork,
        "--specpath", $SpecRoot,
        "--hidden-import", "agentwebcam.gui",
        "--hidden-import", "pygrabber.dshow_graph",
        "--collect-all", "PySide6",
        "--collect-all", "pygrabber",
        "--collect-all", "moviepy",
        "--collect-all", "sounddevice",
        "--collect-all", "soundfile",
        "--collect-all", "imageio_ffmpeg",
        "--collect-submodules", "comtypes",
        $EntryPoint
    )
    Invoke-Checked $VenvPython @pyInstallerArgs

    if (-not (Test-Path -LiteralPath $exePath)) {
        throw "PyInstaller did not produce the expected executable: $exePath"
    }

    Invoke-Checked $exePath "--help"

    $portableName = "AgentWebCamPortable-v$version-win-x64"
    $portableDir = Join-Path $PortableStage $portableName
    $portableZip = Join-Path $ArtifactRoot "$portableName.zip"
    New-Item -ItemType Directory -Force $portableDir | Out-Null
    Copy-Item -LiteralPath $exePath -Destination (Join-Path $portableDir "AgentWebCam.exe")
    Copy-Item -LiteralPath (Join-Path $RepoRoot "README.md") -Destination $portableDir
    Copy-Item -LiteralPath (Join-Path $RepoRoot "docs\windows-package-foundry.md") -Destination (Join-Path $portableDir "WINDOWS-PACKAGING.md")
    Compress-Archive -Path $portableDir -DestinationPath $portableZip -CompressionLevel Optimal

    $checksumPaths = @(
        Write-Sha256File -Path $exePath
        Write-Sha256File -Path $portableZip
    )

    Write-Host "Built AgentWebCam $version release artifacts:"
    Get-Item -LiteralPath $exePath, $portableZip, $checksumPaths | ForEach-Object {
        Write-Host "  $($_.FullName)"
    }
}
finally {
    Pop-Location
}
