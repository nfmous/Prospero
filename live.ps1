# Run with: pwsh -File .\live.ps1
# Cargo incremental builds reuse compiled dependencies. Save a Rust file to restart the app.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root
$watcher = [System.IO.FileSystemWatcher]::new((Join-Path $root 'src'), '*.rs')
$watcher.IncludeSubdirectories = $true
$watcher.EnableRaisingEvents = $true
$appProcess = $null
try {
    while ($true) {
        if ($appProcess -and -not $appProcess.HasExited) { $appProcess.Kill(); $appProcess.WaitForExit() }
        cargo build --offline
        if ($LASTEXITCODE -eq 0) {
            $appProcess = Start-Process -FilePath (Join-Path $root 'target\debug\prospero.exe') -PassThru
        }
        $change = $watcher.WaitForChanged([System.IO.WatcherChangeTypes]::Changed -bor [System.IO.WatcherChangeTypes]::Created -bor [System.IO.WatcherChangeTypes]::Renamed)
        Write-Host "Changed: $($change.Name)"
        Start-Sleep -Milliseconds 250
    }
} finally {
    if ($appProcess -and -not $appProcess.HasExited) { $appProcess.Kill() }
    $watcher.Dispose()
}
