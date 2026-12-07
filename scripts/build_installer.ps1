param(
    [switch]$SkipRustBuild
)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

$RootDir = Split-Path -Parent $PSScriptRoot
Push-Location $RootDir
try {
    if (-not $SkipRustBuild) {
        Write-Host "[Installer] 正在编译 release 正式版 easy-rvc.exe..." -ForegroundColor Cyan
        $fxc = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } |
            Select-Object -Last 1).DirectoryName
        if ($fxc) {
            $env:PATH = "$fxc;$env:USERPROFILE\.cargo\bin;$env:PATH"
        } else {
            $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
        }
        cargo build --release
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release 失败。"
        }
    }

    $iscc = $null
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) {
        $iscc = $cmd.Source
    } else {
        $found = Get-ChildItem "$env:LOCALAPPDATA\Programs\Inno Setup*", "C:\Program Files (x86)\Inno Setup*", "C:\Program Files\Inno Setup*" -Filter ISCC.exe -Recurse -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if ($found) { $iscc = $found.FullName }
    }

    if (-not $iscc) {
        Write-Host "[Installer] 未检测到 Inno Setup 6 (ISCC.exe)。" -ForegroundColor Yellow
        Write-Host "请先执行一次安装命令：" -ForegroundColor White
        Write-Host "  winget install JRSoftware.InnoSetup" -ForegroundColor Green
        Write-Host "安装完成后再重新运行 .\scripts\build_installer.ps1 即可生成 dist\Easy-RVC-Setup-<version>.exe。"
        exit 1
    }

    Write-Host "[Installer] 使用 Inno Setup 编译单文件安装程序：$iscc" -ForegroundColor Cyan
    & $iscc (Join-Path $RootDir "installer\Easy-RVC.iss")
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC 编译安装程序失败。"
    }

    $outExe = Get-ChildItem (Join-Path $RootDir "dist") -Filter "Easy-RVC-Setup-*.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($outExe) {
        Write-Host "[Installer] 安装包构建成功：$($outExe.FullName) ($([Math]::Round($outExe.Length / 1MB, 2)) MB)" -ForegroundColor Green
    }
} finally {
    Pop-Location
}
