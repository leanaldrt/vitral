# Local Windows build WITHOUT GitHub Actions: installs MSYS2 (UCRT64) when
# missing, installs the CI package set, builds and tests with --locked,
# then packages the portable bundle and smoke-tests it with --check-media.
# Usage from the repo root in PowerShell:
#   .\scripts\build-windows.ps1
#   .\scripts\build-windows.ps1 -Msys2Root D:\msys64
# First run downloads MSYS2 + ~2 GB of packages and builds transcribe.cpp
# (shader compilation included): expect tens of minutes. Later runs reuse
# the installed toolchain and cargo cache.
# SPDX-License-Identifier: GPL-3.0-or-later
[CmdletBinding()]
param([string]$Msys2Root = 'C:\msys64')

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

function Find-Bash([string]$CandidateRoot) {
    $bash = Join-Path $CandidateRoot 'usr\bin\bash.exe'
    if (Test-Path $bash) { return $bash }
    return $null
}

$bash = Find-Bash $Msys2Root
if (-not $bash) {
    Write-Host "MSYS2 not found at $Msys2Root - installing with winget..."
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        winget install --id MSYS2.MSYS2 -e --silent --accept-package-agreements --accept-source-agreements
    } else {
        throw "winget not available. Install MSYS2 manually from https://www.msys2.org and re-run (optionally with -Msys2Root)."
    }
    $bash = Find-Bash $Msys2Root
    if (-not $bash) {
        # winget may have installed to a different root; look at the usual ones.
        foreach ($candidate in @('C:\msys64', 'D:\msys64', (Join-Path $HOME 'msys64'))) {
            $bash = Find-Bash $candidate
            if ($bash) { $Msys2Root = $candidate; break }
        }
    }
    if (-not $bash) { throw "MSYS2 install finished but bash.exe was not found under $Msys2Root. Re-run with -Msys2Root <path>." }
}
Write-Host "Using MSYS2 bash: $bash (root: $Msys2Root)"

# The build steps live in scripts/build-windows.sh; invoke it as a script
# file under a login shell. (Passing a multi-line -lc argument containing
# quotes from PowerShell 5.1 to a native exe mangles the quoting and bash
# dies with a syntax error - learned the hard way on the first local run.)
$env:MSYSTEM = 'UCRT64'
$env:CHERE_INVOKING = '1'
$bashScript = Join-Path $root 'scripts\build-windows.sh'
$updateScript = Join-Path $root 'scripts\msys2-update.sh'

Push-Location $root
try {
    # Core update in its own shell: a fresh install's pacman upgrade
    # terminates all MSYS2 processes (including that shell) mid-run, so
    # its exit code is expected to be non-zero sometimes. Always continue
    # with the build in a fresh shell afterwards.
    & $bash -l $updateScript
    Write-Host "MSYS2 update pass finished (exit $LASTEXITCODE); continuing in a fresh shell."
    & $bash -l $bashScript
    if ($LASTEXITCODE -ne 0) { throw "local Windows build failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}
Write-Host "Bundle ready: $root\dist\vitral-windows-x64"

# Optional: compile the per-user installer when Inno Setup is present.
$iscc = @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
    'C:\Program Files\Inno Setup 6\ISCC.exe'
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($iscc) {
    Write-Host "Compiling installer with $iscc ..."
    & $iscc (Join-Path $root 'installer\vitral.iss')
    if ($LASTEXITCODE -ne 0) { throw "installer compile failed with exit code $LASTEXITCODE" }
    Write-Host "Installer ready: $root\dist\Vitral-Setup-x86_64.exe"
} else {
    Write-Host "Inno Setup not found; skipping installer build (winget install JRSoftware.InnoSetup to enable it)."
}