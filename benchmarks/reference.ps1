# One interactive reference readiness check. Refuse to touch unrelated sessions.
param([ValidateSet('Alias','Package','System')][string]$Launcher='Alias')
$ErrorActionPreference='Stop'
$pkg=Get-AppxPackage Microsoft.WindowsNotepad
$base=Join-Path $env:TEMP 'neon-notepad-bench-work'
$tag="A1-$([guid]::NewGuid().ToString('N'))"
$dir=New-Item -ItemType Directory (Join-Path $base $tag) -Force
$file=Join-Path $dir "$tag.txt"
Copy-Item "$PSScriptRoot\fixtures\mixed.txt" $file
$watch=[Diagnostics.Stopwatch]::new()
$result=[ordered]@{
 time=(Get-Date -Format o)
 version=$pkg.Version.ToString()
 power=(powercfg /getactivescheme | Out-String).Trim()
 launcher=$Launcher
 status='blocked'
 pid=$null
 observed=@()
 polls=0
 elapsed_ms=$null
 reason=''
}
try {
 if(Get-Process Notepad -ErrorAction SilentlyContinue){throw 'existing session'}
 $tabs=Join-Path $env:LOCALAPPDATA "Packages\$($pkg.PackageFamilyName)\LocalState\TabState"
 if((Test-Path $tabs) -and (Get-ChildItem $tabs -Force)){throw 'existing tab state'}
 $exe=switch($Launcher){
   Alias {Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\notepad.exe'}
   System {Join-Path $env:windir 'System32\notepad.exe'}
   Package {Join-Path $pkg.InstallLocation 'Notepad\Notepad.exe'}
 }
 $watch.Start()
 # Interactive test requires a visible window. The launcher may hand off to another PID.
 & $exe $file
 do {
    $result.polls++
    foreach($p in @(Get-Process Notepad -ErrorAction SilentlyContinue)){
       if($result.observed -notcontains $p.Id){$result.observed+=$p.Id}
       if($p.MainWindowHandle -eq [IntPtr]::Zero -or !$p.MainWindowTitle.Contains($tag)){continue}
       $result.pid=$p.Id
       $result.status='probe_only'
       $result.reason='owned test window found'
       $p.Refresh()
       if(!$p.HasExited -and $p.MainWindowTitle.Contains($tag)){
           $result.closeRequested=$p.CloseMainWindow()
       }
       break
    }
    if($result.pid){break}
    Start-Sleep -Milliseconds 100
 } while($watch.Elapsed.TotalSeconds -lt 12)
 if(!$result.pid){throw 'no visible window matching the unique test filename'}
} catch {
 $result.reason=$_.Exception.Message
}
$watch.Stop()
$result.elapsed_ms=$watch.Elapsed.TotalMilliseconds
[pscustomobject]$result | ConvertTo-Json