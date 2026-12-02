param([switch]$SetupOnly,[ValidatePattern('^[A-Za-z0-9_.-]+\.exe$')][string]$ProcessName = 'ctfmon.exe')
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$toolDir = Join-Path $root 'dev\tools'
$dumpDir = Join-Path $root 'dev\data\diagnostics'
$archive = Join-Path $toolDir 'Procdump.zip'
$tool = Join-Path $toolDir 'procdump64.exe'
New-Item -ItemType Directory -Force -Path $toolDir, $dumpDir | Out-Null

if (-not (Test-Path -LiteralPath $tool)) {
    Invoke-WebRequest -Uri 'https://download.sysinternals.com/files/Procdump.zip' -OutFile $archive
    Expand-Archive -LiteralPath $archive -DestinationPath $toolDir -Force
    Remove-Item -LiteralPath $archive
}

$signature = Get-AuthenticodeSignature -LiteralPath $tool
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft') {
    throw "ProcDump signature verification failed: $($signature.Status)"
}

if ($SetupOnly) {
    Write-Host "Development crash capture ready: $tool"
    return
}

Write-Host "Monitoring $ProcessName for one unhandled exception. Press Ctrl+C to stop."
Write-Host "A small triage dump and a console log will remain under $dumpDir."
$log = Join-Path $dumpDir "$ProcessName-monitor.log"
& $tool -accepteula -mt -e -n 1 -w $ProcessName $dumpDir 2>&1 | Tee-Object -FilePath $log
if ($LASTEXITCODE -ne 0) { throw "ProcDump exited with code $LASTEXITCODE; check $log" }
