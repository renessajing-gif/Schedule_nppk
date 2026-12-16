$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'rust-env.ps1')
Push-Location (Join-Path $PSScriptRoot '..')
try {
    cargo build --locked --release -p schedule-desktop
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    $packageDirectory = Join-Path $PWD 'dist/СоставительРасписания'
    New-Item -ItemType Directory -Force -Path $packageDirectory | Out-Null
    Copy-Item -LiteralPath 'target/release/schedule-desktop.exe' -Destination (Join-Path $packageDirectory 'СоставительРасписания.exe') -Force
    Compress-Archive -LiteralPath $packageDirectory -DestinationPath 'dist/СоставительРасписания-demo.zip' -Force
} finally { Pop-Location }
