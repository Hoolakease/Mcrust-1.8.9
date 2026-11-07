# Optional reproducible local Windows toolchain setup. Does not change system PATH.
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$toolsRoot = Join-Path $projectRoot '.tools'
New-Item -ItemType Directory -Force $toolsRoot | Out-Null
$env:CARGO_HOME = Join-Path $toolsRoot 'cargo'
$env:RUSTUP_HOME = Join-Path $toolsRoot 'rustup'
$installer = Join-Path $toolsRoot 'rustup-init.exe'
if (!(Test-Path $installer)) {
    Invoke-WebRequest 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' -OutFile $installer
}
& $installer -y --no-modify-path --profile minimal --default-host x86_64-pc-windows-gnullvm --default-toolchain stable
if ($LASTEXITCODE -ne 0) { throw 'Rust installation failed' }
$mingwRoot = Join-Path $toolsRoot 'llvm-mingw'
if (!(Test-Path (Join-Path $mingwRoot 'bin/clang.exe'))) {
    $archivePath = Join-Path $toolsRoot 'llvm-mingw.zip'
    Invoke-WebRequest 'https://github.com/mstorsjo/llvm-mingw/releases/download/20261104/llvm-mingw-20261104-ucrt-x86_64.zip' -OutFile $archivePath
    $extractRoot = Join-Path $toolsRoot 'mingw-extract'
    Expand-Archive -LiteralPath $archivePath -DestinationPath $extractRoot -Force
    Move-Item -LiteralPath (Join-Path $extractRoot 'llvm-mingw-20261104-ucrt-x86_64') -Destination $mingwRoot
}
. (Join-Path $PSScriptRoot 'env.ps1')
rustup component add rustfmt clippy
if ($LASTEXITCODE -ne 0) { throw 'Rust component installation failed' }
