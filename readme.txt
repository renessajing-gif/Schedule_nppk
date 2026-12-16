Сборка для Windows 10/11 x64
Требуется Rust через rustup, версия Rust не ниже 1.88.
команды PowerShell 
rustup toolchain install stable-x86_64-pc-windows-gnu
$env:RUSTFLAGS = '-C linker=rust-lld'
cargo +stable-x86_64-pc-windows-gnu build --locked --release -p schedule-desktop

Программа: target/release/schedule-desktop.exe

Проверки:
cargo +stable-x86_64-pc-windows-gnu check --locked --workspace --all-targets
cargo +stable-x86_64-pc-windows-gnu test --locked --workspace




