@echo off
rem Builds two newer versions, one of them broken, and lets the programs from build.cmd update to them. Run build.cmd and test.cmd first.
cd /d "%~dp0.."
if not exist tests\new md tests\new
if not exist tests\broken md tests\broken
setlocal
set GLASSPIT_VERSION=v99.0.0
set GLASSPIT_OUT=tests\new\
call build.cmd || exit /b 1
endlocal
for %%p in (GlasspitHub GlasspitCompanion) do "%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /out:tests\broken\%%p.exe tests\Broken.cs || exit /b 1
tests\Tests.exe update
