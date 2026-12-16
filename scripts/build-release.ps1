$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "rust-env.ps1")
Push-Location (Join-Path $PSScriptRoot "..")
try {
    cargo build --locked --release -p schedule-desktop
    if ($LASTEXITCODE -ne 0) { throw "Build failed" }
} finally {
    Pop-Location
}
