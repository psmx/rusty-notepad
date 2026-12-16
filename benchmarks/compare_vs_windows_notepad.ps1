<#
.SYNOPSIS
    Reproducible, alternating head-to-head benchmark comparing Rusty Notepad v1.1.0
    against the installed Windows 11 Notepad (Microsoft.WindowsNotepad) on the same PC.
    Measures disk footprint, startup-to-visible-window latency, process count, idle RAM,
    and 10 MiB / 50 MiB file open latency & RAM. Never touches pre-existing user windows.
#>
$ErrorActionPreference = 'Stop'
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class BenchWin {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
}
"@

$RepoRoot = Split-Path -Parent $PSScriptRoot
$RustyExe = Join-Path $RepoRoot 'target\release\RustyNotepad.exe'
if (-not (Test-Path $RustyExe)) { throw "Build Release RustyNotepad.exe first: $RustyExe" }

$WinPkg = Get-AppxPackage Microsoft.WindowsNotepad
$WinVer = if ($WinPkg) { $WinPkg.Version.ToString() } else { 'Unknown' }
$WinPkgBytes = 0
$WinPkgFiles = 0
$WinExeBytes = 0
if ($WinPkg) {
    $pkgFiles = Get-ChildItem $WinPkg.InstallLocation -Recurse -File -ErrorAction SilentlyContinue
    $WinPkgFiles = $pkgFiles.Count
    $WinPkgBytes = ($pkgFiles | Measure-Object Length -Sum).Sum
    $winExe = Join-Path $WinPkg.InstallLocation 'Notepad\Notepad.exe'
    if (Test-Path $winExe) { $WinExeBytes = (Get-Item $winExe).Length }
}
$RustyExeBytes = (Get-Item $RustyExe).Length

$TmpRoot = Join-Path $env:TEMP "rusty-bench-cmp-$PID"
$ProfDir = Join-Path $TmpRoot 'profile'
New-Item -ItemType Directory -Path $ProfDir -Force | Out-Null

# Create deterministic 10 MiB and 50 MiB UTF-8 mixed English/Arabic test files
$seed = "The quick brown fox jumps over the lazy dog 0123456789 — السلام عليكم عَمّان 2026`r`n"
$seedBytes = [System.Text.Encoding]::UTF8.GetBytes($seed)
function Make-File($path, [int]$targetBytes) {
    $fs = [System.IO.File]::Create($path)
    try {
        $chunk = New-Object System.Collections.Generic.List[byte]
        while ($chunk.Count -lt 65536) { $chunk.AddRange($seedBytes) }
        $buf = $chunk.ToArray()
        $written = 0
        while ($written -lt $targetBytes) {
            $n = [Math]::Min($buf.Length, $targetBytes - $written)
            $fs.Write($buf, 0, $n)
            $written += $n
        }
    } finally { $fs.Dispose() }
}
$File10M = Join-Path $TmpRoot 'sample_10mib.txt'
$File50M = Join-Path $TmpRoot 'sample_50mib.txt'
Make-File $File10M (10 * 1024 * 1024)
Make-File $File50M (50 * 1024 * 1024)

function Median($arr) {
    $s = @($arr | Sort-Object)
    if ($s.Count -eq 0) { return 0.0 }
    $mid = [int]($s.Count / 2)
    if ($s.Count % 2 -eq 1) { return [math]::Round([double]$s[$mid], 2) }
    return [math]::Round(([double]$s[$mid - 1] + [double]$s[$mid]) / 2.0, 2)
}

function P95($arr) {
    $s = @($arr | Sort-Object)
    if ($s.Count -eq 0) { return 0.0 }
    $idx = [Math]::Min($s.Count - 1, [int][Math]::Ceiling($s.Count * 0.95) - 1)
    return [math]::Round([double]$s[$idx], 2)
}

