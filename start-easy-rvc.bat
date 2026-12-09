@echo off
chcp 65001 >nul
cd /d "%~dp0"

if exist "easy-rvc.exe" (
    start "" "%~dp0easy-rvc.exe"
) else if exist "target\release\easy-rvc.exe" (
    start "" "%~dp0target\release\easy-rvc.exe"
) else if exist "target\debug\easy-rvc.exe" (
    start "" "%~dp0target\debug\easy-rvc.exe"
) else (
    echo easy-rvc.exe not found. Please run: cargo build --release
    pause
)
