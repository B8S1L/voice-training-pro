# Silently install and uninstall, checking that both work.
param([Parameter(Mandatory = $true)][string]$Installer)
$ErrorActionPreference = "Stop"
$installerPath = (Resolve-Path $Installer).Path
$dir = Join-Path ([IO.Path]::GetTempPath()) "vtp-install-test"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VoiceTrainingPro"
$p = Start-Process -FilePath $installerPath -ArgumentList "/S", "/D=$dir" -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "Install failed with exit code $($p.ExitCode)" }
foreach ($f in "voice-training-pro.exe", "uninstall.exe", "LICENSE.txt", "CHANGELOG.md", "docs\GUIDE.md", "docs\images\pitch.jpg") {
    if (-not (Test-Path (Join-Path $dir $f))) { throw "$f was not installed" }
}
if (-not (Test-Path $key)) { throw "Uninstall entry is missing" }
# The in-app updater can leave the previous program behind.
Set-Content -Path (Join-Path $dir "voice-training-pro.exe.old") -Value "old"
$p = Start-Process -FilePath (Join-Path $dir "uninstall.exe") -ArgumentList "/S", "_?=$dir" -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "Uninstall failed with exit code $($p.ExitCode)" }
if (Test-Path (Join-Path $dir "voice-training-pro.exe")) { throw "Executable was left behind" }
if (Test-Path (Join-Path $dir "voice-training-pro.exe.old")) { throw "Previous program was left behind" }
if (Test-Path (Join-Path $dir "docs")) { throw "Documentation was left behind" }
if (Test-Path $key) { throw "Uninstall entry was left behind" }
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $dir
Write-Output "Installer test passed."
