@echo off
cd /d "%~dp0"
set FILES=
for %%f in (src\planets\*) do call set FILES=%%FILES%% /resource:src\planets\%%~nxf,planets.%%~nxf
for %%f in (src\fonts\*) do call set FILES=%%FILES%% /resource:src\fonts\%%~nxf,fonts.%%~nxf
"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /main:Tests /out:tests\Tests.exe ^
 /r:System.Web.Extensions.dll /r:System.Security.dll /r:System.Windows.Forms.dll /r:System.Drawing.dll /resource:src\index.html,index.html /resource:src\ships.js,ships.js /resource:src\power.js,power.js /resource:src\mining.js,mining.js /resource:src\warnings.js,warnings.js /resource:src\custom.js,custom.js /resource:src\map.json,map.json /resource:src\guide.json,guide.json /resource:src\demo-trips.json,demo-trips.json %FILES% ^
 /r:%WINDIR%\System32\WinMetadata\Windows.Foundation.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Globalization.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Graphics.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Media.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Security.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Storage.winmd /r:%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\System.Runtime.dll /r:%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\System.Runtime.WindowsRuntime.dll ^
 tests\Tests.cs tests\Touch.cs tests\Updates.cs src\Http2.cs src\Schema.cs src\Game.cs src\History.cs src\Atlas.cs src\Spotter.cs src\ScreenText.cs src\Shared.cs src\Panel.cs src\Pictures.cs src\Update.cs src\Hub.cs src\Companion.cs
if errorlevel 1 exit /b 1
powershell -NoProfile -Command "$p = 'codec','map','log','link','pair','net' | ForEach-Object { Start-Process tests\Tests.exe $_ -NoNewWindow -PassThru }; $p | ForEach-Object { $null = $_.Handle; $_.WaitForExit() }; exit ($p | Measure-Object ExitCode -Sum).Sum"
