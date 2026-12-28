# Checks that this version and the C# one work together: either companion with either hub, and either program with the other's settings.
#   tools\compat.ps1 -Old folder-with-the-C#-programs -New folder-with-these
param([string]$Old = 'old', [string]$New = '.')
$ErrorActionPreference = 'Stop'; $failed = 0
$versions = [ordered]@{ 'C#' = (Resolve-Path $Old).Path; 'Rust' = (Resolve-Path $New).Path }
function Check($what, $ok) { "$(if ($ok) { 'ok    ' } else { 'FAIL  ' })$what"; if (-not $ok) { $script:failed++ } }
function Ask($method, $url, $body) { try { Invoke-RestMethod $url -Method $method -Body $body -Headers @{ 'X-Glasspit' = '1' } -TimeoutSec 15 } catch { $null } }
function Until($test) { foreach ($i in 1..40) { $r = & $test; if ($r) { return $r }; Start-Sleep -Milliseconds 250 } }
function Hub($v, $dir) { $p = Start-Process "$($versions[$v])\GlasspitHub.exe" "--data=$dir", '--port=18980', '--bind=127.0.0.2', '--headless' -PassThru; $null = Until { Ask GET 'http://127.0.0.1:18980/api/me' }; $p }
function Companion($v, $dir, $extra) { Start-Process "$($versions[$v])\GlasspitCompanion.exe" (@("--data=$dir", '--local-port=18981', '--ask=127.0.0.2:18980', '--headless') + $extra) -PassThru }
function Works { [bool](Until { $a = Ask GET 'http://127.0.0.1:18981/api/actions'; $a -and $a.actions.action_name -contains 'v_lights_off' }) }
foreach ($hub in $versions.Keys) { foreach ($companion in $versions.Keys) {
    $dir = Join-Path $env:TEMP ('compat-' + [guid]::NewGuid().ToString('N')); New-Item -ItemType Directory $dir | Out-Null; Set-Content "$dir\settings.json" '{"demo":true}'
    $h = Hub $hub $dir
    $code = (Ask POST 'http://127.0.0.1:18980/api/newcode' '{}').code
    $c = Companion $companion $dir "--pair=127.0.0.2:18980,$code"
    Check "$companion companion pairs with the $hub hub and shows the game" (Works)
    # The other version of each takes over with the same settings files.
    $h2, $c2 = @($versions.Keys | Where-Object { $_ -ne $hub }), @($versions.Keys | Where-Object { $_ -ne $companion })
    Stop-Process $h -Force; $h.WaitForExit(); $h = Hub $h2[0] $dir
    Check "  still paired after changing the hub to $h2" (Works)
    Stop-Process $c -Force; $c.WaitForExit(); $c = Companion $c2[0] $dir
    Check "  still paired after changing the companion to $c2" (Works)
    $h, $c | Stop-Process -Force; Start-Sleep 1; Remove-Item $dir -Recurse -Force
} }
exit $failed
