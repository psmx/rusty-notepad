$ErrorActionPreference='Stop'
$root=Resolve-Path "$PSScriptRoot\..\.."
$folder=Join-Path $root 'design\proto_render'
$profile=Join-Path $env:TEMP 'neon-notepad-test-profile'
$frames=Join-Path $profile 'viewer'
cargo build --offline --locked --release --manifest-path "$folder\Cargo.toml"
if($LASTEXITCODE){throw 'Build failed'}
function Invoke-ViewportProbe([string]$filename,[string[]]$options){
    $lines=& "$folder\target\release\viewer.exe" --profile-dir $profile @options
    if($LASTEXITCODE){throw "Viewer failed $filename"}
    $rows=@($lines | ConvertFrom-Csv)
    if($rows.Count -ne 25){throw "Incomplete $filename"}
    $lines | Set-Content "$folder\$filename.csv" -Encoding ascii
    return $rows
}
$reference=Invoke-ViewportProbe baseline16k @('--baseline')
$sample=Invoke-ViewportProbe frames @()
Add-Type -AssemblyName System.Drawing
for($i=0;$i -lt $sample.Count;$i++){
    $r=$sample[$i]
    $key="$($r.case)-$($r.frame)"
    if($r.case -ne $reference[$i].case -or $r.frame -ne $reference[$i].frame -or [int]$r.points -lt 1){throw "Bad row $key"}
    $large=(Get-FileHash "$frames\$key-16384.bmp").Hash
    $small=(Get-FileHash "$frames\$key-1024.bmp").Hash
    if($large -ne $small){throw "Pixel mismatch $key"}
    if($r.frame -eq '0' -and $r.case -in 'arabic','mixed','single10'){
        $img=[Drawing.Image]::FromFile("$frames\$key-1024.bmp")
        try{$img.Save("$folder\$($r.case).png",[Drawing.Imaging.ImageFormat]::Png)}finally{$img.Dispose()}
    }
}
Write-Output '25 frame pairs identical, cluster lengths and visible hit tests passed.'
foreach($case in 'single10','mixed100'){
    foreach($set in 'reference','sample'){
        $values=@((Get-Variable $set -ValueOnly) | Where-Object {$_.case -eq $case -and [int]$_.frame -gt 0} | ForEach-Object {[int]$_.frame_us} | Sort-Object)
        Write-Output "$case $set median scroll frame (us) $(($values[4]+$values[5])/2)"
    }
}
