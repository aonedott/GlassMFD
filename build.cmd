@echo off
rem Builds both apps with the C# compiler that ships with Windows. Nothing to install.
cd /d "%~dp0"
set CSC="%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /optimize /r:System.Web.Extensions.dll /r:System.Security.dll /r:System.Windows.Forms.dll /r:System.Drawing.dll /resource:src\index.html,index.html /resource:src\ships.js,ships.js
%CSC% /target:winexe /out:GlasspitHub.exe src\Http2.cs src\Schema.cs src\Game.cs src\Shared.cs src\Panel.cs src\Hub.cs || goto bad
%CSC% /target:winexe /out:GlasspitCompanion.exe src\Shared.cs src\Panel.cs src\Companion.cs || goto bad
echo Built GlasspitHub.exe and GlasspitCompanion.exe
exit /b 0
:bad
echo Build failed. If Glasspit is running, quit it and try again.
exit /b 1