param(
    [int]$Port = 54329
)

$ErrorActionPreference = "Stop"
$appRoot = Split-Path -Parent $PSScriptRoot
$pgBin = Join-Path $appRoot "pgsql\bin"
$dataDir = Join-Path $env:LOCALAPPDATA "InjezlyCafe\pgdata"
$logFile = Join-Path $env:LOCALAPPDATA "InjezlyCafe\pg.log"
$tmpDir = Join-Path $env:LOCALAPPDATA "InjezlyCafe\tmp"

if (-not (Test-Path (Join-Path $pgBin "postgres.exe"))) {
    Write-Error "Bundled PostgreSQL binaries not found under $pgBin"
    exit 1
}

New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null

if (-not (Test-Path (Join-Path $dataDir "PG_VERSION"))) {
    if (Test-Path $dataDir) {
        Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    $pwFile = Join-Path $tmpDir "init_pw.txt"
    [System.IO.File]::WriteAllText($pwFile, "injezly_local", [System.Text.Encoding]::ASCII)
    & (Join-Path $pgBin "initdb.exe") -D $dataDir -U postgres --pwfile="$pwFile" -E UTF8 --locale=C -A scram-sha-256
    $code = $LASTEXITCODE
    Remove-Item $pwFile -Force -ErrorAction SilentlyContinue
    if ($code -ne 0) { exit $code }
}

& (Join-Path $pgBin "pg_isready.exe") -h 127.0.0.1 -p $Port -U postgres -q
if ($LASTEXITCODE -ne 0) {
    & (Join-Path $pgBin "pg_ctl.exe") -D $dataDir -l $logFile -o "-h 127.0.0.1 -p $Port" start
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

$env:PGPASSWORD = "injezly_local"
$exists = (& (Join-Path $pgBin "psql.exe") -h 127.0.0.1 -p $Port -U postgres -d postgres -tAc "SELECT 1 FROM pg_database WHERE datname='injezly_cafe'") | Out-String
if ($exists.Trim() -ne "1") {
    & (Join-Path $pgBin "createdb.exe") -h 127.0.0.1 -p $Port -U postgres injezly_cafe
}

$envPath = Join-Path $env:LOCALAPPDATA "InjezlyCafe\.env"
if (-not (Test-Path $envPath)) {
    @"
DATABASE_URL=postgres://postgres:injezly_local@127.0.0.1:$Port/injezly_cafe
APP_ENV=development
APP_HOST=0.0.0.0
APP_PORT=8080
"@ | Set-Content -Path $envPath -Encoding UTF8
}

Write-Output "Bundled PostgreSQL 16 ready on 127.0.0.1:$Port (database: injezly_cafe)."
