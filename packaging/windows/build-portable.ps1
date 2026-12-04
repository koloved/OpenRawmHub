# Builds the portable Windows binary.
#
# Usage:
#   pwsh -File packaging/windows/build-portable.ps1
#
# The output is a single self-contained executable in dist/.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
try {
    cargo build --release -p rawm-app
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    Copy-Item (Join-Path $root 'target\release\openrawmhub.exe') $dist -Force
    Copy-Item (Join-Path $root 'LICENSE') $dist -Force
    Copy-Item (Join-Path $root 'README.md') $dist -Force

    $size = (Get-Item (Join-Path $dist 'openrawmhub.exe')).Length
    Write-Output ("portable build: {0:N0} bytes" -f $size)
}
finally {
    Pop-Location
}

