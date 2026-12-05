param(
    [string]$Version = "0.2.0-beta.2",
    [string]$PgZipCachePath = "",
    [string]$VcRedistCachePath = ""
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$installerDir = $PSScriptRoot
$stagingDir = Join-Path $installerDir "staging"
$prereqsDir = Join-Path $installerDir "prereqs"
$tmpPgExtract = Join-Path $installerDir "tmp_pg_extract"
$tmpSmokeRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("injezly_pg_smoke_" + [System.Guid]::NewGuid().ToString("N"))

$desktopBin = Join-Path $repoRoot "target\release\cafe-desktop.exe"
$serverBin = Join-Path $repoRoot "target\release\cafe-server.exe"
$webDist = Join-Path $repoRoot "web\dist"

foreach ($req in @($desktopBin, $serverBin, (Join-Path $webDist "index.html"))) {
    if (-not (Test-Path $req)) {
        throw "Required build artifact missing: $req"
    }
}

Write-Host "[1/6] Preparing clean staging directory..."
Remove-Item $stagingDir -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item $tmpPgExtract -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item $tmpSmokeRoot -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stagingDir, $prereqsDir, $tmpSmokeRoot, (Join-Path $stagingDir "web\dist"), (Join-Path $stagingDir "scripts") | Out-Null

Copy-Item $desktopBin (Join-Path $stagingDir "InjezlyCafe.exe") -Force
Copy-Item $serverBin (Join-Path $stagingDir "cafe-server.exe") -Force
Copy-Item (Join-Path $webDist "*") (Join-Path $stagingDir "web\dist") -Recurse -Force
Copy-Item (Join-Path $installerDir "scripts\*.ps1") (Join-Path $stagingDir "scripts") -Force

Write-Host "[2/6] Staging app-local MSVC runtime DLLs..."
$vcDlls = @(
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "concrt140.dll"
)
$sys32 = Join-Path $env:WINDIR "System32"
foreach ($dll in $vcDlls) {
    $src = Join-Path $sys32 $dll
    if (Test-Path $src) {
        Copy-Item $src (Join-Path $stagingDir $dll) -Force
    }
}

Write-Host "[3/6] Acquiring and slimming PostgreSQL 16.16 runtime..."
$pgZipPath = if (-not [string]::IsNullOrWhiteSpace($PgZipCachePath)) {
    $PgZipCachePath
} else {
    Join-Path $installerDir "tmp_postgresql-16.16-3-windows-x64.zip"
}
$pgZipParent = Split-Path -Parent $pgZipPath
if (-not [string]::IsNullOrWhiteSpace($pgZipParent)) {
    New-Item -ItemType Directory -Force -Path $pgZipParent | Out-Null
}

if (-not (Test-Path $pgZipPath) -or (Get-Item $pgZipPath).Length -lt 100MB) {
    $pgUrl = "https://get.enterprisedb.com/postgresql/postgresql-16.16-3-windows-x64-binaries.zip"
    Write-Host "Downloading $pgUrl -> $pgZipPath"
    curl.exe -fL --http1.1 --ssl-no-revoke --retry 5 -o $pgZipPath $pgUrl
    if ($LASTEXITCODE -ne 0) {
        throw "Failed downloading PostgreSQL 16.16 binaries"
    }
} else {
    Write-Host "Using cached PostgreSQL archive: $pgZipPath"
}

New-Item -ItemType Directory -Force -Path $tmpPgExtract | Out-Null
tar.exe -xf $pgZipPath -C $tmpPgExtract
if ($LASTEXITCODE -ne 0) {
    throw "Failed extracting PostgreSQL archive"
}

$rawPg = Join-Path $tmpPgExtract "pgsql"
$dstPg = Join-Path $stagingDir "pgsql"
$dstBin = Join-Path $dstPg "bin"
$dstLib = Join-Path $dstPg "lib"
$dstShare = Join-Path $dstPg "share"
New-Item -ItemType Directory -Force -Path $dstBin, $dstLib, $dstShare | Out-Null

$keepExes = @(
    "postgres.exe",
    "initdb.exe",
    "pg_ctl.exe",
    "pg_isready.exe",
    "createdb.exe",
    "psql.exe",
    "pg_dump.exe",
    "pg_restore.exe"
)
foreach ($exe in $keepExes) {
    Copy-Item (Join-Path $rawPg "bin\$exe") (Join-Path $dstBin $exe) -Force
}
Get-ChildItem (Join-Path $rawPg "bin") -Filter "*.dll" -File |
    Where-Object { $_.Name -notlike "wx*" } |
    ForEach-Object { Copy-Item $_.FullName (Join-Path $dstBin $_.Name) -Force }

foreach ($dll in $vcDlls) {
    $src = Join-Path $sys32 $dll
    if (Test-Path $src) {
        Copy-Item $src (Join-Path $dstBin $dll) -Force
    }
}

Get-ChildItem (Join-Path $rawPg "lib") -Filter "*.dll" -File |
    ForEach-Object { Copy-Item $_.FullName (Join-Path $dstLib $_.Name) -Force }

Get-ChildItem (Join-Path $rawPg "share") -File |
    ForEach-Object { Copy-Item $_.FullName (Join-Path $dstShare $_.Name) -Force }
foreach ($dir in @("extension", "timezone", "timezonesets", "tsearch_data")) {
    $srcSub = Join-Path $rawPg "share\$dir"
    if (Test-Path $srcSub) {
        Copy-Item $srcSub (Join-Path $dstShare $dir) -Recurse -Force
    }
}

Remove-Item $tmpPgExtract -Recurse -Force -ErrorAction SilentlyContinue

Write-Host "[4/6] Running end-to-end smoke test (slimmed PostgreSQL 16 + cafe-server.exe)..."
$tmpSmokeData = Join-Path $tmpSmokeRoot "pgdata"
$smokePwFile = Join-Path $tmpSmokeRoot "pw.txt"
$smokePgOut = Join-Path $tmpSmokeRoot "pg.out.log"
$smokePgErr = Join-Path $tmpSmokeRoot "pg.err.log"
$smokeSrvOut = Join-Path $tmpSmokeRoot "srv.out.log"
$smokeSrvErr = Join-Path $tmpSmokeRoot "srv.err.log"
$smokePort = 55439
$smokeHttpPort = 18089
$smokePgProc = $null
$smokeSrvProc = $null

$env:LC_ALL = "C"
$env:PGCLIENTENCODING = "UTF8"
[System.IO.File]::WriteAllText($smokePwFile, "injezly_local", [System.Text.Encoding]::ASCII)

& (Join-Path $dstBin "initdb.exe") -D $tmpSmokeData -U postgres --pwfile="$smokePwFile" -E UTF8 --locale=C -A scram-sha-256
if ($LASTEXITCODE -ne 0) { throw "Smoke test initdb.exe failed" }
Remove-Item $smokePwFile -Force -ErrorAction SilentlyContinue

try {
    $smokePgProc = Start-Process -FilePath (Join-Path $dstBin "postgres.exe") `
        -ArgumentList @("-D", "`"$tmpSmokeData`"", "-h", "127.0.0.1", "-p", "$smokePort") `
        -WindowStyle Hidden `
        -RedirectStandardOutput $smokePgOut `
        -RedirectStandardError $smokePgErr `
        -PassThru

    $pgReady = $false
    for ($i = 0; $i -lt 30; $i++) {
        & (Join-Path $dstBin "pg_isready.exe") -h 127.0.0.1 -p $smokePort -U postgres -q
        if ($LASTEXITCODE -eq 0) {
            $pgReady = $true
            break
        }
        if ($smokePgProc.HasExited) {
            throw "Smoke test postgres.exe exited early with code $($smokePgProc.ExitCode)"
        }
        Start-Sleep -Milliseconds 500
    }
    if (-not $pgReady) { throw "Smoke test timed out waiting for postgres.exe" }

    $env:PGPASSWORD = "injezly_local"
    & (Join-Path $dstBin "createdb.exe") -h 127.0.0.1 -p $smokePort -U postgres injezly_cafe
    if ($LASTEXITCODE -ne 0) { throw "Smoke test createdb failed" }

    $q = (& (Join-Path $dstBin "psql.exe") -h 127.0.0.1 -p $smokePort -U postgres -d injezly_cafe -tAc "SELECT 1") | Out-String
    if ($q.Trim() -ne "1") { throw "Smoke test query SELECT 1 returned '$q'" }

    # Boot staged cafe-server.exe against this live scram-sha-256 cluster to prove migrations + health
    $prevDbUrl = $env:DATABASE_URL
    $prevHost = $env:APP_HOST
    $prevPort = $env:APP_PORT
    $prevEnv = $env:APP_ENV
    $prevStatic = $env:STATIC_DIR

    $env:DATABASE_URL = "postgres://postgres:injezly_local@127.0.0.1:$smokePort/injezly_cafe"
    $env:APP_HOST = "127.0.0.1"
    $env:APP_PORT = "$smokeHttpPort"
    $env:APP_ENV = "development"
    $env:STATIC_DIR = (Join-Path $stagingDir "web\dist")

    $smokeSrvProc = Start-Process -FilePath (Join-Path $stagingDir "cafe-server.exe") `
        -WorkingDirectory $stagingDir `
        -WindowStyle Hidden `
        -RedirectStandardOutput $smokeSrvOut `
        -RedirectStandardError $smokeSrvErr `
        -PassThru

    $env:DATABASE_URL = $prevDbUrl
    $env:APP_HOST = $prevHost
    $env:APP_PORT = $prevPort
    $env:APP_ENV = $prevEnv
    $env:STATIC_DIR = $prevStatic

    $healthResp = $null
    for ($i = 0; $i -lt 30; $i++) {
        if ($smokeSrvProc.HasExited) {
            if (Test-Path $smokeSrvErr) { Get-Content $smokeSrvErr -Tail 40 }
            if (Test-Path $smokeSrvOut) { Get-Content $smokeSrvOut -Tail 40 }
            throw "Smoke test cafe-server.exe exited early with code $($smokeSrvProc.ExitCode)"
        }
        try {
            $healthResp = Invoke-RestMethod -Uri "http://127.0.0.1:$smokeHttpPort/api/v1/health" -TimeoutSec 2
            break
        } catch {
            Start-Sleep -Milliseconds 500
        }
    }
    if (-not $healthResp) { throw "Smoke test cafe-server.exe did not respond on /api/v1/health" }
    if ($healthResp.database -ne "connected") {
        throw "Smoke test /api/v1/health database expected 'connected', got '$($healthResp.database)' (error: $($healthResp.database_error))"
    }
    if ($healthResp.version -ne $Version) {
        throw "Smoke test /api/v1/health version expected '$Version', got '$($healthResp.version)'"
    }

    $actResp = Invoke-RestMethod -Uri "http://127.0.0.1:$smokeHttpPort/api/v1/system/activation" -TimeoutSec 2
    if (-not $actResp.activated) {
        throw "Smoke test expected dev auto-activation to succeed"
    }

    Write-Host "End-to-end Windows bundle smoke test PASSED (PG16 scram-sha-256 + migrations + /api/v1/health database=connected + version=$Version)."
} finally {
    if ($smokeSrvProc -and -not $smokeSrvProc.HasExited) {
        Stop-Process -Id $smokeSrvProc.Id -Force -ErrorAction SilentlyContinue
        $smokeSrvProc.WaitForExit(3000) | Out-Null
    }
    & (Join-Path $dstBin "pg_ctl.exe") -D $tmpSmokeData -m fast stop | Out-Null
    if ($smokePgProc -and -not $smokePgProc.HasExited) {
        $smokePgProc.WaitForExit(3000) | Out-Null
        if (-not $smokePgProc.HasExited) {
            $smokePgProc.Kill()
        }
    }
    Remove-Item $tmpSmokeRoot -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "[5/6] Acquiring Visual C++ 2015-2022 Redistributable (x64)..."
$vcRedistStaged = Join-Path $prereqsDir "vc_redist.x64.exe"
if (-not [string]::IsNullOrWhiteSpace($VcRedistCachePath) -and (Test-Path $VcRedistCachePath) -and (Get-Item $VcRedistCachePath).Length -gt 10MB) {
    Write-Host "Using cached vc_redist.x64.exe: $VcRedistCachePath"
    Copy-Item $VcRedistCachePath $vcRedistStaged -Force
} elseif (-not (Test-Path $vcRedistStaged) -or (Get-Item $vcRedistStaged).Length -lt 10MB) {
    $vcUrl = "https://aka.ms/vs/17/release/vc_redist.x64.exe"
    Write-Host "Downloading $vcUrl -> $vcRedistStaged"
    curl.exe -fL --http1.1 --ssl-no-revoke --retry 5 -o $vcRedistStaged $vcUrl
    if ($LASTEXITCODE -ne 0) {
        throw "Failed downloading vc_redist.x64.exe"
    }
    if (-not [string]::IsNullOrWhiteSpace($VcRedistCachePath)) {
        $vcParent = Split-Path -Parent $VcRedistCachePath
        if (-not [string]::IsNullOrWhiteSpace($vcParent)) {
            New-Item -ItemType Directory -Force -Path $vcParent | Out-Null
        }
        Copy-Item $vcRedistStaged $VcRedistCachePath -Force
    }
}

Write-Host "[6/6] Downloading Microsoft Edge WebView2 Evergreen Bootstrapper..."
$wv2Path = Join-Path $prereqsDir "MicrosoftEdgeWebview2Setup.exe"
if (-not (Test-Path $wv2Path) -or (Get-Item $wv2Path).Length -lt 500KB) {
    $wv2Url = "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
    curl.exe -fL --http1.1 --ssl-no-revoke --retry 5 -o $wv2Path $wv2Url
    if ($LASTEXITCODE -ne 0) {
        throw "Failed downloading WebView2 bootstrapper"
    }
}

$totalBytes = (Get-ChildItem $stagingDir -Recurse -File | Measure-Object Length -Sum).Sum
$pgBytes = (Get-ChildItem $dstPg -Recurse -File | Measure-Object Length -Sum).Sum
Write-Host ("Bundle staging ready for v{0}: app_total={1:N2} MB (slimmed PostgreSQL={2:N2} MB)" -f $Version, ($totalBytes / 1MB), ($pgBytes / 1MB))
