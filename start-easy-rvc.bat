@echo off
cd /d "%~dp0"
if exist "target\release\easy-rvc.exe" (
    start "" "target\release\easy-rvc.exe"
) else if exist "target\debug\easy-rvc.exe" (
    start "" "target\debug\easy-rvc.exe"
) else (
    echo easy-rvc.exe not found. Please run: cargo build --release
    pause
)
