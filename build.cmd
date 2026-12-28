@echo off
rem Builds both apps. Needs Rust (https://rustup.rs). The finished programs need nothing.
cd /d "%~dp0"
cargo build --release --locked || goto bad
copy /y target\release\GlasspitHub.exe . >nul || goto bad
copy /y target\release\GlasspitCompanion.exe . >nul || goto bad
echo Built GlasspitHub.exe and GlasspitCompanion.exe
exit /b 0
:bad
echo Build failed. If Glasspit is running, quit it and try again.
exit /b 1
