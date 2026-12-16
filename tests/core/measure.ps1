# Run from the workspace after cargo build --release --offline -p notepad-core --example core_scale
$ErrorActionPreference='Stop'
$exe=(Resolve-Path "$PSScriptRoot\..\..\target\release\examples\core_scale.exe").Path
$out=Join-Path $PSScriptRoot 'production.csv'
$clock=[Diagnostics.Stopwatch]::StartNew()
$info=[Diagnostics.ProcessStartInfo]::new($exe)
$info.UseShellExecute=$false
$info.CreateNoWindow=$true
$info.RedirectStandardOutput=$true
$p=[Diagnostics.Process]::Start($info)
$data=$p.StandardOutput.ReadToEndAsync()
$rows=while(!$p.HasExited){
    $p.Refresh()
    if(!$p.HasExited){
        [pscustomobject]@{elapsed_ms=$clock.ElapsedMilliseconds;private_bytes=$p.PrivateMemorySize64}
    }
    Start-Sleep -Milliseconds 20
}
$p.WaitForExit()
if($p.ExitCode -ne 0){throw "Measurement failed: $($p.ExitCode)"}
[IO.File]::WriteAllText($out,$data.Result)
$rows | Export-Csv (Join-Path $PSScriptRoot 'memory.csv') -NoTypeInformation -Encoding UTF8
$rows | Measure-Object private_bytes -Maximum | Select-Object Count,Maximum
Import-Csv $out | Group-Object case,operation | ForEach-Object {
    $times=@($_.Group | ForEach-Object {[long]$_.elapsed_ns} | Sort-Object)
    $n=$times.Count
    if($n -notin 1,200){throw "Unexpected sample count $n"}
    [pscustomobject]@{
        group=$_.Name
        n=$n
        median_ns=($times[[math]::Floor(($n-1)/2)]+$times[[math]::Floor($n/2)])/2
        p95_ns=$times[[math]::Ceiling($n*0.95)-1]
    }
} | Format-Table -AutoSize
