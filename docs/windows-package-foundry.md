# Windows release and Package Foundry integration

AgentWebCam Windows artifacts are built and published from a trusted local Windows workstation. GitHub Actions is not used to compile, package, or publish installers.

## Prerequisites

- Windows 10 or Windows 11 on x64
- PowerShell 7 (`pwsh`)
- Python 3.9 or newer through the Windows Python launcher (`py`), or another 64-bit Python command supplied with `-PythonCommand`
- GitHub CLI (`gh`) authenticated with permission to manage `SemperSupra/AgentWebCam` releases

The build creates an isolated virtual environment under `.build/package-foundry`, installs the project with its `build` and `test` optional dependencies, runs the test suite, and invokes PyInstaller locally.

## Build locally

```powershell
pwsh -NoProfile -File ./scripts/Build-Release.ps1
```

Use `-SkipTests` only after the same commit has already passed its tests. Use `-PythonCommand python` when the Python launcher is unavailable.

The clean build replaces `artifacts/` and produces:

- `AgentWebCam-v<version>-win-x64.exe`
- `AgentWebCam-v<version>-win-x64.exe.sha256`
- `AgentWebCamPortable-v<version>-win-x64.zip`
- `AgentWebCamPortable-v<version>-win-x64.zip.sha256`

The executable is a console application and includes the dependencies needed by both the CLI and the `agentwebcam gui` command. The portable ZIP contains the same executable as `AgentWebCam.exe` plus user documentation. It is not a PortableApps.com package.

## Verify checksums

Each `.sha256` file uses the common format:

```text
<lowercase-sha256>  <asset-file-name>
```

To verify an artifact manually:

```powershell
$asset = Get-Item ./artifacts/AgentWebCam-v0.1.0-win-x64.exe
$expected = ((Get-Content "$($asset.FullName).sha256" -Raw).Trim() -split '\s+')[0]
$actual = (Get-FileHash -Algorithm SHA256 $asset.FullName).Hash.ToLowerInvariant()
$expected -eq $actual
```

The release script repeats this validation before uploading anything.

## Create or update a GitHub Release

Build and publish the version-derived tag, such as `v0.1.0`:

```powershell
pwsh -NoProfile -File ./scripts/Publish-Release.ps1
```

Update the existing historical `v0.1` release instead:

```powershell
pwsh -NoProfile -File ./scripts/Publish-Release.ps1 -Tag v0.1
```

The script uses only local `gh release` commands. It creates the release when absent, edits its title or notes when present, verifies each checksum, and uploads every executable, ZIP, and matching `.sha256` sidecar with `--clobber`.

## Package Foundry deployment-point integration

`.package-foundry/package.json` is the source-repository contract for the control plane. It instructs Package Foundry to:

1. Resolve the latest GitHub Release from `SemperSupra/AgentWebCam`.
2. Match the x64 executable and portable ZIP by their versioned asset patterns.
3. Resolve each asset's checksum from its adjacent `.sha256` sidecar.
4. Generate deployment metadata for Scoop, Chocolatey, and local Winget repositories.
5. Avoid official Winget submission, Chocolatey Community publication, Scoop bucket publication, and PortableApps.com publication.

The public deployment point should consume generated manifests and package definitions from the control plane. It must not rebuild AgentWebCam or replace the checksums produced by the trusted local build.

## Release checklist

1. Confirm the working tree is clean and the intended version is set in `pyproject.toml`.
2. Run `Build-Release.ps1` on an x64 Windows host.
3. Confirm tests and the packaged `--help` smoke test pass.
4. Verify the artifact names and SHA256 sidecars in `artifacts/`.
5. Run `Publish-Release.ps1`, passing `-Tag` when updating a non-version-derived tag.
6. Confirm the GitHub Release exposes both installable assets and both checksum files.
7. Run the Package Foundry control-plane ingestion for the public deployment point.
