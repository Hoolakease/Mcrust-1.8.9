. (Join-Path $PSScriptRoot 'env.ps1')
Push-Location (Split-Path $PSScriptRoot -Parent)
try { cargo run -- @args; exit $LASTEXITCODE } finally { Pop-Location }
