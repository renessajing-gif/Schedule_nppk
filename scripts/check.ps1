$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "rust-env.ps1")
Push-Location (Join-Path $PSScriptRoot "..")
try {
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw "Formatting failed" }
    cargo check --workspace --all-targets
    if ($LASTEXITCODE -ne 0) { throw "Check failed" }
    cargo clippy --workspace --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "Clippy failed" }
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw "Tests failed" }
} finally {
    Pop-Location
}
