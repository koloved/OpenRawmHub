# Creates or reuses a local self-signed code-signing certificate for development
# and signs OpenRawmHub binaries so Windows Explorer stops prompting with
# "Open File - Security Warning" for local builds.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File packaging/windows/sign-local-dev.ps1

param(
    [string]$Subject = 'CN=OpenRawmHub Local Dev',
    [string[]]$Targets = @()
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

$signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $signtool) {
    $signtool = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe' -ErrorAction SilentlyContinue |
        Sort-Object FullName |
        Select-Object -Last 1 -ExpandProperty FullName
}
if (-not $signtool) {
    throw 'signtool.exe not found in PATH or Windows Kits 10.'
}

$now = Get-Date
$cert = Get-ChildItem 'Cert:\CurrentUser\My' |
    Where-Object { $_.Subject -eq $Subject -and $_.HasPrivateKey -and $_.NotAfter -gt $now } |
    Sort-Object NotAfter -Descending |
    Select-Object -First 1

if (-not $cert) {
    Write-Output "Creating self-signed code signing certificate '$Subject'..."
    $cert = New-SelfSignedCertificate `
        -Type CodeSigningCert `
        -Subject $Subject `
        -CertStoreLocation 'Cert:\CurrentUser\My' `
        -HashAlgorithm 'SHA256' `
        -NotAfter $now.AddYears(5)
}

$trusted = Get-ChildItem 'Cert:\CurrentUser\Root' |
    Where-Object { $_.Thumbprint -eq $cert.Thumbprint } |
    Select-Object -First 1

if (-not $trusted) {
    $cerPath = Join-Path $env:TEMP 'openrawmhub-local-dev.cer'
    Export-Certificate -Cert $cert -FilePath $cerPath -Force | Out-Null
    Write-Output 'Adding certificate to CurrentUser\Root (confirm the Windows prompt once)...'
    Import-Certificate -FilePath $cerPath -CertStoreLocation 'Cert:\CurrentUser\Root' | Out-Null
    Remove-Item $cerPath -Force -ErrorAction SilentlyContinue
}

if ($Targets.Count -eq 0) {
    $candidates = @(
        (Join-Path $root 'target\release\openrawmhub.exe'),
        (Join-Path $root 'target\debug\openrawmhub.exe'),
        (Join-Path $root 'dist\openrawmhub.exe')
    )
    $Targets = @($candidates | Where-Object { Test-Path $_ })
}

if ($Targets.Count -eq 0) {
    throw 'No openrawmhub.exe found to sign. Build first with cargo build --release -p rawm-app.'
}

foreach ($exe in $Targets) {
    Write-Output "Signing $exe ..."
    & $signtool sign /fd SHA256 /sha1 $cert.Thumbprint /d 'OpenRawmHub' $exe
    if ($LASTEXITCODE -ne 0) {
        throw "signtool failed for $exe with exit code $LASTEXITCODE"
    }
    $sig = Get-AuthenticodeSignature $exe
    Write-Output ("  Status: {0} ({1})" -f $sig.Status, $sig.SignerCertificate.Subject)
}
