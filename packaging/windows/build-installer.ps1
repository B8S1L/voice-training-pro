# Build the Windows installer with NSIS 3.
# Usage: packaging/windows/build-installer.ps1 [-Exe target/release/voice-training-pro.exe] [-OutDir dist]
param(
    [string]$Exe = "target/release/voice-training-pro.exe",
    [string]$OutDir = "dist"
)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$exePath = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$out = Join-Path (Resolve-Path $OutDir).Path "voice-training-pro-$version-x86_64-windows-setup.exe"

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $makensis = Join-Path ${env:ProgramFiles(x86)} "NSIS\makensis.exe"
    if (-not (Test-Path $makensis)) {
        choco install nsis -y --no-progress | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "Could not install NSIS" }
    }
}
& $makensis /V2 "/DVERSION=$version" "/DEXE=$exePath" "/DOUTFILE=$out" "/DROOT=$root" (Join-Path $PSScriptRoot "installer.nsi")
if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit code $LASTEXITCODE" }
Write-Output $out
