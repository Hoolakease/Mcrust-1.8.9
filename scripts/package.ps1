$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'env.ps1')
$projectRoot = Split-Path $PSScriptRoot -Parent
Push-Location $projectRoot
try {
    cargo build --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    $built = Join-Path $projectRoot 'target/debug/mcrust.exe'
    $output = Join-Path $projectRoot 'Mcrust.exe'
    $stripTool = Join-Path $projectRoot '.tools/llvm-mingw/bin/llvm-strip.exe'
    if (Test-Path $stripTool) {
        & $stripTool --strip-debug -o $output $built
        if ($LASTEXITCODE -ne 0) { throw 'Debug symbol stripping failed' }
    } else { Copy-Item -LiteralPath $built -Destination $output -Force }
    $sysroot = (rustc --print sysroot).Trim()
    $unwind = Join-Path $sysroot 'bin/libunwind.dll'
    if (Test-Path $unwind) { Copy-Item -LiteralPath $unwind -Destination (Join-Path $projectRoot 'libunwind.dll') -Force }
    Write-Output "Native build ready: $output"
} finally { Pop-Location }
