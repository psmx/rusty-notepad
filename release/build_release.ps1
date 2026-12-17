param(
    [ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version = '1.2.0',
    [switch]$SkipTests,
    [string]$WixBin,
    [string]$SigningThumbprint = $env:RUSTY_SIGNING_THUMBPRINT
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    $declared = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"').Matches.Groups[1].Value
    if ($declared -ne $Version) { throw "Expected version $declared" }
    $stage = Join-Path $PSScriptRoot ("staging\" + [guid]::NewGuid())
    $payload = Join-Path $stage 'payload'
    $dist = Join-Path $PSScriptRoot "v$Version"
    New-Item -ItemType Directory -Force -Path $payload,$dist | Out-Null
    function Assert-Success([string]$step) {
        if ($LASTEXITCODE -ne 0) { throw "$step failed ($LASTEXITCODE)" }
    }
    function Set-ReleaseSignature([string]$file) {
        if (!$SigningThumbprint) { Write-Warning "Unsigned build $file"; return }
        $cert = Get-Item "Cert:\CurrentUser\My\$SigningThumbprint"
        if (!$cert.HasPrivateKey) { throw 'Missing signing key' }
        $signature = Set-AuthenticodeSignature -FilePath $file -Certificate $cert -HashAlgorithm SHA256 -TimestampServer 'http://timestamp.digicert.com'
        if ($signature.Status -ne 'Valid' -or !$signature.TimeStamperCertificate) { throw "Invalid signature or missing timestamp on $file" }
    }
    if (!$SkipTests) {
        cargo test --locked --workspace
        Assert-Success 'Workspace tests'
        cargo test --manifest-path tests/features/bridge/Cargo.toml --locked
        Assert-Success 'Bridge tests'
        py -X utf8 tests/features/check_catalogs.py
        Assert-Success 'Catalogs'
        py -X utf8 tests/features/check_search_cases.py
        Assert-Success 'Search cases'
        cargo clippy --workspace --all-targets --locked -- -D warnings
        Assert-Success 'Clippy'
        cargo fmt --all -- --check
        Assert-Success 'Formatting'
    }
    cargo build --locked --release -p notepad-app --bin RustyNotepad
    Assert-Success 'Build'
    $app = Join-Path $payload 'RustyNotepad.exe'
    Copy-Item target\release\RustyNotepad.exe $app
    if ([BitConverter]::ToUInt16([IO.File]::ReadAllBytes($app),[BitConverter]::ToInt32([IO.File]::ReadAllBytes($app),60)+4) -ne 0x8664) { throw 'This MSI targets x64' }
    Set-ReleaseSignature $app
    Copy-Item locales $payload -Recurse
    Copy-Item LICENSE-MIT,LICENSE-APACHE,THIRD-PARTY-NOTICES.md,release\SHORTCUTS.md,release\CHANGELOG.md,release\KNOWN_ISSUES.md $payload
    $exe = Join-Path $dist 'RustyNotepad.exe'
    Copy-Item $app $exe
    $zip = Join-Path $dist "RustyNotepad-v$Version-win64-portable.zip"
    $flag = Join-Path $payload 'portable.flag'
    Set-Content $flag 'portable' -Encoding ASCII
    Compress-Archive "$payload\*" $zip -Force
    $source = Join-Path $dist "RustyNotepad-v$Version-source.zip"
    git archive --format=zip "--output=$source" HEAD
    Assert-Success 'Source archive'
    if (!$WixBin) {
        $WixBin = Join-Path $stage 'wix'
        $tools = Join-Path $stage 'wix.zip'
        Invoke-WebRequest 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' -OutFile $tools -UseBasicParsing
        if ((Get-FileHash $tools).Hash -ne '6AC824E1642D6F7277D0ED7EA09411A508F6116BA6FAE0AA5F2C7DAA2FF43D31') { throw 'Unexpected WiX archive' }
        Expand-Archive $tools $WixBin
    }
    $license = (@('Rusty Notepad is available under either MIT or Apache 2.0 at your option.', '') + (Get-Content LICENSE-MIT,LICENSE-APACHE)) -join '\par '
    Set-Content "$payload\license.rtf" ("{\rtf1\ansi\fs18 " + $license + "}") -Encoding ASCII
    $msi = Join-Path $dist "RustyNotepad-v$Version-x64.msi"
    & "$WixBin\candle.exe" -nologo -arch x64 "-dVersion=$Version" "-dPayload=$payload" -out "$stage\app.wixobj" release\installer\Product.wxs
    Assert-Success 'WiX compile'
    & "$WixBin\light.exe" -nologo -ext "$WixBin\WixUIExtension.dll" -spdb -out $msi "$stage\app.wixobj"
    Assert-Success 'WiX link'
    Set-ReleaseSignature $msi
    $verify = Join-Path $stage 'verify'
    $proc = Start-Process msiexec.exe -ArgumentList "/a `"$msi`" /qn TARGETDIR=`"$verify`" /L*v `"$stage\extract.log`"" -WindowStyle Hidden -Wait -PassThru
    if ($proc.ExitCode) { throw "MSI extraction failed, see $stage\extract.log" }
    $installed = (Get-ChildItem $verify -Recurse -Filter RustyNotepad.exe).FullName
    if ((Get-FileHash $installed).Hash -ne (Get-FileHash $exe).Hash) { throw 'MSI content mismatch' }
    $env:RUSTY_DISABLE_UPDATES = '1'
    $smoke = Start-Process $installed -ArgumentList "--smoke --profile-dir `"$stage\profile`"" -WindowStyle Hidden -Wait -PassThru
    if ($smoke.ExitCode -or !(Test-Path "$stage\profile\settings.json")) { throw 'Smoke test failed' }
    Expand-Archive $zip "$stage\portable"
    $smoke = Start-Process "$stage\portable\RustyNotepad.exe" -ArgumentList '--smoke --lang=ar-SA' -WindowStyle Hidden -Wait -PassThru
    if ($smoke.ExitCode -or !(Test-Path "$stage\portable\data\settings.json")) { throw 'Portable smoke failed' }
    Get-FileHash $exe,$msi,$zip,$source | ForEach-Object {
        "$($_.Hash.ToLowerInvariant())  $(Split-Path $_.Path -Leaf)"
    } | Set-Content "$dist\SHA256SUMS.txt" -Encoding ASCII
    Write-Host "Verified artifacts in $dist"
} finally {
    Pop-Location
}
