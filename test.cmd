@echo off
cd /d "%~dp0"
"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /main:Tests /out:tests\Tests.exe ^
 /r:System.Web.Extensions.dll /r:System.Security.dll /r:System.Windows.Forms.dll /r:System.Drawing.dll /resource:src\ships.js,ships.js ^
 tests\Tests.cs src\Http2.cs src\Schema.cs src\Game.cs src\Shared.cs src\Panel.cs src\Hub.cs src\Companion.cs
if errorlevel 1 exit /b 1
powershell -NoProfile -Command "$p = 'codec','link','pair','net' | ForEach-Object { Start-Process tests\Tests.exe $_ -NoNewWindow -PassThru }; $p | ForEach-Object { $null = $_.Handle; $_.WaitForExit() }; exit ($p | Measure-Object ExitCode -Sum).Sum"
