# Authenticode-sign executables when a certificate is supplied.
# WINDOWS_CERT_PFX: base64-encoded .pfx file. WINDOWS_CERT_PASSWORD: its password.
param([Parameter(Mandatory = $true)][string[]]$Path)
$ErrorActionPreference = "Stop"
if (-not $env:WINDOWS_CERT_PFX) {
    Write-Output "No signing certificate configured; leaving files unsigned."
    return
}
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1
if (-not $signtool) { throw "signtool.exe was not found" }
$stamp = if ($env:WINDOWS_TIMESTAMP_URL) { $env:WINDOWS_TIMESTAMP_URL } else { "http://timestamp.digicert.com" }
$pfx = Join-Path ([IO.Path]::GetTempPath()) ("vtp-" + [guid]::NewGuid() + ".pfx")
try {
    [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERT_PFX))
    foreach ($file in $Path) {
        & $signtool.FullName sign /f $pfx /p $env:WINDOWS_CERT_PASSWORD /fd SHA256 /tr $stamp /td SHA256 /d "Voice Training Pro" $file
        if ($LASTEXITCODE -ne 0) { throw "Signing $file failed" }
        & $signtool.FullName verify /pa $file
        if ($LASTEXITCODE -ne 0) { throw "Signature check for $file failed" }
    }
} finally {
    Remove-Item -Force -ErrorAction SilentlyContinue $pfx
}
