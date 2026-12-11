# Builds the portable Windows bundle by running scripts/package-windows.sh
# inside the MSYS2 UCRT64 shell. Usage from the repo root in PowerShell:
#   .\scripts\package-windows.ps1                 (MSYS2 at C:\msys64)
#   .\scripts\package-windows.ps1 -Msys2Root D:\msys64
# First run `cargo build --release` in the MSYS2 UCRT64 shell (as in CI).
# SPDX-License-Identifier: GPL-3.0-or-later
[CmdletBinding()]
param([string]$Msys2Root = '')

$ErrorActionPreference = 'Stop'
$candidates = @()
if ($Msys2Root) { $candidates += $Msys2Root }
if ($env:MSYS2_ROOT) { $candidates += $env:MSYS2_ROOT }
if ($env:MSYS2_LOCATION) { $candidates += $env:MSYS2_LOCATION }
$candidates += @('C:\msys64', 'D:\a\msys64')
# Prefer a root that actually has the UCRT64 packages installed (ffmpeg
# present): stock MSYS2 installs shipped with the OS image have an empty
# ucrt64 tree, while CI's setup-msys2 root may live at another path.
$bash = $null
$fallbackBash = $null
foreach ($candidate in $candidates) {
    $tryBash = Join-Path $candidate 'usr\bin\bash.exe'
    if (-not (Test-Path $tryBash)) { continue }
    if (-not $fallbackBash) { $fallbackBash = $tryBash }
    if (Test-Path (Join-Path $candidate 'ucrt64\bin\ffmpeg.exe')) { $bash = $tryBash; break }
}
if (-not $bash) { $bash = $fallbackBash }
Write-Host "Using MSYS2 bash: $bash"
if (-not $bash) {
    throw "MSYS2 bash not found (tried: $($candidates -join ', ')). Install MSYS2 (https://www.msys2.org) or pass -Msys2Root."
}
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not (Test-Path (Join-Path $root 'target\release\vitral.exe'))) {
    throw 'target\release\vitral.exe is missing. Build first: cargo build --release (MSYS2 UCRT64 shell).'
}
Push-Location $root
try {
    $script = 'export CHERE_INVOKING=1; export MSYSTEM=UCRT64; source /etc/profile; cd "$(cygpath -u "$1")" && bash scripts/package-windows.sh'
    & $bash -lc $script 'vitral-package' $root
    if ($LASTEXITCODE -ne 0) { throw "package-windows.sh failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}
Write-Host "Bundle ready: $root\dist\vitral-windows-x64"
