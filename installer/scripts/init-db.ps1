param(
    [int]$Port = 15432,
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

function Find-BindablePort([int]$Preferred) {
    $candidates = @($Preferred, 15432, 15433, 15434, 15435, 25432, 25433, 35432) | Select-Object -Unique
    foreach ($p in $candidates) {
        try {
            $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, $p)
            $listener.Start()
            $listener.Stop()
            return $p
        } catch {
            continue
        }
    }
    return $Preferred
}

function New-RandomSecretHex {
    $bytes = New-Object byte[] 32
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        $rng.GetBytes($bytes)
    } finally {
        $rng.Dispose()
    }
    return ([System.BitConverter]::ToString($bytes) -replace '-', '').ToLowerInvariant()
}

function Update-EnvDatabaseUrl([string]$EnvPath, [int]$ActivePort) {
    $dbUrl = "postgres://postgres:injezly_local@127.0.0.1:$ActivePort/injezly_cafe"
    if (Test-Path $EnvPath) {
        $lines = Get-Content $EnvPath
        $replaced = $false
        $hasEnv = $false
        $hasSecret = $false
        $updated = foreach ($line in $lines) {
            if ($line -match '^\s*DATABASE_URL=') {
                $replaced = $true
                "DATABASE_URL=$dbUrl"
            } elseif ($line -match '^\s*APP_ENV=') {
                $hasEnv = $true
                "APP_ENV=production"
            } elseif ($line -match '^\s*CAFE_SECRET_KEY=(.*)$') {
                $val = $Matches[1].Trim()
                if ($val.Length -ge 32) {
                    $hasSecret = $true
                    $line
                } else {
                    $hasSecret = $true
                    "CAFE_SECRET_KEY=$(New-RandomSecretHex)"
                }
            } else {
                $line
            }
        }
        if (-not $replaced) {
            $updated = @("DATABASE_URL=$dbUrl") + $updated
        }
        if (-not $hasEnv) {
            $updated = @($updated) + @("APP_ENV=production")
        }
        if (-not $hasSecret) {
            $updated = @($updated) + @("CAFE_SECRET_KEY=$(New-RandomSecretHex)")
        }
        Set-Content -Path $EnvPath -Value $updated -Encoding UTF8
    } else {
        $secret = New-RandomSecretHex
        @"
DATABASE_URL=$dbUrl
APP_ENV=production
CAFE_SECRET_KEY=$secret
APP_HOST=0.0.0.0
APP_PORT=8080
"@ | Set-Content -Path $EnvPath -Encoding UTF8
    }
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
$activePort = $Port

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

    $pidFile = Join-Path $dataDir "postmaster.pid"
    if (Test-Path $pidFile) {
        $pidLines = Get-Content $pidFile -ErrorAction SilentlyContinue
        if ($pidLines -and $pidLines.Count -ge 4 -and ($pidLines[3].Trim() -match '^\d+$')) {
            $activePort = [int]$pidLines[3].Trim()
        }
    }

    & (Join-Path $pgBin "pg_isready.exe") -h 127.0.0.1 -p $activePort -U postgres -q
    if ($LASTEXITCODE -ne 0) {
        $activePort = Find-BindablePort -Preferred $Port
        Write-SetupLog "Starting PostgreSQL 16 via pg_ctl.exe on 127.0.0.1:$activePort..."
        $ctlOut = Join-Path $dataBase "pg_ctl.out.log"
        $ctlErr = Join-Path $dataBase "pg_ctl.err.log"
        $pgCtlProc = Start-Process -FilePath (Join-Path $pgBin "pg_ctl.exe") `
            -ArgumentList @("-D", "`"$dataDir`"", "-l", "`"$logFile`"", "-o", "`"-h 127.0.0.1 -p $activePort`"", "-w", "-t", "25", "start") `
            -WindowStyle Hidden `
            -RedirectStandardOutput $ctlOut `
            -RedirectStandardError $ctlErr `
            -Wait -PassThru
        $startCode = $pgCtlProc.ExitCode
        if ($startCode -ne 0) {
            if (Test-Path $ctlOut) { Get-Content $ctlOut -Tail 25 | Add-Content -Path $setupLog -ErrorAction SilentlyContinue }
            if (Test-Path $ctlErr) { Get-Content $ctlErr -Tail 25 | Add-Content -Path $setupLog -ErrorAction SilentlyContinue }
            if (Test-Path $logFile) {
                Get-Content $logFile -Tail 25 | Add-Content -Path $setupLog -ErrorAction SilentlyContinue
            }
            Write-SetupLog "ERROR: pg_ctl.exe start failed with exit code $startCode"
            exit $startCode
        }
        $startedHere = $true
    }

    $env:PGPASSWORD = "injezly_local"
    $exists = (& (Join-Path $pgBin "psql.exe") -h 127.0.0.1 -p $activePort -U postgres -d postgres -tAc "SELECT 1 FROM pg_database WHERE datname='injezly_cafe'") | Out-String
    if ($exists.Trim() -ne "1") {
        Write-SetupLog "Creating database injezly_cafe..."
        & (Join-Path $pgBin "createdb.exe") -h 127.0.0.1 -p $activePort -U postgres injezly_cafe *>> $setupLog
        if ($LASTEXITCODE -ne 0) {
            Write-SetupLog "ERROR: createdb.exe failed with exit code $LASTEXITCODE"
            exit $LASTEXITCODE
        }
    }

    $envPath = Join-Path $dataBase ".env"
    Update-EnvDatabaseUrl -EnvPath $envPath -ActivePort $activePort

    Write-SetupLog "Bundled PostgreSQL 16 ready at $dataDir (port $activePort, database injezly_cafe)."
} finally {
    if ($StopAfterInit -and $startedHere) {
        Write-SetupLog "Stopping temporary PostgreSQL instance cleanly after setup init..."
        & (Join-Path $pgBin "pg_ctl.exe") -D $dataDir -m fast -w -t 10 stop | Out-Null
    }
}
