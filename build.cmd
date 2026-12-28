@echo off
rem Builds both apps with the C# compiler that ships with Windows. Nothing to install.
cd /d "%~dp0"
rem The number in VERSION goes into the programs. Updating goes by it.
set /p VERSION=<VERSION
if defined GLASSPIT_VERSION set VERSION=%GLASSPIT_VERSION%
> src\Version.cs echo [assembly: System.Reflection.AssemblyVersion("%VERSION:~1%")]
set FILES=
for %%f in (src\planets\*) do call set FILES=%%FILES%% /resource:src\planets\%%~nxf,planets.%%~nxf
for %%f in (src\fonts\*) do call set FILES=%%FILES%% /resource:src\fonts\%%~nxf,fonts.%%~nxf
set CSC="%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /optimize /r:System.Web.Extensions.dll /r:System.Security.dll /r:System.Windows.Forms.dll /r:System.Drawing.dll /resource:src\index.html,index.html /resource:src\ships.js,ships.js /resource:src\power.js,power.js /resource:src\mining.js,mining.js /resource:src\warnings.js,warnings.js /resource:src\custom.js,custom.js /resource:src\map.json,map.json /resource:src\guide.json,guide.json /resource:src\demo-trips.json,demo-trips.json %FILES%
rem Windows' own text recognition, for reading the position from the screen
set OCR=/r:%WINDIR%\System32\WinMetadata\Windows.Foundation.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Globalization.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Graphics.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Media.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Security.winmd /r:%WINDIR%\System32\WinMetadata\Windows.Storage.winmd /r:%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\System.Runtime.dll /r:%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\System.Runtime.WindowsRuntime.dll
%CSC% %OCR% /target:winexe /out:%GLASSPIT_OUT%GlasspitHub.exe src\Http2.cs src\Schema.cs src\Game.cs src\History.cs src\Atlas.cs src\Spotter.cs src\ScreenText.cs src\Shared.cs src\Panel.cs src\Pictures.cs src\Update.cs src\Version.cs src\Hub.cs || goto bad
%CSC% /target:winexe /out:%GLASSPIT_OUT%GlasspitCompanion.exe src\Shared.cs src\Panel.cs src\Update.cs src\Version.cs src\Companion.cs || goto bad
echo Built GlasspitHub.exe and GlasspitCompanion.exe
exit /b 0
:bad
echo Build failed. If Glasspit is running, quit it and try again.
exit /b 1