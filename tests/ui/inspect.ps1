$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$dir=Join-Path $env:TEMP 'neon-notepad-ui-inspect'
[void](New-Item -ItemType Directory -Force $dir)
if(Get-Process Notepad -ErrorAction SilentlyContinue){throw 'Existing Notepad process'}
$tabs=Join-Path $env:LOCALAPPDATA 'Packages\Microsoft.WindowsNotepad_8wekyb3d8bbwe\LocalState\TabState'
if((Test-Path $tabs) -and (Get-ChildItem $tabs -File)){throw 'Existing tab state'}
$pkg=Get-AppxPackage Microsoft.WindowsNotepad
$tag='A2-'+[guid]::NewGuid().ToString('N')
$sample=Join-Path $dir "$tag.txt"
[IO.File]::WriteAllText($sample,"A`r`nعَ😀👩🏽‍💻")

$log=[ordered]@{version=$pkg.Version;utc=[datetime]::UtcNow.ToString('o');polls=0;window=$false;status='blocked';reason='No window matching unique synthetic filename';pids=@()}
$p=$null
try{
  & "$env:LOCALAPPDATA\Microsoft\WindowsApps\notepad.exe" $sample
  foreach($i in 1..40){
    Start-Sleep -Milliseconds 250
    $log.polls=$i
    $running=@(Get-Process Notepad -ErrorAction SilentlyContinue)
    foreach($q in $running){
      if($log.pids -notcontains $q.Id){$log.pids+=$q.Id}
      if($q.MainWindowHandle -eq [IntPtr]::Zero -or $q.MainWindowTitle -notlike "*$tag*"){continue}
      $p=$q
      $log.window=$true
      $log.reason='UI Automation failed'
      $root=[Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
      if($root.Current.ProcessId -ne $p.Id){throw 'PID mismatch'}
      $log.controls=@($root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) | ForEach-Object {$_.Current.AutomationId})
      $log.status='window-verified'
      $log.reason=''
      break
    }
    if($p){break}
  }
}catch{$log.reason=$_.Exception.Message}
finally{
  if($p -and !$p.HasExited -and $p.MainWindowTitle -like "*$tag*"){
    [void]$p.CloseMainWindow()
    [void]$p.WaitForExit(2000)
  }
  $log | ConvertTo-Json
}
