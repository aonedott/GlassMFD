@echo off
cd /d "%~dp0"
cargo test --locked --no-fail-fast
