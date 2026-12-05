param(
    [int]$Port = 54329,
    [switch]$StopAfterInit
)

$ErrorActionPreference = "Stop"
$appRoot = Split-Path -Parent $PSScriptRoot
$pgBin = Join-Path $appRoot "pgsql\bin"

function Resolve-WritableDataRoot {
    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace($env:ProgramData) -and ($env:ProgramData -match '^[\x00-\x7F]+$')) {
        $candidates += (Join-Path $env:ProgramData "InjezlyCafe")
    }
    if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA) -and ($env:LOCALAPPDATA -match '^[\x00-\x7F]+$')) {
        $candidates += (Join-Path $env:LOCALAPPDATA "InjezlyCafe")
    }
    $candidates += "C:\InjezlyCafeData"

    foreach ($dir in $candidates) {
        try {
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
            $probe = Join-Path $dir ".write_probe"
            [System.IO.File]::WriteAllText($probe, "ok")
            Remove-Item $probe -Force -ErrorAction SilentlyContinue
            return $dir
        } catch {
            continue
        }
    }
    throw "No writable ASCII data directory available."
}

$dataBase = Resolve-WritableDataRoot
$dataDir = Join-Path $dataBase "pgdata"
$logFile = Join-Path $dataBase "pg.log"
$tmpDir = Join-Path $dataBase "tmp"
$setupLog = Join-Path $dataBase "setup-db.log"

function Write-SetupLog([string]$msg) {
    $line = "$(Get-Date -Format 's') $msg"
    Add-Content -Path $setupLog -Value $line -ErrorAction SilentlyContinue
    Write-Output $msg
}

if (-not (Test-Path (Join-Path $pgBin "postgres.exe"))) {
    Write-SetupLog "ERROR: Bundled PostgreSQL binaries not found under $pgBin"
    exit 1
}

New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
$env:LC_ALL = "C"
$env:PGCLIENTENCODING = "UTF8"

$startedHere = $false
$pgProc = $null

try {
    if (-not (Test-Path (Join-Path $dataDir "PG_VERSION"))) {
        if (Test-Path $dataDir) {
            Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue
        }
        $pwFile = Join-Path $tmpDir "init_pw.txt"
        [System.IO.File]::WriteAllText($pwFile, "injezly_local", [System.Text.Encoding]::ASCII)
        Write-SetupLog "Initializing PostgreSQL 16 cluster at $dataDir..."
        & (Join-Path $pgBin "initdb.exe") -D $dataDir -U postgres --pwfile="$pwFile" -E UTF8 --locale=C -A scram-sha-256 *>> $setupLog
        $code = $LASTEXITCODE
        Remove-Item $pwFile -Force -ErrorAction SilentlyContinue
        if ($code -ne 0) {
            Write-SetupLog "ERROR: initdb.exe failed with exit code $code"
            exit $code
        }
    }

    & (Join-Path $pgBin "pg_isready.exe") -h 127.0.0.1 -p $Port -U postgres -q
    if ($LASTEXITCODE -ne 0) {
        Write-SetupLog "Starting PostgreSQL 16 on 127.0.0.1:$Port..."
        $pgProc = Start-Process -FilePath (Join-Path $pgBin "postgres.exe") `
            -ArgumentList @("-D", "`"$dataDir`"", "-h", "127.0.0.1", "-p", "$Port") `
            -WindowStyle Hidden `
            -RedirectStandardOutput $logFile `
            -RedirectStandardError (Join-Path $dataBase "pg-stderr.log") `
            -PassThru
        $startedHere = $true

        $ready = $false
        for ($i = 0; $i -lt 30; $i++) {
            & (Join-Path $pgBin "pg_isready.exe") -h 127.0.0.1 -p $Port -U postgres -q
            if ($LASTEXITCODE -eq 0) {
                $ready = $true
                break
            }
            if ($pgProc.HasExited) {
                Write-SetupLog "ERROR: postgres.exe exited early with code $($pgProc.ExitCode)"
                exit 1
            }
            Start-Sleep -Milliseconds 500
        }
        if (-not $ready) {
            Write-SetupLog "ERROR: Timed out waiting for PostgreSQL on port $Port"
            exit 1
        }
    }

    $env:PGPASSWORD = "injezly_local"
    $exists = (& (Join-Path $pgBin "psql.exe") -h 127.0.0.1 -p $Port -U postgres -d postgres -tAc "SELECT 1 FROM pg_database WHERE datname='injezly_cafe'") | Out-String
    if ($exists.Trim() -ne "1") {
        Write-SetupLog "Creating database injezly_cafe..."
        & (Join-Path $pgBin "createdb.exe") -h 127.0.0.1 -p $Port -U postgres injezly_cafe *>> $setupLog
        if ($LASTEXITCODE -ne 0) {
            Write-SetupLog "ERROR: createdb.exe failed with exit code $LASTEXITCODE"
            exit $LASTEXITCODE
        }
    }

    $envPath = Join-Path $dataBase ".env"
    if (-not (Test-Path $envPath)) {
        @"
DATABASE_URL=postgres://postgres:injezly_local@127.0.0.1:$Port/injezly_cafe
APP_ENV=development
APP_HOST=0.0.0.0
APP_PORT=8080
"@ | Set-Content -Path $envPath -Encoding UTF8
    }

    Write-SetupLog "Bundled PostgreSQL 16 ready at $dataDir (port $Port, database injezly_cafe)."
} finally {
    if ($StopAfterInit -and $startedHere) {
        Write-SetupLog "Stopping temporary PostgreSQL instance cleanly after setup init..."
        & (Join-Path $pgBin "pg_ctl.exe") -D $dataDir -m fast stop | Out-Null
        if ($pgProc -and -not $pgProc.HasExited) {
            $pgProc.WaitForExit(3000) | Out-Null
            if (-not $pgProc.HasExited) {
                $pgProc.Kill()
            }
        }
    }
}
