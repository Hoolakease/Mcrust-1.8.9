$projectRoot = Split-Path $PSScriptRoot -Parent
$localCargo = Join-Path $projectRoot '.tools/cargo'
$localRustup = Join-Path $projectRoot '.tools/rustup'
if (Test-Path (Join-Path $localCargo 'bin/cargo.exe')) {
    $env:CARGO_HOME = $localCargo
    $env:RUSTUP_HOME = $localRustup
    $env:PATH = (Join-Path $localCargo 'bin') + ';' + $env:PATH
    $selfContained = Join-Path $localRustup 'toolchains/stable-x86_64-pc-windows-gnu/lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained'
    $env:PATH = $selfContained + ';' + $env:PATH
}
$mingw = Join-Path $projectRoot '.tools/llvm-mingw/bin'
if (Test-Path $mingw) { $env:PATH = $mingw + ';' + $env:PATH }
if (Test-Path (Join-Path $localRustup 'toolchains/stable-x86_64-pc-windows-gnullvm')) {
    $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnullvm'
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = Join-Path $mingw 'x86_64-w64-mingw32-clang.exe'
    $env:CC_x86_64_pc_windows_gnullvm = Join-Path $mingw 'x86_64-w64-mingw32-clang.exe'
    $env:AR_x86_64_pc_windows_gnullvm = Join-Path $mingw 'llvm-ar.exe'
}
