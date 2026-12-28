# Which Edge start options are lighter? Runs each set against the same headless hub.
param([int]$Part)
$ErrorActionPreference = 'Stop'
$edge = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe').'(default)'
$base = '--inprivate --disable-sync --allow-browser-signin=false --no-first-run --no-default-browser-check --autoplay-policy=no-user-gesture-required'
$f = 'msImplicitSignin'
$quiet = '--disable-extensions --disable-component-extensions-with-background-pages --disable-background-networking --disable-component-update --disable-default-apps --disable-domain-reliability --no-pings --disable-breakpad'
$new = "$base --process-per-site --disable-extensions --disable-component-extensions-with-background-pages --disable-background-networking --disable-component-update --disable-default-apps --disable-features=$f,SpareRendererForSitePerProcess,Translate,OptimizationHints,MediaRouter"
$old = "$base --disable-features=$f"
$sets = @(@('old', 1, $old), @('new', 1, $new), @('old', 3, $old), @('new', 3, $new))
function Family { $all = Get-CimInstance Win32_Process -Filter "Name='msedge.exe'"; $set = [Collections.Generic.HashSet[int]]::new(); $all | ? { $_.CommandLine -like '*lab-profile*' } | % { [void]$set.Add($_.ProcessId) }
  do { $n = $set.Count; $all | ? { $set.Contains([int]$_.ParentProcessId) } | % { [void]$set.Add($_.ProcessId) } } while ($set.Count -gt $n); $all | ? { $set.Contains([int]$_.ProcessId) } }
New-Item -ItemType Directory -Force d | Out-Null; '{"demo":true}' | Set-Content d\settings.json
$hub = Start-Process .\GlasspitHub.exe "--data=$PWD\d", '--port=18950', '--headless' -PassThru; Start-Sleep 3
$rows = foreach ($round in 1..2) { foreach ($s in $sets[$(if ($Part -lt 2) { 0, 1 } else { 2, 3 })]) {
  $name, $n, $flags = $s
  $prof = "$env:TEMP\lab-profile-$name"
  foreach ($i in 1..$n) { Start-Process $edge "--app=http://127.0.0.1:18950/?single=FLT --user-data-dir=`"$prof`" $flags --window-size=560,680 --window-position=$(($i-1)*300),0"; Start-Sleep 2 }
  Start-Sleep 20
  $a = Family; $t0 = ($a | Measure-Object KernelModeTime -Sum).Sum + ($a | Measure-Object UserModeTime -Sum).Sum; Start-Sleep 15
  $b = Family; $t1 = ($b | Measure-Object KernelModeTime -Sum).Sum + ($b | Measure-Object UserModeTime -Sum).Sum
  $ids = @($b.ProcessId); $m = (Get-CimInstance Win32_PerfRawData_PerfProc_Process | ? { $ids -contains $_.IDProcess } | Measure-Object WorkingSetPrivate -Sum).Sum
  $kinds = ($b | % { if ($_.CommandLine -match '--type=(\S+)') { $k = $Matches[1]; if ($_.CommandLine -match 'utility-sub-type=(\S+)') { $k = ($Matches[1] -split '\.')[-1] }; $k } else { 'main' } } | Group-Object | % { "$($_.Name)x$($_.Count)" }) -join ' '
  "RESULT $name $n windows | $($ids.Count) processes | $([math]::Round($m/1MB)) MB | cpu $([math]::Round(($t1-$t0)/1e7/15*100,1)) % | $kinds"
  $b | % { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }; Start-Sleep 2
} }
$rows; Stop-Process $hub -Force
