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

# One bash session for the whole build: first-time skeleton setup, two
# self-update passes (MSYS2's update procedure), packages mirroring the
# windows job in .github/workflows/ci.yml, then build/test/package/smoke.
$packages = @(
    'git', 'base-devel',
    'mingw-w64-ucrt-x86_64-toolchain',
    'mingw-w64-ucrt-x86_64-rust',
    'mingw-w64-ucrt-x86_64-pkgconf',
    'mingw-w64-ucrt-x86_64-gtk4',
    'mingw-w64-ucrt-x86_64-libadwaita',
    'mingw-w64-ucrt-x86_64-mpv',
    'mingw-w64-ucrt-x86_64-ffmpeg',
    'mingw-w64-ucrt-x86_64-curl',
    'mingw-w64-ucrt-x86_64-cmake',
    'mingw-w64-ucrt-x86_64-vulkan-headers',
    'mingw-w64-ucrt-x86_64-vulkan-loader',
    'mingw-w64-ucrt-x86_64-shaderc',
    'mingw-w64-ucrt-x86_64-spirv-headers'
) -join ' '

$script = @"
export CHERE_INVOKING=1
export MSYSTEM=UCRT64
source /etc/profile
set -e
cd "`$(cygpath -u "`$1")"
pacman -Syu --noconfirm || true
pacman -Su --noconfirm
pacman -S --needed --noconfirm $packages
cargo build --release --locked
cargo test --locked
bash scripts/package-windows.sh
./dist/vitral-windows-x64/ffmpeg.exe -y -f lavfi -i sine=frequency=440:duration=1 -ar 16000 -ac 1 /tmp/vitral-smoke.wav
./dist/vitral-windows-x64/vitral.exe --check-media /tmp/vitral-smoke.wav
echo 'SMOKE OK'
"@

Push-Location $root
try {
    & $bash -lc $script 'vitral-build-windows' $root
    if ($LASTEXITCODE -ne 0) { throw "local Windows build failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}
Write-Host "Bundle ready: $root\dist\vitral-windows-x64"