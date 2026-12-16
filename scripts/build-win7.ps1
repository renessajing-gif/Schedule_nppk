param([string]$Toolchain = 'nightly-x86_64-pc-windows-gnu')
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'rust-env.ps1')
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $toolchainArg = '+' + $Toolchain
    $sysroot = (& rustc $toolchainArg --print sysroot).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'GNU nightly with rust-src is required' }
    $nativeLib = Join-Path $sysroot 'lib/rustlib/x86_64-pc-windows-gnu/lib/self-contained'
    $extraLib = Join-Path $PWD '.local/win7-libs'
    New-Item -ItemType Directory -Force -Path $extraLib | Out-Null
    $importArchive = Get-ChildItem -Path (Join-Path $env:CARGO_HOME 'registry/src/*/winapi-x86_64-pc-windows-gnu-0.4.0/lib/libwinapi_cfgmgr32.a') | Select-Object -First 1
    if (-not $importArchive) { throw 'Run cargo fetch first to obtain the Windows import libraries' }
    Copy-Item -LiteralPath $importArchive.FullName -Destination (Join-Path $extraLib 'libcfgmgr32.a') -Force
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = 'rust-lld'
    $env:RUSTFLAGS = '-C linker=rust-lld'
    cargo $toolchainArg rustc -Z build-std=std,panic_unwind --target x86_64-win7-windows-gnu --release -p schedule-desktop --target-dir target/win7 -- -L "native=$nativeLib" -L "native=$extraLib" -C "link-arg=$nativeLib/crt2.o"
    if ($LASTEXITCODE -ne 0) { throw 'Windows 7 build failed' }
} finally { Pop-Location }
