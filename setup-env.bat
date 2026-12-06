@echo off
chcp 65001 >nul
cd /d "%~dp0"
echo ====================================================
echo   Easy-RVC 自动显卡检测与推理环境配置工具
echo ====================================================
echo.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup_env.ps1" %*
set EXIT_CODE=%errorlevel%
echo.
if not "%EXIT_CODE%"=="0" (
    echo [错误] 环境配置失败，错误码：%EXIT_CODE%
    pause
    exit /b %EXIT_CODE%
)
if not "%EASY_RVC_NO_PAUSE%"=="1" pause
exit /b 0
