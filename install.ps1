#!/usr/bin/env pwsh
<#
.SYNOPSIS
    One-step installer for Cookie Clicker TUI (100% pure-Rust standalone binary).
.DESCRIPTION
    Builds and installs the self-contained `cookie-clicker-tui` executable (with all 399
    game assets embedded) onto your PATH via `cargo install --path . --locked`.
#>

$ErrorActionPreference = "Stop"

Write-Host ""
Write-Host "  Cookie Clicker TUI — Pure-Rust Standalone Installer" -ForegroundColor Yellow
Write-Host "  ===================================================" -ForegroundColor DarkYellow
Write-Host ""

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "Error: Rust / Cargo is not installed (or not on your PATH)." -ForegroundColor Red
    Write-Host ""
    Write-Host "Install Rust in one command:" -ForegroundColor Cyan
    Write-Host "  winget install Rustlang.Rustup" -ForegroundColor White
    Write-Host "Or download from https://rustup.rs/ then reopen PowerShell and re-run .\install.ps1" -ForegroundColor Gray
    exit 1
}

$repoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
Push-Location $repoRoot
try {
    Write-Host "Building & installing cookie-clicker-tui (all 399 assets embedded)..." -ForegroundColor Cyan
    cargo install --path . --locked --force
    if ($LASTEXITCODE -ne 0) {
        throw "cargo install failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

Write-Host ""
Write-Host "Installed successfully!" -ForegroundColor Green
$ver = & cookie-clicker-tui --version 2>$null
if ($ver) {
    Write-Host "  $ver" -ForegroundColor White
}
Write-Host ""
Write-Host "Quick start (run from ANY terminal):" -ForegroundColor Yellow
Write-Host "  cookie-clicker-tui                  # Launch and play immediately" -ForegroundColor White
Write-Host "  cookie-clicker-tui --import-steam   # Import a read-only copy of your Steam save" -ForegroundColor White
Write-Host "  cookie-clicker-tui --help           # Show all flags & controls" -ForegroundColor White
Write-Host ""