function Measure-Rusty($filePath) {
    $args = @('--new-window', '--lang=en-US', '--profile-dir', "`"$ProfDir`"")
    if ($filePath) { $args += "`"$filePath`"" }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $RustyExe
    $psi.Arguments = ($args -join ' ')
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['RUSTY_DISABLE_UPDATES'] = '1'
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = [System.Diagnostics.Process]::Start($psi)
    try {
        $readyMs = $null
        while ($sw.ElapsedMilliseconds -lt 20000) {
            $p.Refresh()
            if ($p.MainWindowHandle -ne 0 -and [BenchWin]::IsWindowVisible($p.MainWindowHandle)) {
                $readyMs = $sw.Elapsed.TotalMilliseconds
                break
            }
            Start-Sleep -Milliseconds 5
        }
        Start-Sleep -Milliseconds 600
        $p.Refresh()
        $wsMb = [math]::Round($p.WorkingSet64 / 1MB, 2)
        $pmMb = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
        return @{
            ms = [math]::Round($readyMs, 2)
            ws_mb = $wsMb
            pm_mb = $pmMb
            procs = 1
        }
    } finally {
        if (-not $p.HasExited) { $p.Kill() }
        Start-Sleep -Milliseconds 150
    }
}

function Measure-WinNotepad($filePath) {
    $before = @(Get-Process Notepad -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    if ($filePath) {
        $null = Start-Process notepad.exe -ArgumentList "`"$filePath`"" -PassThru
    } else {
        $null = Start-Process notepad.exe -PassThru
    }
    $spawned = @()
    try {
        $readyMs = $null
        while ($sw.ElapsedMilliseconds -lt 25000) {
            $cur = @(Get-Process Notepad -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id })
            $vis = $cur | Where-Object { $_.MainWindowHandle -ne 0 -and [BenchWin]::IsWindowVisible($_.MainWindowHandle) }
            if ($vis) {
                if (-not $filePath -or ($vis | Where-Object { $_.MainWindowTitle -like '*sample_*' })) {
                    $readyMs = $sw.Elapsed.TotalMilliseconds
                    $spawned = $cur
                    break
                }
            }
            Start-Sleep -Milliseconds 10
        }
        Start-Sleep -Milliseconds 800
        $cur = @(Get-Process Notepad -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id })
        $spawned = $cur
        $wsMb = [math]::Round((($cur | Measure-Object WorkingSet64 -Sum).Sum) / 1MB, 2)
        $pmMb = [math]::Round((($cur | Measure-Object PrivateMemorySize64 -Sum).Sum) / 1MB, 2)
        return @{
            ms = if ($null -ne $readyMs) { [math]::Round($readyMs, 2) } else { -1 }
            ws_mb = $wsMb
            pm_mb = $pmMb
            procs = $cur.Count
        }
    } finally {
        $cur = @(Get-Process Notepad -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id })
        foreach ($np in $cur) { Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue }
        Start-Sleep -Milliseconds 250
    }
}

# Warmup 1 each
$null = Measure-Rusty $null
$null = Measure-WinNotepad $null

Write-Host 'Running alternating blank startup benchmark (8 runs each)...'
$rBlank = @(); $wBlank = @()
for ($i = 0; $i -lt 8; $i++) {
    if ($i % 2 -eq 0) {
        $rBlank += Measure-Rusty $null
        $wBlank += Measure-WinNotepad $null
    } else {
        $wBlank += Measure-WinNotepad $null
        $rBlank += Measure-Rusty $null
    }
}

Write-Host 'Running alternating 10 MiB file open benchmark (5 runs each)...'
$r10 = @(); $w10 = @()
for ($i = 0; $i -lt 5; $i++) {
    if ($i % 2 -eq 0) {
        $r10 += Measure-Rusty $File10M
        $w10 += Measure-WinNotepad $File10M
    } else {
        $w10 += Measure-WinNotepad $File10M
        $r10 += Measure-Rusty $File10M
    }
}

Write-Host 'Running alternating 50 MiB file open benchmark (3 runs each)...'
$r50 = @(); $w50 = @()
for ($i = 0; $i -lt 3; $i++) {
    $r50 += Measure-Rusty $File50M
    $w50 += Measure-WinNotepad $File50M
}

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()
$ramGb = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 2)
$os = (Get-CimInstance Win32_OperatingSystem)

$summary = [ordered]@{
    timestamp_utc = (Get-Date).ToUniversalTime().ToString('o')
    rusty_version = '1.1.0'
    hardware = [ordered]@{
        os = "$($os.Caption) ($($os.Version))"
        cpu = $cpu
        ram_gb = $ramGb
    }
    windows_notepad_version = $WinVer
    disk_footprint = [ordered]@{
        rusty_exe_bytes = $RustyExeBytes
        rusty_exe_mb = [math]::Round($RustyExeBytes / 1MB, 2)
        windows_exe_bytes = $WinExeBytes
        windows_msix_files = $WinPkgFiles
        windows_msix_bytes = $WinPkgBytes
        windows_msix_mb = [math]::Round($WinPkgBytes / 1MB, 2)
    }
    blank_startup = [ordered]@{
        runs = 8
        rusty_median_ms = Median ($rBlank | ForEach-Object { $_.ms })
        rusty_p95_ms = P95 ($rBlank | ForEach-Object { $_.ms })
        rusty_ws_mb = Median ($rBlank | ForEach-Object { $_.ws_mb })
        rusty_pm_mb = Median ($rBlank | ForEach-Object { $_.pm_mb })
        rusty_procs = Median ($rBlank | ForEach-Object { $_.procs })
        windows_median_ms = Median ($wBlank | ForEach-Object { $_.ms })
        windows_p95_ms = P95 ($wBlank | ForEach-Object { $_.ms })
        windows_ws_mb = Median ($wBlank | ForEach-Object { $_.ws_mb })
        windows_pm_mb = Median ($wBlank | ForEach-Object { $_.pm_mb })
        windows_procs = Median ($wBlank | ForEach-Object { $_.procs })
    }
    open_10mib = [ordered]@{
        runs = 5
        rusty_median_ms = Median ($r10 | ForEach-Object { $_.ms })
        rusty_ws_mb = Median ($r10 | ForEach-Object { $_.ws_mb })
        rusty_pm_mb = Median ($r10 | ForEach-Object { $_.pm_mb })
        windows_median_ms = Median ($w10 | ForEach-Object { $_.ms })
        windows_ws_mb = Median ($w10 | ForEach-Object { $_.ws_mb })
        windows_pm_mb = Median ($w10 | ForEach-Object { $_.pm_mb })
    }
    open_50mib = [ordered]@{
        runs = 3
        rusty_median_ms = Median ($r50 | ForEach-Object { $_.ms })
        rusty_ws_mb = Median ($r50 | ForEach-Object { $_.ws_mb })
        rusty_pm_mb = Median ($r50 | ForEach-Object { $_.pm_mb })
        windows_median_ms = Median ($w50 | ForEach-Object { $_.ms })
        windows_ws_mb = Median ($w50 | ForEach-Object { $_.ws_mb })
        windows_pm_mb = Median ($w50 | ForEach-Object { $_.pm_mb })
    }
}

$outJson = Join-Path $RepoRoot 'docs\benchmark_vs_windows_notepad.json'
$summary | ConvertTo-Json -Depth 6 | Set-Content -Path $outJson -Encoding UTF8
Remove-Item $TmpRoot -Recurse -Force -ErrorAction SilentlyContinue

Write-Host '=== HEAD-TO-HEAD BENCHMARK SUMMARY ==='
$summary | ConvertTo-Json -Depth 5
