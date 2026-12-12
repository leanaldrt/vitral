# Local Linux build WITHOUT GitHub Actions, from Windows PowerShell:
# registers an Arch Linux WSL2 distro when missing, then runs
# scripts/bootstrap-linux.sh inside it (deps, build, test, AppImage, smoke).
# Usage from the repo root in PowerShell:
#   .\scripts\build-linux.ps1
# First run installs WSL2 + Arch (may require administrator rights and a
# reboot), initializes pacman keyring/packages (~several GB) and builds
# transcribe.cpp from scratch: expect tens of minutes. Later runs reuse
# the distro and cargo cache.
# SPDX-License-Identifier: GPL-3.0-or-later
[CmdletBinding()]
param([string]$Distro = '')

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

function Get-ArchDistro {
    # wsl.exe errors (and PowerShell raises NativeCommandError) when WSL is
    # not installed at all; that just means "no distro yet", not a failure.
    $list = $null
    try { $list = wsl --list --quiet 2>$null } catch { $list = $null }
    if ($LASTEXITCODE -ne 0) { return $null }
    foreach ($line in $list) {
        $name = ($line -replace "`0", '').Trim()
        if ($name -match 'arch') { return $name }
    }
    return $null
}

if (-not $Distro) { $Distro = Get-ArchDistro }
if (-not $Distro) {
    Write-Host "No Arch WSL distro found - installing one (may need elevation/reboot)..."
    wsl --install -d archlinux
    if ($LASTEXITCODE -ne 0) {
        throw "WSL distro install failed or needs a reboot. Reboot if prompted, then re-run .\scripts\build-linux.ps1"
    }
    $Distro = Get-ArchDistro
    if (-not $Distro) { throw "Arch distro still not registered after install. Re-run this script." }
}
Write-Host "Using WSL distro: $Distro"

# First boot initializes the user/pacman keyring; ignore its exit code and
# let the real build below surface any actual problem.
wsl -d $Distro -- bash -lc 'pacman -Sy --noconfirm archlinux-keyring >/dev/null 2>&1 || true'

# Invoke the bootstrap by its WSL path (it locates the repo root from $0).
# Avoid bash -lc command strings: PowerShell 5.1 mangles embedded quotes
# when passing arguments to native executables (see build-windows.ps1).
$drive = $root.Substring(0, 1).ToLower()
$rest = $root.Substring(2) -replace '\\', '/'
$wslScript = "/mnt/$drive/$rest/scripts/bootstrap-linux.sh"
& wsl -d $Distro -- bash $wslScript
if ($LASTEXITCODE -ne 0) { throw "local Linux build failed with exit code $LASTEXITCODE" }

Write-Host "AppImage ready: $root\dist\vitral-x86_64.AppImage"