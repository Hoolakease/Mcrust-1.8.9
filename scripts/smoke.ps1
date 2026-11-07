$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'env.ps1')
$projectRoot = Split-Path $PSScriptRoot -Parent
Push-Location $projectRoot
try {
    cargo build --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    New-Item -ItemType Directory -Force artifacts | Out-Null
    $runId = [guid]::NewGuid().ToString('N')
    $ready = Join-Path $projectRoot "artifacts/ready-$runId.txt"
    $report = Join-Path $projectRoot "artifacts/network-$runId.json"
    $fixture = Join-Path $PSScriptRoot 'mock_server.py'
    $python = (Get-Command python).Source
    $fixtureArguments = '"{0}" --ready "{1}" --report "{2}"' -f $fixture, $ready, $report
    $serverProcess = Start-Process -FilePath $python -ArgumentList $fixtureArguments -WindowStyle Hidden -PassThru
    try {
        $deadline = [DateTime]::UtcNow.AddSeconds(20)
        while (!(Test-Path $ready)) {
            if ($serverProcess.HasExited) { throw 'Loopback fixture exited before becoming ready' }
            if ([DateTime]::UtcNow -gt $deadline) { throw 'Loopback fixture startup timed out' }
            Start-Sleep -Milliseconds 100
        }
        $port = (Get-Content -LiteralPath $ready -Raw).Trim()
        & ./target/debug/mcrust.exe --server "127.0.0.1:$port" --frames 120 --screenshot artifacts/network.png
        if ($LASTEXITCODE -ne 0) { throw 'Graphical network test failed' }
        if (!$serverProcess.WaitForExit(10000)) { throw 'Loopback fixture did not exit' }
        $result = Get-Content -LiteralPath $report -Raw | ConvertFrom-Json
        if (!$result.settings -or !$result.brand -or !$result.keepalive -or $result.movement_packets -lt 1) { throw "Protocol smoke failed: $result" }
        & ./target/debug/mcrust.exe --demo --frames 90 --screenshot artifacts/sandbox.png
        if ($LASTEXITCODE -ne 0) { throw 'Sandbox rendering failed' }
        $result | ConvertTo-Json
    } finally {
        if (!$serverProcess.HasExited) { Stop-Process -Id $serverProcess.Id }
    }
} finally { Pop-Location }
