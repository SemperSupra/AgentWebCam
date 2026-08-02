[CmdletBinding()]
param(
    [string]$Tag,
    [string]$Repository = "SemperSupra/AgentWebCam",
    [string]$Target = "main",
    [string]$Title,
    [string]$NotesFile,
    [switch]$SkipBuild,
    [switch]$SkipTests,
    [switch]$Draft,
    [switch]$Prerelease
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$ArtifactRoot = Join-Path $RepoRoot "artifacts"
$BuildScript = Join-Path $PSScriptRoot "Build-Release.ps1"

function Invoke-Gh {
    param([Parameter(ValueFromRemainingArguments)][string[]]$Arguments)

    & gh @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "gh command failed with exit code $LASTEXITCODE: gh $($Arguments -join ' ')"
    }
}

function Test-ChecksumSidecar {
    param([Parameter(Mandatory)][IO.FileInfo]$Asset)

    $sidecar = "$($Asset.FullName).sha256"
    if (-not (Test-Path -LiteralPath $sidecar)) {
        throw "Missing checksum sidecar for $($Asset.Name): $sidecar"
    }

    $expected = ((Get-Content -LiteralPath $sidecar -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $Asset.FullName).Hash.ToLowerInvariant()
    if ($expected -ne $actual) {
        throw "Checksum mismatch for $($Asset.Name). Expected $expected, calculated $actual."
    }
}

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    throw "GitHub CLI (gh) is required. Install it and run 'gh auth login' before publishing."
}
Invoke-Gh "auth" "status"

Push-Location $RepoRoot
try {
    if (-not $SkipBuild) {
        $buildArgs = @()
        if ($SkipTests) {
            $buildArgs += "-SkipTests"
        }
        & $BuildScript @buildArgs
        if ($LASTEXITCODE -ne 0) {
            throw "Local release build failed."
        }
    }

    if (-not (Test-Path -LiteralPath $ArtifactRoot)) {
        throw "Artifact directory does not exist: $ArtifactRoot"
    }

    $pyproject = Get-Content -LiteralPath (Join-Path $RepoRoot "pyproject.toml") -Raw
    if ($pyproject -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw "Unable to read the project version from pyproject.toml."
    }
    $version = $Matches[1]

    if ([string]::IsNullOrWhiteSpace($Tag)) {
        $Tag = "v$version"
    }
    if ([string]::IsNullOrWhiteSpace($Title)) {
        $Title = "AgentWebCam $Tag"
    }

    $assets = @(Get-ChildItem -LiteralPath $ArtifactRoot -File | Where-Object {
        $_.Extension -in @(".exe", ".zip")
    } | Sort-Object Name)
    if ($assets.Count -eq 0) {
        throw "No .exe or .zip release assets were found in $ArtifactRoot."
    }

    foreach ($asset in $assets) {
        Test-ChecksumSidecar -Asset $asset
    }

    $releaseExists = $true
    & gh release view $Tag --repo $Repository *> $null
    if ($LASTEXITCODE -ne 0) {
        $releaseExists = $false
    }

    if ($releaseExists) {
        $editArgs = @("release", "edit", $Tag, "--repo", $Repository, "--title", $Title)
        if (-not [string]::IsNullOrWhiteSpace($NotesFile)) {
            $editArgs += @("--notes-file", (Resolve-Path $NotesFile).Path)
        }
        Invoke-Gh @editArgs
    }
    else {
        $createArgs = @("release", "create", $Tag, "--repo", $Repository, "--target", $Target, "--title", $Title)
        if (-not [string]::IsNullOrWhiteSpace($NotesFile)) {
            $createArgs += @("--notes-file", (Resolve-Path $NotesFile).Path)
        }
        else {
            $createArgs += "--generate-notes"
        }
        if ($Draft) {
            $createArgs += "--draft"
        }
        if ($Prerelease) {
            $createArgs += "--prerelease"
        }
        Invoke-Gh @createArgs
    }

    $uploadPaths = @()
    foreach ($asset in $assets) {
        $uploadPaths += $asset.FullName
        $uploadPaths += "$($asset.FullName).sha256"
    }
    Invoke-Gh "release" "upload" $Tag "--repo" $Repository "--clobber" @uploadPaths

    Write-Host "Published $($assets.Count) installable assets and their SHA256 sidecars to $Repository release $Tag."
}
finally {
    Pop-Location
}
