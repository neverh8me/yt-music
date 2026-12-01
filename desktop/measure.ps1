# Headless RAM / process-count check for the native prototype (no window, no sound).
# Usage: powershell -File desktop\measure.ps1 [-Query "daft punk"] [-Out <dir>]
param([string]$Query = "daft punk", [string]$Out = "$env:TEMP\yt-music-native-measure")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$exe = Join-Path $PSScriptRoot "target\release\yt-music-native.exe"
$log = Join-Path $Out "measure.out"
Remove-Item $log -ErrorAction SilentlyContinue
$env:YTUBEM_DATA_DIR = Join-Path $Out "data"
$p = Start-Process $exe -ArgumentList "--measure", "`"$Query`"", "`"$(Join-Path $Out 'frame.png')`"" `
    -PassThru -WindowStyle Hidden -RedirectStandardOutput $log -RedirectStandardError (Join-Path $Out "measure.err")
while (-not $p.HasExited -and -not (Select-String -Path $log -Pattern READY -Quiet -ErrorAction SilentlyContinue)) {
    Start-Sleep -Milliseconds 300
}
Start-Sleep -Seconds 2 # let allocations settle
$p.Refresh()
$kids = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)")
Get-Content $log
"processes: 1 + $($kids.Count) children"
"working set: {0:N1} MB, private: {1:N1} MB, peak working set: {2:N1} MB" -f ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), ($p.PeakWorkingSet64 / 1MB)
$p.WaitForExit()
