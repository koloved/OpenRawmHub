# Builds OpenRawmHub in release mode, deploys the executable to a clean
# sibling `OpenRawmHub-run/` directory with Medium integrity level (avoiding
# sandboxed Low-IL inheritance on the workspace directory), and signs it with
# the local self-signed dev certificate.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File packaging/windows/build-local-run.ps1
#   powershell -ExecutionPolicy Bypass -File packaging/windows/build-local-run.ps1 -Launch

param(
    [string]$OutDir = '',
    [switch]$SkipBuild,
    [switch]$SkipSign,
    [switch]$Launch
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $OutDir) {
    $parent = Split-Path -Parent $root
    $leaf = Split-Path -Leaf $root
    $OutDir = Join-Path $parent "$leaf-run"
}

Push-Location $root
try {
    if (-not $SkipBuild) {
        cargo build --release -p rawm-app
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build failed with exit code $LASTEXITCODE"
        }
    }

    $srcExe = Join-Path $root 'target\release\openrawmhub.exe'
    if (-not (Test-Path $srcExe)) {
        throw "Built binary not found: $srcExe"
    }

    # Stop any running instance so copying over the destination exe succeeds.
    Get-Process openrawmhub -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 150

    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $destExe = Join-Path $OutDir 'openrawmhub.exe'
    Copy-Item $srcExe $destExe -Force

    # Ensure Medium Mandatory Integrity Level so Windows Explorer does not treat
    # the binary as Low-IL/untrusted and UIPI allows tray registration.
    & icacls.exe $destExe /setintegritylevel M | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "icacls /setintegritylevel M failed with exit code $LASTEXITCODE"
    }

    if (-not $SkipSign) {
        $signScript = Join-Path $PSScriptRoot 'sign-local-dev.ps1'
        & $signScript -Targets $destExe
        if ($LASTEXITCODE -ne 0) {
            throw "sign-local-dev.ps1 failed with exit code $LASTEXITCODE"
        }
    }

    Write-Output "Ready: $destExe"
    if ($Launch) {
        Start-Process -FilePath $destExe
    }
}
finally {
    Pop-Location
}
