$ErrorActionPreference = "SilentlyContinue"
$appRoot = Split-Path -Parent $PSScriptRoot
$pgBin = Join-Path $appRoot "pgsql\bin"

Get-Process -Name "InjezlyCafe", "cafe-desktop", "cafe-server" -ErrorAction SilentlyContinue | Stop-Process -Force

$dataDirs = @()
if (-not [string]::IsNullOrWhiteSpace($env:ProgramData)) {
    $dataDirs += (Join-Path $env:ProgramData "InjezlyCafe\pgdata")
}
if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
    $dataDirs += (Join-Path $env:LOCALAPPDATA "InjezlyCafe\pgdata")
}
$dataDirs += "C:\InjezlyCafeData\pgdata"

if (Test-Path (Join-Path $pgBin "pg_ctl.exe")) {
    foreach ($dataDir in $dataDirs) {
        if (Test-Path (Join-Path $dataDir "postmaster.pid")) {
            & (Join-Path $pgBin "pg_ctl.exe") -D $dataDir -m fast stop | Out-Null
            Start-Sleep -Seconds 1
        }
    }
}
