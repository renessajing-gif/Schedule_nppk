# Изолированный Rust установлен в .local; системный PATH не меняется.
$projectRoot = Split-Path $PSScriptRoot -Parent
$localCargo = Join-Path $projectRoot '.local\cargo'
if (Test-Path (Join-Path $localCargo 'bin\cargo.exe')) {
    $env:CARGO_HOME = $localCargo
    $env:RUSTUP_HOME = Join-Path $projectRoot '.local\rustup'
    $env:PATH = (Join-Path $localCargo 'bin') + ';' + $env:PATH
    $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
    $env:RUSTFLAGS = '-C linker=rust-lld'
}
