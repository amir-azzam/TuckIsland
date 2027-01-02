# Builds dist\Tuck-Setup.exe and its checksum. Usage: scripts\release.ps1. With CARGO_TARGET_DIR set it builds there.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    $out = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
    $built = Join-Path $out 'release'
    New-Item -ItemType Directory -Force dist | Out-Null
    cargo build --release --bin tuck-guard; if ($LASTEXITCODE) { throw 'the guard did not build' }
    Copy-Item (Join-Path $built 'tuck-guard.exe') dist\tuck-guard.exe -Force
    cargo build --release --bin tuck; if ($LASTEXITCODE) { throw 'tuck.exe did not build' }
    $env:TUCK_EXE = Join-Path $built 'tuck.exe'
    cargo build --release --bin tuck-setup --features setup; if ($LASTEXITCODE) { throw 'the installer did not build' }
    Copy-Item (Join-Path $built 'tuck-setup.exe') dist\Tuck-Setup.exe -Force
    $v = (Get-Item $env:TUCK_EXE).VersionInfo.FileVersion
    New-Item -ItemType Directory -Force "dist\$v" | Out-Null
    $h = (Get-FileHash dist\Tuck-Setup.exe -Algorithm SHA256).Hash.ToLower()
    Set-Content dist\checksums.txt "$h  Tuck-Setup.exe" -Encoding ascii
    Copy-Item dist\Tuck-Setup.exe, dist\checksums.txt, $env:TUCK_EXE "dist\$v" -Force
    Get-Item "dist\$v\*" | Select-Object Name, Length
} finally { Pop-Location }
