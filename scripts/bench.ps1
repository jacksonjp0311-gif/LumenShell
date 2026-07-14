# LumenShell benchmarks — shell / cortex / optional PHI
# Usage:  powershell -File scripts\bench.ps1
# Writes: benchmarks\results.json + prints markdown table

$ErrorActionPreference = "Continue"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
if (-not (Test-Path "$Root\scripts\bench.ps1")) {
    $Root = (Get-Location).Path
}
Set-Location $Root

$env:PATH = "$env:USERPROFILE\.cargo\bin;" + $env:PATH
$Exe = Join-Path $Root "target\release\lumen.exe"
if (-not (Test-Path $Exe)) {
    Write-Host "Building release binary..."
    cargo build --release
}
if (-not (Test-Path $Exe)) {
    throw "lumen.exe not found"
}

$OutDir = Join-Path $Root "benchmarks"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

function Measure-MedianMs {
    param(
        [scriptblock]$Action,
        [int]$Warm = 1,
        [int]$Runs = 7
    )
    $prev = $ErrorActionPreference
    $ErrorActionPreference = "SilentlyContinue"
    try {
        for ($i = 0; $i -lt $Warm; $i++) { & $Action | Out-Null }
        $samples = @()
        for ($i = 0; $i -lt $Runs; $i++) {
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            & $Action | Out-Null
            $sw.Stop()
            $samples += $sw.Elapsed.TotalMilliseconds
        }
        $sorted = @($samples | Sort-Object)
        if ($sorted.Count -eq 0) { return 0 }
        $mid = [int][math]::Floor(($sorted.Count - 1) / 2)
        if ($sorted.Count % 2 -eq 0 -and $sorted.Count -ge 2) {
            return [math]::Round(($sorted[$mid] + $sorted[$mid + 1]) / 2.0, 2)
        }
        return [math]::Round([double]$sorted[$mid], 2)
    } finally {
        $ErrorActionPreference = $prev
    }
}

function Invoke-Lumen {
    param([string]$Cmd)
    # Prefer env override so we never persist "api off" into ~/.lumenshell/config.json
    $prev = $ErrorActionPreference
    $ErrorActionPreference = "SilentlyContinue"
    $env:LUMEN_BENCH = "1"
    try {
        # phi off for this process only — do NOT run `api off` (that saves config)
        $full = "phi off`n$Cmd"
        & $Exe -c $full 1>$null 2>$null
        return $LASTEXITCODE
    } finally {
        Remove-Item Env:LUMEN_BENCH -ErrorAction SilentlyContinue
        $ErrorActionPreference = $prev
    }
}

function Invoke-LumenRaw {
    param([string]$Cmd)
    $prev = $ErrorActionPreference
    $ErrorActionPreference = "SilentlyContinue"
    try {
        & $Exe -c $Cmd 1>$null 2>$null
        return $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prev
    }
}

$results = [ordered]@{}
$hostInfo = [ordered]@{
    os           = [System.Environment]::OSVersion.VersionString
    machine      = $env:COMPUTERNAME
    date_utc     = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    lumen_version = (& $Exe -V 2>$null | Out-String).Trim()
    binary_bytes = (Get-Item $Exe).Length
    binary_mb    = [math]::Round((Get-Item $Exe).Length / 1MB, 2)
}

Write-Host "=== LumenShell bench ===" -ForegroundColor Cyan
Write-Host "binary: $Exe ($($hostInfo.binary_mb) MB)"
Write-Host ""

# --- process / CLI ---
Write-Host "CLI / process..."
$results["version_flag_ms"] = Measure-MedianMs -Action { & $Exe -V 2>$null } -Warm 2 -Runs 9
$results["help_flag_ms"]    = Measure-MedianMs -Action { & $Exe -h 2>$null } -Warm 1 -Runs 7
$results["oneshot_echo_ms"] = Measure-MedianMs -Action { Invoke-Lumen "echo READY" } -Warm 1 -Runs 7
$results["oneshot_pwd_ms"]  = Measure-MedianMs -Action { Invoke-Lumen "pwd" } -Warm 1 -Runs 7
$results["oneshot_help_ms"] = Measure-MedianMs -Action { Invoke-Lumen "help" } -Warm 1 -Runs 5
$results["oneshot_pulse_ms"] = Measure-MedianMs -Action { Invoke-Lumen "pulse" } -Warm 1 -Runs 5
$results["oneshot_status_ms"] = Measure-MedianMs -Action { Invoke-Lumen "status" } -Warm 1 -Runs 5

# --- cortex (user-facing, watcher off) ---
Write-Host "Cortex commands..."
$tag = "bench-" + [guid]::NewGuid().ToString("N").Substring(0, 8)
$results["cortex_status_ms"] = Measure-MedianMs -Action { Invoke-Lumen "cortex status" } -Warm 1 -Runs 7
$results["cortex_list_ms"]   = Measure-MedianMs -Action { Invoke-Lumen "cortex" } -Warm 1 -Runs 7
$results["cortex_remember_ms"] = Measure-MedianMs -Action {
    Invoke-Lumen "cortex remember $tag latency probe note"
} -Warm 0 -Runs 5
$results["cortex_search_ms"] = Measure-MedianMs -Action {
    Invoke-Lumen "cortex search $tag"
} -Warm 1 -Runs 5

# multi-command path: remember + list in one process
$results["session_multi_cmd_ms"] = Measure-MedianMs -Action {
    Invoke-Lumen "echo a`npwd`ncortex status"
} -Warm 1 -Runs 5

# --- optional PHI (ollama) — separate so latency is honest ---
Write-Host "PHI / Ollama probe (optional)..."
$ollamaUp = $false
try {
    $null = Invoke-WebRequest -Uri "http://127.0.0.1:11434/api/tags" -TimeoutSec 1 -UseBasicParsing
    $ollamaUp = $true
} catch {
    $ollamaUp = $false
}
$results["ollama_reachable"] = $ollamaUp

if ($ollamaUp) {
    # Full oneshot with mind on — may take seconds (model dominates)
    try {
        $results["phi_manual_ms"] = Measure-MedianMs -Action {
            Invoke-LumenRaw "api ollama`nphi what is 2+2 in one short line"
        } -Warm 0 -Runs 2
    } catch {
        $results["phi_manual_ms"] = $null
        $results["phi_error"] = "$_"
    }
} else {
    $results["phi_manual_ms"] = $null
}

# --- cargo test wall time (if available) ---
Write-Host "cargo test..."
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$prev = $ErrorActionPreference
$ErrorActionPreference = "SilentlyContinue"
cargo test --quiet 1>$null 2>$null
$testCode = $LASTEXITCODE
$ErrorActionPreference = $prev
$sw.Stop()
$results["cargo_test_ms"] = [math]::Round($sw.Elapsed.TotalMilliseconds, 2)
$results["cargo_test_ok"] = ($testCode -eq 0)

# --- package ---
$payload = [ordered]@{
    meta    = $hostInfo
    results = $results
    notes   = @(
        "Shell timings use 'api off' so PHI/Ollama is not included.",
        "phi_manual_ms is end-to-end mind reply when Ollama is up (model latency dominates).",
        "Median of repeated runs after warm-up."
    )
}

$jsonPath = Join-Path $OutDir "results.json"
$payload | ConvertTo-Json -Depth 6 | Set-Content -Path $jsonPath -Encoding utf8

Write-Host ""
Write-Host "=== Results (median ms) ===" -ForegroundColor Green
$results.GetEnumerator() | ForEach-Object {
    "{0,-24} {1}" -f $_.Key, $_.Value
}
Write-Host ""
Write-Host "Wrote $jsonPath"
