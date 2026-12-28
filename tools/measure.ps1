# Measures memory and processor use of one or more builds of the hub, side by side on this PC.
#   tools\measure.ps1 -Scene panel -Builds @{ 'C#' = 'old\GlasspitHub.exe'; 'Rust' = 'GlasspitHub.exe' }
# A build can have arguments after its file: 'GlasspitHub.exe --edge' shows the panel in Edge, as before. Scenes with no screens need it, because they end Edge.
# Scenes: waiting (no game, no screens), demo (telemetry, no screens), panel (telemetry and the Ship overview on the full-screen panel), three (that page on three MFDs), map (the star map on one)
param([string]$Scene = 'demo', [System.Collections.IDictionary]$Builds, [int]$Seconds = 15, [int]$Rounds = 2)
$ErrorActionPreference = 'Stop'

function Edges { @(Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like '*glasspit-hub-panel*' } | ForEach-Object { [int]$_.ProcessId }) }
function Family($id) { # the panel's processes: those with its profile and everything they started
    $all = Get-CimInstance Win32_Process; $set = [System.Collections.Generic.HashSet[int]]::new(); Edges | ForEach-Object { [void]$set.Add($_) }
    do { $n = $set.Count; $all | Where-Object { $_.Name -eq 'msedge.exe' -and $set.Contains([int]$_.ParentProcessId) } | ForEach-Object { [void]$set.Add([int]$_.ProcessId) } } while ($set.Count -gt $n)
    @($set)
}
# Counts processor cycles. Windows' usual processor times only look which program runs every 16 ms, so they miss programs that wake with the clock and finish at once.
Add-Type 'using System; using System.Runtime.InteropServices; public static class Cycles { [DllImport("kernel32")] static extern IntPtr OpenProcess(int a, bool b, int id); [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h); [DllImport("kernel32")] static extern bool QueryProcessCycleTime(IntPtr h, out ulong c); public static ulong Of(int id) { ulong c = 0; IntPtr h = OpenProcess(0x1000, false, id); if (h != IntPtr.Zero) { QueryProcessCycleTime(h, out c); CloseHandle(h); } return c; } }'
$perMs = 1000 * [Microsoft.Win32.Registry]::GetValue('HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\CentralProcessor\0', '~MHz', 0)
function Cpu($ids) { $t = 0; foreach ($i in $ids) { $t += [Cycles]::Of($i) / $perMs }; $t }
function Memory($ids) { $t = 0; Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains [int]$_.IDProcess } | ForEach-Object { $t += $_.WorkingSetPrivate }; [math]::Round($t / 1MB, 1) }
function Commit($ids) { $t = 0; foreach ($i in $ids) { $p = Get-Process -Id $i -ErrorAction SilentlyContinue; if ($p) { $t += $p.PrivateMemorySize64 } }; [math]::Round($t / 1MB, 1) }

function Updates { # how many times a second a screen gets new data, and how large it is
    $c = [Net.Sockets.TcpClient]::new('127.0.0.1', 18950); $s = $c.GetStream(); $s.ReadTimeout = 3000
    $ask = [Text.Encoding]::ASCII.GetBytes("GET /events HTTP/1.1`r`nHost: 127.0.0.1:18950`r`n`r`n"); $s.Write($ask, 0, $ask.Length)
    $b = [byte[]]::new(65536); $clock = [Diagnostics.Stopwatch]::StartNew(); $n = 0; $size = 0
    while ($clock.ElapsedMilliseconds -lt 5000) { $got = $s.Read($b, 0, $b.Length); $size += $got; for ($i = 0; $i -lt $got; $i++) { if ($b[$i] -eq 10) { $n++ } } }
    $c.Close(); '{0:n1} x {1:n1} KB' -f ($n / 2 / 5), ($size / 1KB / ($n / 2))
}
function Kinds($ids) { # processor time per kind of Edge process
    $t = [ordered]@{}; Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $ids -contains [int]$_.ProcessId } | ForEach-Object {
        $kind = if ($_.CommandLine -match '--type=([a-z]+)') { $Matches[1] } else { 'main' }; $t[$kind] += Cpu $_.ProcessId }
    $t
}

$rows = foreach ($round in 1..$Rounds) { foreach ($name in $Builds.Keys) {
    $dir = Join-Path $env:TEMP ('measure-' + [guid]::NewGuid().ToString('N')); New-Item -ItemType Directory $dir | Out-Null
    Set-Content "$dir\settings.json" ('{"demo":' + $(if ($Scene -eq 'waiting') { 'false' } else { 'true' }) + ',"panel":{"count":' + $(if ($Scene -eq 'three') { 3 } else { -1 }) + ',"pages":["' + $(if ($Scene -eq 'map') { 'MAP' } else { 'SHIP' }) + '","SHIP","SHIP"]}}')
    $file, $more = $Builds[$name] -split ' '; $shows = $Scene -in 'panel', 'three', 'map'
    $hub = Start-Process (Resolve-Path $file) (@("--data=$dir", '--port=18950', '--panel=0,0,1024,768') + $more | Where-Object { $_ }) -PassThru
    Start-Sleep 12
    if (-not $shows) { Edges | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }; Start-Sleep 5 }
    $edge = @(if ($shows) { Family }); $desktop = @((Get-Process dwm -ErrorAction SilentlyContinue).Id)
    $k0 = Kinds $edge; $h0 = Cpu $hub.Id; $e0 = Cpu $edge; $d0 = Cpu $desktop; $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep $Seconds
    $ms = $clock.ElapsedMilliseconds; $h1 = Cpu $hub.Id; $e1 = Cpu $edge; $d1 = Cpu $desktop; $k1 = Kinds $edge
    [pscustomobject]@{ Scene = $Scene; Build = $name; 'Hub MB' = Memory @($hub.Id); 'Hub commit MB' = Commit @($hub.Id); 'Hub threads' = (Get-Process -Id $hub.Id).Threads.Count
        'Hub % of a core' = [math]::Round(100 * ($h1 - $h0) / $ms, 2); 'Edge processes' = $edge.Count; 'Edge MB' = Memory $edge; 'Edge % of a core' = [math]::Round(100 * ($e1 - $e0) / $ms, 1)
        'Together MB' = Memory (@($hub.Id) + $edge); 'Together %' = [math]::Round(100 * ($h1 - $h0 + $e1 - $e0) / $ms, 1); 'Windows desktop %' = [math]::Round(100 * ($d1 - $d0) / $ms, 1)
        'Edge split' = ($k1.Keys | ForEach-Object { '{0} {1:n1}' -f $_, (100 * ($k1[$_] - $k0[$_]) / $ms) }) -join ', '; Updates = $(if ($Scene -ne 'waiting') { Updates }) }
    if ($shows -and $env:SHOTS) {
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
        $shot = [System.Drawing.Bitmap]::new($b.Width, $b.Height); $g = [System.Drawing.Graphics]::FromImage($shot); $g.CopyFromScreen($b.X, $b.Y, 0, 0, $shot.Size); $shot.Save((Join-Path $env:SHOTS ("$name-$round.png" -replace '#', 's')))
    }
    Stop-Process -Id $hub.Id -Force; Family | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }; Start-Sleep 2
    Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
} }
$rows | Select-Object * -ExcludeProperty 'Edge split', Updates | Format-Table -AutoSize | Out-String -Width 200
$rows | Where-Object Updates | ForEach-Object { "$($_.Build): new data $($_.Updates) a second; Edge % of a core: $($_.'Edge split')" }
if ($env:GITHUB_STEP_SUMMARY) { $rows | ConvertTo-Json | Add-Content $env:GITHUB_STEP_SUMMARY }
