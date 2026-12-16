<#
.SYNOPSIS
    Builds a clean Release of Rusty Notepad (`RustyNotepad.exe`), standalone Setup (`RustyNotepadSetup.exe`),
    Portable ZIP, Source ZIP, automated install/upgrade/uninstall/portable verification, and SHA-256 checksums.
#>
param(
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version = '1.1.0',
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
$PackageVersion = (Select-String -Path (Join-Path $RepoRoot 'Cargo.toml') -Pattern '^version = "([^"]+)"').Matches.Groups[1].Value
if ($Version -ne $PackageVersion) { throw "Release version must match Cargo.toml ($PackageVersion)" }
$OutDir = Join-Path $PSScriptRoot "v$Version"
$StagingDir = Join-Path $PSScriptRoot 'staging\payload'
$PortableDir = Join-Path $PSScriptRoot 'staging\portable'
$SourceStageDir = Join-Path $PSScriptRoot 'staging\source'

Push-Location $RepoRoot
try {
    if (-not $SkipTests) {
        Write-Host '[1/8] Running clean workspace tests, bridge tests, catalog checks, clippy, and fmt...'
        cargo test --workspace --offline
        if ($LASTEXITCODE -ne 0) { throw 'Workspace tests failed' }
        cargo test --manifest-path tests\features\bridge\Cargo.toml --locked --offline
        if ($LASTEXITCODE -ne 0) { throw 'Bridge tests failed' }
        py -X utf8 tests\features\check_catalogs.py
        if ($LASTEXITCODE -ne 0) { throw 'Catalog check failed' }
        py -X utf8 tests\features\check_search_cases.py
        if ($LASTEXITCODE -ne 0) { throw 'Search cases check failed' }
        cargo clippy --workspace --all-targets --offline -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw 'Workspace clippy failed' }
        cargo fmt --all -- --check
        if ($LASTEXITCODE -ne 0) { throw 'Workspace fmt check failed' }
    }

    Write-Host '[2/8] Building Release RustyNotepad.exe...'
    cargo build --release --offline -p notepad-app --bin RustyNotepad
    if ($LASTEXITCODE -ne 0) { throw 'Release build of RustyNotepad failed' }
    $AppExe = Join-Path $RepoRoot 'target\release\RustyNotepad.exe'
    if (-not (Test-Path $AppExe)) { throw "Missing $AppExe" }

    Write-Host '[3/8] Testing and building Release uninstall.exe...'
    Push-Location (Join-Path $PSScriptRoot 'installer')
    try {
        cargo test --offline
        if ($LASTEXITCODE -ne 0) { throw 'Installer tests failed' }
        cargo clippy --all-targets --offline -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw 'Installer clippy failed' }
        cargo build --release --offline --bin uninstall
        if ($LASTEXITCODE -ne 0) { throw 'Release build of uninstall.exe failed' }
    } finally {
        Pop-Location
    }
    $UninstallExe = Join-Path $PSScriptRoot 'installer\target\release\uninstall.exe'

    Write-Host '[4/8] Preparing staging payload and portable bundle...'
    Remove-Item $StagingDir, $PortableDir, $SourceStageDir, $OutDir -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Path (Join-Path $StagingDir 'locales') -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $PortableDir 'locales') -Force | Out-Null
    New-Item -ItemType Directory -Path $OutDir -Force | Out-Null

    Copy-Item $AppExe (Join-Path $StagingDir 'RustyNotepad.exe')
    Copy-Item $UninstallExe (Join-Path $StagingDir 'uninstall.exe')
    Copy-Item (Join-Path $RepoRoot 'locales\*.json') (Join-Path $StagingDir 'locales\')

    Copy-Item $AppExe (Join-Path $PortableDir 'RustyNotepad.exe')
    Copy-Item (Join-Path $RepoRoot 'locales\*.json') (Join-Path $PortableDir 'locales\')
    Set-Content -Path (Join-Path $PortableDir 'portable.flag') -Value 'portable' -Encoding ASCII

    foreach ($doc in @('LICENSE.txt', 'SHORTCUTS.md', 'CHANGELOG.md', 'KNOWN_ISSUES.md')) {
        $srcDoc = Join-Path $PSScriptRoot $doc
        if (Test-Path $srcDoc) {
            Copy-Item $srcDoc (Join-Path $StagingDir $doc)
            Copy-Item $srcDoc (Join-Path $PortableDir $doc)
            Copy-Item $srcDoc (Join-Path $OutDir $doc)
        }
    }
    if (Test-Path (Join-Path $RepoRoot 'README.md')) {
        Copy-Item (Join-Path $RepoRoot 'README.md') (Join-Path $StagingDir 'README.md')
        Copy-Item (Join-Path $RepoRoot 'README.md') (Join-Path $PortableDir 'README.md')
        Copy-Item (Join-Path $RepoRoot 'README.md') (Join-Path $OutDir 'README.md')
    }
    if (Test-Path (Join-Path $RepoRoot 'docs\comparison.md')) {
        Copy-Item (Join-Path $RepoRoot 'docs\comparison.md') (Join-Path $OutDir 'COMPARISON.md')
    }

    Write-Host '[5/8] Building standalone RustyNotepadSetup.exe with embedded payload...'
    $env:RUSTY_SETUP_PAYLOAD_DIR = $StagingDir
    $env:RUSTY_APP_VERSION = $Version
    Push-Location (Join-Path $PSScriptRoot 'installer')
    try {
        cargo build --release --offline --bin RustyNotepadSetup
        if ($LASTEXITCODE -ne 0) { throw 'Release build of RustyNotepadSetup.exe failed' }
    } finally {
        Remove-Item Env:\RUSTY_SETUP_PAYLOAD_DIR -ErrorAction SilentlyContinue
        Remove-Item Env:\RUSTY_APP_VERSION -ErrorAction SilentlyContinue
        Pop-Location
    }

    Write-Host '[6/8] Packaging release binaries, portable ZIP, and clean source archive...'
    $SetupOut = Join-Path $OutDir "RustyNotepadSetup-v$Version-win64.exe"
    $ExeOut = Join-Path $OutDir 'RustyNotepad.exe'
    $ZipOut = Join-Path $OutDir "RustyNotepad-v$Version-win64-portable.zip"
    $SrcZipOut = Join-Path $OutDir "RustyNotepad-v$Version-source.zip"

    Copy-Item (Join-Path $PSScriptRoot 'installer\target\release\RustyNotepadSetup.exe') $SetupOut
    Copy-Item $AppExe $ExeOut
    Compress-Archive -Path (Join-Path $PortableDir '*') -DestinationPath $ZipOut -Force

    New-Item -ItemType Directory -Path $SourceStageDir -Force | Out-Null
    foreach ($rootFile in @('Cargo.toml', 'Cargo.lock', '.gitignore', 'README.md', 'LICENSE')) {
        $p = Join-Path $RepoRoot $rootFile
        if (Test-Path $p) { Copy-Item $p (Join-Path $SourceStageDir $rootFile) }
    }
    foreach ($dirName in @('contracts', 'docs', 'integration', 'locales', 'src', 'tests', 'design', 'benchmarks')) {
        $srcPath = Join-Path $RepoRoot $dirName
        if (Test-Path $srcPath) {
            robocopy $srcPath (Join-Path $SourceStageDir $dirName) /E /XD target /NFL /NDL /NJH /NJS /NC /NS | Out-Null
            if ($LASTEXITCODE -ge 8) { throw "robocopy failed for $dirName ($LASTEXITCODE)" }
        }
    }
    robocopy (Join-Path $RepoRoot 'release') (Join-Path $SourceStageDir 'release') /E /XD target staging "v*" /NFL /NDL /NJH /NJS /NC /NS | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed for release ($LASTEXITCODE)" }
    Compress-Archive -Path (Join-Path $SourceStageDir '*') -DestinationPath $SrcZipOut -Force

    function Invoke-GuiExe {
        param([string]$ExePath, [string[]]$ArgList)
        $quoted = $ArgList | ForEach-Object {
            if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
        }
        $proc = Start-Process -WindowStyle Hidden -FilePath $ExePath -ArgumentList ($quoted -join ' ') -Wait -PassThru
        return $proc.ExitCode
    }

    Write-Host '[7/8] Verifying silent Install -> Launch -> Upgrade -> Uninstall AND Portable mode...'
    $VerifyDir = Join-Path $PSScriptRoot "staging\rusty-release-verify-$PID"
    $PortVerifyDir = Join-Path $PSScriptRoot "staging\rusty-portable-verify-$PID"
    Remove-Item $VerifyDir, $PortVerifyDir -Recurse -Force -ErrorAction SilentlyContinue

    # 7a. Silent install
    $rc = Invoke-GuiExe $SetupOut @('/S', "/D=$VerifyDir", '/NO_REG=1')
    if ($rc -ne 0) { throw "Setup silent install failed: $rc" }
    $InstalledExe = Join-Path $VerifyDir 'RustyNotepad.exe'
    if (-not (Test-Path $InstalledExe)) { throw 'Installed RustyNotepad.exe missing' }

    # 7b. Run installed RustyNotepad.exe on Arabic filename with spaces
    $ArabicTestDir = Join-Path $VerifyDir 'مجلد فحص'
    New-Item -ItemType Directory -Path $ArabicTestDir -Force | Out-Null
    $UserNote = Join-Path $ArabicTestDir 'ملاحظة مستخدم.txt'
    Set-Content -Path $UserNote -Value 'ملاحظة مستخدم محفوظة — عَمّان' -Encoding UTF8
    $InstallProf = Join-Path $VerifyDir 'test_prof'
    $rc = Invoke-GuiExe $InstalledExe @('--smoke', '--lang=ar-SA', '--profile-dir', $InstallProf, $UserNote)
    if ($rc -ne 0) { throw "Installed RustyNotepad.exe smoke launch failed: $rc" }
    if (-not (Test-Path (Join-Path $InstallProf 'settings.json'))) { throw 'Installed app did not persist settings.json' }

    # 7c. Upgrade over existing install preserving user files
    $rc = Invoke-GuiExe $SetupOut @('/S', "/D=$VerifyDir", '/NO_REG=1')
    if ($rc -ne 0) { throw "Setup upgrade failed: $rc" }
    if ((Get-Content $UserNote -Raw -Encoding UTF8).Trim() -ne 'ملاحظة مستخدم محفوظة — عَمّان') {
        throw 'User file lost or altered on upgrade!'
    }

    # 7d. Silent uninstall removing app binaries while preserving user files
    $rc = Invoke-GuiExe (Join-Path $VerifyDir 'uninstall.exe') @('/S', "/D=$VerifyDir", '/NO_REG=1')
    if ($rc -ne 0) { throw "Uninstall failed: $rc" }
    Start-Sleep -Milliseconds 2500
    if (Test-Path $InstalledExe) { throw 'RustyNotepad.exe was not removed on uninstall' }
    if (-not (Test-Path $UserNote)) { throw 'User file was deleted by uninstall!' }

    # 7e. Portable mode verification (must write settings into adjacent data\ folder)
    Expand-Archive -Path $ZipOut -DestinationPath $PortVerifyDir -Force
    $PortExe = Join-Path $PortVerifyDir 'RustyNotepad.exe'
    if (-not (Test-Path (Join-Path $PortVerifyDir 'portable.flag'))) { throw 'portable.flag missing in portable ZIP' }
    $rc = Invoke-GuiExe $PortExe @('--smoke', '--lang=ar-SA', $UserNote)
    if ($rc -ne 0) { throw "Portable RustyNotepad.exe smoke launch failed: $rc" }
    if (-not (Test-Path (Join-Path $PortVerifyDir 'data\settings.json'))) {
        throw 'Portable mode did not isolate settings.json inside portable data\ folder!'
    }
    Remove-Item $VerifyDir, $PortVerifyDir -Recurse -Force -ErrorAction SilentlyContinue

    Write-Host '[8/8] Generating SHA256SUMS.txt and cleaning staging...'
    $Hashes = Get-ChildItem $OutDir -File | Sort-Object Name | ForEach-Object {
        $h = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$h  $($_.Name)"
    }
    $Hashes | Set-Content -Path (Join-Path $OutDir 'SHA256SUMS.txt') -Encoding ASCII
    Remove-Item (Join-Path $PSScriptRoot 'staging') -Recurse -Force -ErrorAction SilentlyContinue

    Write-Host "Release v$Version built and verified in: $OutDir"
    $Hashes | ForEach-Object { Write-Host "  $_" }
    $global:LASTEXITCODE = 0
} finally {
    Pop-Location
}
