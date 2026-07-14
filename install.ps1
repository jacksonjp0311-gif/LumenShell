#requires -Version 5.1
<#
.SYNOPSIS
  Easy LumenShell installer for Windows (PowerShell).

.DESCRIPTION
  Builds Lumen (release), installs `lumen` onto your user PATH (cargo bin),
  and creates a Desktop shortcut + icon.

.EXAMPLE
  # From the repo root:
  .\install.ps1

.EXAMPLE
  # Skip rebuild if you already have target\release\lumen.exe
  .\install.ps1 -SkipBuild

.EXAMPLE
  # One-liner after clone (run in PowerShell):
  Set-ExecutionPolicy -Scope Process Bypass -Force; .\install.ps1
#>

param(
    [switch]$SkipBuild,
    [switch]$NoDesktop,
    [switch]$Quiet
)

$ErrorActionPreference = "Stop"
$Root = $PSScriptRoot
if (-not $Root) { $Root = Get-Location | Select-Object -ExpandProperty Path }
Set-Location $Root

function Write-Step([string]$msg) {
    if (-not $Quiet) {
        Write-Host ""
        Write-Host "  ✦  $msg" -ForegroundColor Cyan
    }
}

function Write-Ok([string]$msg) {
    if (-not $Quiet) {
        Write-Host "  ✓  $msg" -ForegroundColor Green
    }
}

function Write-Hint([string]$msg) {
    if (-not $Quiet) {
        Write-Host "     $msg" -ForegroundColor DarkGray
    }
}

Write-Host ""
Write-Host "  LumenShell installer  ·  Windows" -ForegroundColor Cyan
Write-Host "  Light through the geometry" -ForegroundColor DarkGray
Write-Host ""

# ── PATH: cargo / rustup ──────────────────────────────────────────────
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$cargoBin = Join-Path $cargoHome "bin"
$env:Path = "$cargoBin;$env:Path"

# ── Rust check ────────────────────────────────────────────────────────
Write-Step "Checking Rust toolchain"
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo) {
    Write-Host ""
    Write-Host "  Rust is not installed (cargo not found)." -ForegroundColor Yellow
    Write-Host "  Install it, then re-run this script:" -ForegroundColor Yellow
    Write-Host ""
    Write-Host "    winget install Rustlang.Rustup" -ForegroundColor White
    Write-Host "    # or open https://rustup.rs and run the installer" -ForegroundColor DarkGray
    Write-Host ""
    Write-Host "  After install, open a NEW PowerShell window and run:" -ForegroundColor Yellow
    Write-Host "    cd `"$Root`"" -ForegroundColor White
    Write-Host "    .\install.ps1" -ForegroundColor White
    Write-Host ""

    $tryWinget = Read-Host "  Try install Rust via winget now? [Y/n]"
    if ($tryWinget -eq "" -or $tryWinget -match '^[Yy]') {
        if (Get-Command winget -ErrorAction SilentlyContinue) {
            winget install --id Rustlang.Rustup -e --accept-package-agreements --accept-source-agreements
            $env:Path = "$cargoBin;$env:Path"
            $cargo = Get-Command cargo -ErrorAction SilentlyContinue
            if (-not $cargo) {
                Write-Host "  Close this window, open a new PowerShell, and re-run .\install.ps1" -ForegroundColor Yellow
                exit 2
            }
        } else {
            Write-Host "  winget not available. Install from https://rustup.rs then re-run." -ForegroundColor Red
            exit 2
        }
    } else {
        exit 2
    }
}
Write-Ok "cargo: $((Get-Command cargo).Source)"

# ── Build ─────────────────────────────────────────────────────────────
$exe = Join-Path $Root "target\release\lumen.exe"
if (-not $SkipBuild -or -not (Test-Path $exe)) {
    Write-Step "Building release binary (first time may take a few minutes)"
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
} else {
    Write-Step "SkipBuild — using existing release binary"
}
if (-not (Test-Path $exe)) {
    throw "Build finished but lumen.exe missing at $exe"
}
Write-Ok "binary: $exe"

# ── Install to user PATH (cargo bin) ──────────────────────────────────
Write-Step "Installing 'lumen' onto user PATH (~/.cargo/bin)"
cargo install --path $Root --force --locked 2>$null
if ($LASTEXITCODE -ne 0) {
    # --locked may fail if lock slightly off; retry without
    cargo install --path $Root --force
    if ($LASTEXITCODE -ne 0) { throw "cargo install failed" }
}
$installed = Join-Path $cargoBin "lumen.exe"
if (Test-Path $installed) {
    Write-Ok "PATH command: lumen  ($installed)"
} else {
    Write-Hint "cargo install completed; if 'lumen' is not found, add $cargoBin to PATH"
}

# ── Desktop shortcut ──────────────────────────────────────────────────
if (-not $NoDesktop) {
    Write-Step "Desktop icon + shortcut"
    $lumenCmd = Get-Command lumen -ErrorAction SilentlyContinue
    if ($lumenCmd) {
        & lumen install
    } else {
        & $exe install
    }
    Write-Ok "Desktop shortcut created (or refreshed)"
}

# ── Convenience: Desktop Lumen.cmd next to project if on Desktop ──────
$desktop = [Environment]::GetFolderPath("Desktop")
if (-not $desktop) { $desktop = Join-Path $env:USERPROFILE "Desktop" }
$launcher = Join-Path $desktop "Lumen.cmd"
$launcherBody = @"
@echo off
setlocal
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where lumen >nul 2>&1 && (
  lumen %*
  exit /b %ERRORLEVEL%
)
if exist "%~dp0LumenShell\run.cmd" (
  call "%~dp0LumenShell\run.cmd" %*
  exit /b %ERRORLEVEL%
)
if exist "$($Root.Replace('\','\\'))\run.cmd" (
  call "$Root\run.cmd" %*
  exit /b %ERRORLEVEL%
)
echo Lumen not found. Re-run install.ps1
pause
exit /b 1
"@
try {
    Set-Content -Path $launcher -Value $launcherBody -Encoding ASCII -Force
    Write-Ok "Desktop launcher: $launcher"
} catch {
    Write-Hint "Could not write Desktop Lumen.cmd (non-fatal)"
}

# ── Done ──────────────────────────────────────────────────────────────
Write-Host ""
Write-Host "  ────────────────────────────────────────" -ForegroundColor DarkGray
Write-Host "  Installed." -ForegroundColor Green
Write-Host ""
Write-Host "  Start Lumen any of these ways:" -ForegroundColor White
Write-Host "    • Double-click Desktop 'LumenShell' / Lumen.cmd" -ForegroundColor White
Write-Host "    • Double-click run.cmd in this folder" -ForegroundColor White
Write-Host "    • Open a new terminal and type:  lumen" -ForegroundColor White
Write-Host ""
Write-Host "  First run: press Enter at the permission gate, then try: help · pulse · phi" -ForegroundColor DarkGray
Write-Host "  PHI (optional): install Ollama +  ollama pull phi4-mini" -ForegroundColor DarkGray
Write-Host ""
