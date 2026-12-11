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
$candidates += @('C:\msys64', 'D:\a\msys64')
$bash = $null
foreach ($candidate in $candidates) {
    $tryBash = Join-Path $candidate 'usr\bin\bash.exe'
    if (Test-Path $tryBash) { $bash = $tryBash; break }
}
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
