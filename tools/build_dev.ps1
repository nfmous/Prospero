param([switch]$Check)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:CARGO_INCREMENTAL = '0'

if ($Check) {
    cargo test --offline --bin prospero --bin updater
    if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
    foreach ($script in @('check_embedded_js.js', 'check_shell_js.js', 'check_dev_trace.js', 'check_seller_grouping.js', 'check_deep_search.js')) {
        node (Join-Path $PSScriptRoot $script)
        if ($LASTEXITCODE -ne 0) { throw "$script failed" }
    }
    node --test (Join-Path $root 'reporting\worker.test.mjs')
    if ($LASTEXITCODE -ne 0) { throw 'Modifier report collector tests failed' }
}

cargo build --offline --bin prospero
if ($LASTEXITCODE -ne 0) { throw 'Development build failed' }

$devDir = Join-Path $root 'dev'
New-Item -ItemType Directory -Force -Path $devDir | Out-Null
$source = Join-Path $root 'target\debug\prospero.exe'
$destination = Join-Path $devDir 'Prospero.exe'
Copy-Item -LiteralPath $source -Destination $destination -Force
Write-Host "Development build ready: $destination"
