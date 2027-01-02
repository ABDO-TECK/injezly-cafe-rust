param(
    [Parameter(Mandatory = $true)]
    [string]$PlanPath
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $PlanPath)) {
    throw "Update apply plan not found: $PlanPath"
}

$plan = Get-Content -Path $PlanPath -Raw -Encoding UTF8 | ConvertFrom-Json
$logPath = [string]$plan.log_path
$logDir = Split-Path -Parent $logPath
if (-not [string]::IsNullOrWhiteSpace($logDir)) {
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
}

function Write-UpdateLog([string]$msg) {
    $line = "$(Get-Date -Format 's') $msg"
    Add-Content -Path $logPath -Value $line -ErrorAction SilentlyContinue
}

Write-UpdateLog "=== Starting apply-update for target $($plan.target_version) (parent PID $($plan.parent_pid)) ==="

# 1. Wait cleanly for parent process to exit
if ($plan.parent_pid -and ([int]$plan.parent_pid -gt 0)) {
    for ($i = 0; $i -lt 50; $i++) {
        $p = Get-Process -Id ([int]$plan.parent_pid) -ErrorAction SilentlyContinue
        if (-not $p) { break }
        Start-Sleep -Milliseconds 500
    }
}

$targetDir = [string]$plan.target_dir
$normalizedTargetDir = [System.IO.Path]::GetFullPath($targetDir).TrimEnd('\', '/') + '\'

function Test-InsideTargetDir([string]$candidatePath) {
    $full = [System.IO.Path]::GetFullPath($candidatePath)
    return $full.StartsWith($normalizedTargetDir, [System.StringComparison]::OrdinalIgnoreCase)
}
# Force stop any leftover app executables inside target_dir if still lingering
Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
    $_.ExecutablePath -and $_.ExecutablePath.StartsWith($targetDir, [System.StringComparison]::OrdinalIgnoreCase)
} | ForEach-Object {
    Write-UpdateLog "Stopping lingering process $($_.Name) (PID $($_.ProcessId))..."
    Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 600

$stagedFilesDir = [string]$plan.staged_files_dir
$rollbackDir = [string]$plan.rollback_dir
$deleteListPath = [string]$plan.delete_list_path
$relaunchExe = [string]$plan.relaunch_exe

if (-not (Test-Path $stagedFilesDir)) {
    Write-UpdateLog "ERROR: staged_files_dir missing: $stagedFilesDir"
    exit 1
}

$deleteList = @()
if (-not [string]::IsNullOrWhiteSpace($deleteListPath) -and (Test-Path $deleteListPath)) {
    $parsed = Get-Content -Path $deleteListPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($parsed) {
        $deleteList = @($parsed)
    }
}

$stagedFiles = Get-ChildItem -Path $stagedFilesDir -Recurse -File

# 2. Backup existing files before touching target_dir
New-Item -ItemType Directory -Force -Path $rollbackDir | Out-Null
$touchedRelPaths = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)

foreach ($f in $stagedFiles) {
    $rel = $f.FullName.Substring($stagedFilesDir.Length).TrimStart('\', '/')
    $null = $touchedRelPaths.Add($rel)
}
foreach ($rel in $deleteList) {
    if (-not [string]::IsNullOrWhiteSpace($rel)) {
        $null = $touchedRelPaths.Add(($rel -replace '/', '\').TrimStart('\'))
    }
}

foreach ($rel in $touchedRelPaths) {
    $existing = Join-Path $targetDir $rel
    if (Test-Path $existing) {
        $bak = Join-Path $rollbackDir $rel
        $bakParent = Split-Path -Parent $bak
        if (-not [string]::IsNullOrWhiteSpace($bakParent)) {
            New-Item -ItemType Directory -Force -Path $bakParent | Out-Null
        }
        Copy-Item -Path $existing -Destination $bak -Force
    }
}
Write-UpdateLog "Rollback snapshot created for $($touchedRelPaths.Count) path(s)."

# 3. Apply staged files + deletions atomically with rollback on failure
try {
    foreach ($f in $stagedFiles) {
        $rel = $f.FullName.Substring($stagedFilesDir.Length).TrimStart('\', '/')
        $dest = Join-Path $targetDir $rel
        if (-not (Test-InsideTargetDir $dest)) {
            Write-UpdateLog "WARNING: Refused copy outside target_dir: $rel"
            continue
        }
        $destParent = Split-Path -Parent $dest
        if (-not [string]::IsNullOrWhiteSpace($destParent)) {
            New-Item -ItemType Directory -Force -Path $destParent | Out-Null
        }
        $copied = $false
        for ($attempt = 0; $attempt -lt 5; $attempt++) {
            try {
                Copy-Item -Path $f.FullName -Destination $dest -Force
                $copied = $true
                break
            } catch {
                Start-Sleep -Milliseconds 400
            }
        }
        if (-not $copied) {
            throw "Failed copying staged file $rel -> $dest"
        }
        Write-UpdateLog "Updated: $rel"
    }

    foreach ($rel in $deleteList) {
        if ([string]::IsNullOrWhiteSpace($rel)) { continue }
        $cleanRel = ($rel -replace '/', '\').TrimStart('\')
        $victim = Join-Path $targetDir $cleanRel
        if (-not (Test-InsideTargetDir $victim)) {
            Write-UpdateLog "WARNING: Refused delete outside target_dir: $cleanRel"
            continue
        }
        if (Test-Path $victim) {
            Remove-Item -Path $victim -Force -ErrorAction SilentlyContinue
            Write-UpdateLog "Removed obsolete file: $cleanRel"
        }
    }

    Write-UpdateLog "Update to $($plan.target_version) completed successfully."
    $stagedRoot = Split-Path -Parent $stagedFilesDir
    if (Test-Path $stagedRoot) {
        Remove-Item -Path $stagedRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
} catch {
    Write-UpdateLog "ERROR during update apply: $($_.Exception.Message). Rolling back..."
    if (Test-Path $rollbackDir) {
        Get-ChildItem -Path $rollbackDir -Recurse -File | ForEach-Object {
            $rel = $_.FullName.Substring($rollbackDir.Length).TrimStart('\', '/')
            $restoreDest = Join-Path $targetDir $rel
            $restoreParent = Split-Path -Parent $restoreDest
            if (-not [string]::IsNullOrWhiteSpace($restoreParent)) {
                New-Item -ItemType Directory -Force -Path $restoreParent | Out-Null
            }
            Copy-Item -Path $_.FullName -Destination $restoreDest -Force -ErrorAction SilentlyContinue
        }
    }
    Write-UpdateLog "Rollback finished."
}

# 4. Relaunch application cleanly under user session
if (-not [string]::IsNullOrWhiteSpace($relaunchExe) -and (Test-Path $relaunchExe)) {
    Write-UpdateLog "Relaunching $relaunchExe via explorer.exe..."
    Start-Process -FilePath "explorer.exe" -ArgumentList "`"$relaunchExe`""
}
