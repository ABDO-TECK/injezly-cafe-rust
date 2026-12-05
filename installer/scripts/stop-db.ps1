$ErrorActionPreference = "SilentlyContinue"
$appRoot = Split-Path -Parent $PSScriptRoot
$pgBin = Join-Path $appRoot "pgsql\bin"
$dataDir = Join-Path $env:LOCALAPPDATA "InjezlyCafe\pgdata"

Get-Process -Name "InjezlyCafe", "cafe-desktop", "cafe-server" -ErrorAction SilentlyContinue | Stop-Process -Force

if ((Test-Path (Join-Path $pgBin "pg_ctl.exe")) -and (Test-Path (Join-Path $dataDir "postmaster.pid"))) {
    & (Join-Path $pgBin "pg_ctl.exe") -D $dataDir -m fast stop | Out-Null
    Start-Sleep -Seconds 1
}
