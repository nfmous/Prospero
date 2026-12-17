param([string]$GitHubRepo = $env:PROSPERO_GITHUB_REPO)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

cargo build --offline --release --bin updater
if ($LASTEXITCODE -ne 0) { throw 'Updater build failed' }

$env:PROSPERO_UPDATER_PAYLOAD = Join-Path $root 'target\release\updater.exe'
$env:PROSPERO_GITHUB_REPO = $GitHubRepo
try {
    cargo build --offline --release --bin prospero
    if ($LASTEXITCODE -ne 0) { throw 'Prospero build failed' }
} finally {
    Remove-Item Env:PROSPERO_UPDATER_PAYLOAD -ErrorAction SilentlyContinue
}

foreach ($binary in @('updater', 'prospero')) {
    $inputs = Get-Content -LiteralPath (Join-Path $root "target\release\$binary.d") -Raw
    if ($inputs -match '[/\\]dev[/\\]components[/\\]') {
        throw "Release build of $binary includes local components. Packaging stopped."
    }
}

New-Item -ItemType Directory -Force (Join-Path $root 'dist') | Out-Null
Copy-Item (Join-Path $root 'target\release\prospero.exe') (Join-Path $root 'dist\Prospero.exe') -Force
$oldUpdater = Join-Path $root 'dist\updater.exe'
if (Test-Path -LiteralPath $oldUpdater) { Remove-Item -LiteralPath $oldUpdater }
Write-Host 'Built dist\Prospero.exe with the updater embedded.'
