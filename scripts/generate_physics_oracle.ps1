$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$output = Join-Path $projectRoot '.tools/physics-oracle'
New-Item -ItemType Directory -Force $output | Out-Null
javac -d $output (Join-Path $PSScriptRoot 'physics-oracle/MovementOracle.java')
if ($LASTEXITCODE -ne 0) { throw 'Java reference compilation failed' }
java -cp $output MovementOracle (Join-Path $projectRoot 'data/sin-table.bin') (Join-Path $projectRoot 'data/physics-walking.json')
if ($LASTEXITCODE -ne 0) { throw 'Java reference generation failed' }
