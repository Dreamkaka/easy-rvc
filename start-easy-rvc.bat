@echo off
chcp 65001 >nul
cd /d "%~dp0"

REM 自动检查本机 Python 推理环境（缺失或从其他电脑复制导致路径失效时自动引导安装）
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup_env.ps1" -CheckOnly >nul 2>&1
if errorlevel 1 (
    echo [Easy-RVC] 检测到当前电脑尚未配置本地推理环境（或虚拟环境路径已失效），正在自动检测显卡并初始化...
    set EASY_RVC_NO_PAUSE=1
    call "%~dp0setup-env.bat"
    set EASY_RVC_NO_PAUSE=
    if errorlevel 1 (
        echo [Easy-RVC] 环境初始化未完成，请查看上方提示。
        pause
        exit /b 1
    )
)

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
