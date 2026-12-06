param(
    [ValidateSet("auto", "cuda", "cuda-legacy", "rocm", "zluda", "cpu")]
    [string]$Backend = "auto",
    [string]$Gfx = "",
    [switch]$Force,
    [switch]$CheckOnly,
    [switch]$NonInteractive
)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

$RootDir = Split-Path -Parent $PSScriptRoot
$EngineDir = Join-Path $RootDir "engine"
$VenvDir = Join-Path $EngineDir ".venv"
$VenvPython = Join-Path $VenvDir "Scripts\python.exe"
$ToolsDir = Join-Path $EngineDir ".tools"
$ManagedPythonDir = Join-Path $EngineDir ".python"

function Write-Info([string]$Msg) { Write-Host "[Easy-RVC] $Msg" -ForegroundColor Cyan }
function Write-Ok([string]$Msg)   { Write-Host "[Easy-RVC] $Msg" -ForegroundColor Green }
function Write-Warn([string]$Msg) { Write-Host "[Easy-RVC] $Msg" -ForegroundColor Yellow }
function Write-Err([string]$Msg)  { Write-Host "[Easy-RVC] $Msg" -ForegroundColor Red }

function Test-VenvHealthy {
    if (-not (Test-Path $VenvPython)) {
        return $false
    }
    $cfgPath = Join-Path $VenvDir "pyvenv.cfg"
    if (Test-Path $cfgPath) {
        $lines = Get-Content -Path $cfgPath -ErrorAction SilentlyContinue
        foreach ($line in $lines) {
            if ($line -match '^\s*home\s*=\s*(.+)$') {
                $homeDir = $Matches[1].Trim()
                if (-not [string]::IsNullOrWhiteSpace($homeDir) -and -not (Test-Path $homeDir)) {
                    Write-Warn "检测到现有 .venv 指向失效路径：$homeDir（可能是从其他电脑复制而来）"
                    return $false
                }
            }
        }
    }
    return $true
}

function Get-DetectedGpus {
    $adapters = @()
    try {
        $adapters = Get-CimInstance -ClassName Win32_VideoController -ErrorAction Stop |
            Where-Object { $_.Name -and $_.Name -notmatch 'Microsoft Basic|Parsec|Virtual|Indirect|LuminonCore|Oray|GameViewer|Meta' }
    } catch {
        try {
            $adapters = Get-WmiObject -Class Win32_VideoController -ErrorAction Stop |
                Where-Object { $_.Name -and $_.Name -notmatch 'Microsoft Basic|Parsec|Virtual|Indirect|LuminonCore|Oray|GameViewer|Meta' }
        } catch {
            $adapters = @()
        }
    }
    return @($adapters)
}

function Resolve-AmdRocmGfx([string]$GpuName) {
    $n = $GpuName.ToUpperInvariant()
    if ($n -match '9070|R9700') { return "gfx1201" }
    if ($n -match '9060')       { return "gfx1200" }
    if ($n -match '7900|W7900|W7800') { return "gfx1100" }
    if ($n -match '7800|7700\s*XT|W7700|V710') { return "gfx1101" }
    if ($n -match '7600|7700S') { return "gfx1102" }
    if ($n -match '8060S|8050S|AI\s*MAX') { return "gfx1151" }
    return ""
}

function Test-LegacyNvidia([string]$GpuName) {
    $n = $GpuName.ToUpperInvariant()
    # Pascal (GTX 10xx / MX1xx-3xx / P-series) & Maxwell (GTX 9xx)
    if ($n -match 'GTX\s*(9\d\d|10\d\d)|GT\s*1030|MX\s*[123]\d\d|TITAN\s*X|QUADRO\s*[MP]\d') {
        return $true
    }
    return $false
}

function Detect-BestBackend {
    $gpus = Get-DetectedGpus
    if ($gpus.Count -eq 0) {
        return [PSCustomObject]@{ Backend = "cpu"; Gfx = ""; GpuName = "未检测到独立显卡"; Reason = "未检测到支持的独立显卡，使用 CPU 模式" }
    }

    Write-Info "检测到本机显卡："
    foreach ($g in $gpus) {
        Write-Host "  - $($g.Name)"
    }

    # 1. Prefer NVIDIA discrete GPU
    $nv = $gpus | Where-Object { $_.Name -match 'NVIDIA|GeForce|RTX|GTX|Quadro|Tesla' } | Select-Object -First 1
    if ($nv) {
        if (Test-LegacyNvidia $nv.Name) {
            return [PSCustomObject]@{
                Backend = "cuda-legacy"
                Gfx     = ""
                GpuName = $nv.Name
                Reason  = "检测到较老款 NVIDIA 显卡（Pascal/Maxwell），选用 PyTorch 2.7.1 + CUDA 12.6"
            }
        }
        return [PSCustomObject]@{
            Backend = "cuda"
            Gfx     = ""
            GpuName = $nv.Name
            Reason  = "检测到 NVIDIA 显卡，选用官方 PyTorch CUDA 12.8"
        }
    }

    # 2. Check AMD Radeon GPU with native Windows ROCm 7 wheel support (RDNA 4 / RDNA 3 / RDNA 3.5)
    $amdList = @($gpus | Where-Object { $_.Name -match 'AMD|Radeon' })
    foreach ($a in $amdList) {
        $gfxTarget = Resolve-AmdRocmGfx $a.Name
        if ($gfxTarget) {
            return [PSCustomObject]@{
                Backend = "rocm"
                Gfx     = $gfxTarget
                GpuName = $a.Name
                Reason  = "检测到支持 Windows 原生 ROCm 的 AMD 显卡（目标架构 $gfxTarget）"
            }
        }
    }

    # 3. Older AMD GPU (RX 6000 / RX 5000 / Vega / Radeon iGPU)
    if ($amdList.Count -gt 0) {
        $primaryAmd = $amdList | Select-Object -First 1
        $isDiscreteOldAmd = $primaryAmd.Name -match 'RX\s*[56]\d\d\d|RX\s*5\d\d|VEGA|RADEON\s*VII|PRO\s*W6'
        if ($isDiscreteOldAmd) {
            return [PSCustomObject]@{
                Backend = "amd-legacy"
                Gfx     = ""
                GpuName = $primaryAmd.Name
                Reason  = "AMD 官方 Windows 原生 ROCm 预编译轮子仅覆盖 RX 7000/9000 及 AI Max；RX 6000/5000 建议用 ZLUDA 加速或 CPU 兜底"
            }
        }
        return [PSCustomObject]@{
            Backend = "cpu"
            Gfx     = ""
            GpuName = $primaryAmd.Name
            Reason  = "检测到 AMD 核显/入门显卡，使用 CPU 通用模式"
        }
    }

    # 4. Intel Arc / UHD or other
    $firstGpu = $gpus | Select-Object -First 1
    return [PSCustomObject]@{
        Backend = "cpu"
        Gfx     = ""
        GpuName = $firstGpu.Name
        Reason  = "检测到 $($firstGpu.Name)，当前默认安装 CPU 通用模式"
    }
}

function Ensure-UvExe {
    $cmd = Get-Command uv -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    foreach ($candidate in @(
        (Join-Path $ToolsDir "uv.exe"),
        (Join-Path $env:USERPROFILE ".local\bin\uv.exe"),
        (Join-Path $env:USERPROFILE ".cargo\bin\uv.exe")
    )) {
        if (Test-Path $candidate) { return $candidate }
    }

    Write-Info "本机未安装 uv，正在自动下载绿色版 uv（无需管理员权限，无需预装 Python）..."
    New-Item -ItemType Directory -Force -Path $ToolsDir | Out-Null
    $zipPath = Join-Path $ToolsDir "uv.zip"
    $uvUrl = "https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-pc-windows-msvc.zip"
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $uvUrl -OutFile $zipPath -UseBasicParsing
    Expand-Archive -Path $zipPath -DestinationPath $ToolsDir -Force
    Remove-Item -Path $zipPath -Force -ErrorAction SilentlyContinue

    $found = Get-ChildItem -Path $ToolsDir -Recurse -Filter "uv.exe" | Select-Object -First 1
    if (-not $found) {
        throw "下载 uv 后未找到 uv.exe，请检查网络连接或手动安装 uv。"
    }
    return $found.FullName
}

if ($CheckOnly) {
    $envPy1 = Join-Path $RootDir "env\python.exe"
    $envPy2 = Join-Path $EngineDir "env\python.exe"
    if ((Test-Path $envPy1) -or (Test-Path $envPy2) -or (Test-VenvHealthy)) {
        exit 0
    }
    exit 1
}

if (-not (Test-Path (Join-Path $EngineDir "server.py"))) {
    Write-Err "未找到 $EngineDir\server.py，请确认在 Easy-RVC 根目录运行此脚本。"
    exit 1
}

$plan = $null
if ($Backend -eq "auto") {
    $plan = Detect-BestBackend
    Write-Info $plan.Reason

    if ($plan.Backend -eq "amd-legacy") {
        if ($NonInteractive) {
            $plan.Backend = "cpu"
        } else {
            Write-Host ""
            Write-Warn "检测到老款 AMD 独显：$($plan.GpuName)"
            Write-Host "  [1] ZLUDA GPU 加速模式（推荐，安装 CUDA PyTorch；随后装好 AMD HIP SDK + ZLUDA 即可 GPU 实时变声）"
            Write-Host "  [2] CPU 通用模式（开箱即用，无需额外装驱动，适合音效板或高主频多核 CPU 轻度变声）"
            $choice = Read-Host "请选择模式 [1/2，默认 2]"
            if ($choice -eq "1") {
                $plan.Backend = "zluda"
            } else {
                $plan.Backend = "cpu"
            }
        }
    }
} else {
    $selectedGfx = $Gfx
    if ($Backend -eq "rocm" -and [string]::IsNullOrWhiteSpace($selectedGfx)) {
        $autoPlan = Detect-BestBackend
        $selectedGfx = if ($autoPlan.Gfx) { $autoPlan.Gfx } else { "gfx1201" }
    }
    $plan = [PSCustomObject]@{
        Backend = $Backend
        Gfx     = $selectedGfx
        GpuName = "手动指定"
        Reason  = "手动指定后端：$Backend $selectedGfx"
    }
    Write-Info $plan.Reason
}

$uvExe = Ensure-UvExe
Write-Ok "使用 uv：$uvExe"

$env:UV_PYTHON_INSTALL_DIR = $ManagedPythonDir
$env:UV_LINK_MODE = "copy"

$needRecreate = $Force -or (-not (Test-VenvHealthy))
if ($needRecreate) {
    if (Test-Path $VenvDir) {
        Write-Info "清理旧的/失效的 engine\.venv..."
        Remove-Item -Path $VenvDir -Recurse -Force
    }
    Write-Info "正在拉取 Python 3.12 并创建本地隔离环境 engine\.venv..."
    & $uvExe venv $VenvDir --python 3.12
    if ($LASTEXITCODE -ne 0) { throw "创建 Python 3.12 虚拟环境失败。" }
} else {
    Write-Info "检测到现有有效环境 engine\.venv，将在其上同步依赖（加 -Force 可强制重建）。"
}

Write-Info "第 1/2 步：安装 PyTorch 推理后端（$($plan.Backend) $($plan.Gfx)）..."
switch ($plan.Backend) {
    "cuda" {
        & $uvExe pip install --python $VenvPython `
            --index-url "https://download.pytorch.org/whl/cu128" `
            torch torchaudio
    }
    "cuda-legacy" {
        & $uvExe pip install --python $VenvPython `
            --index-url "https://download.pytorch.org/whl/cu126" `
            "torch==2.7.1" "torchaudio==2.7.1"
    }
    "zluda" {
        & $uvExe pip install --python $VenvPython `
            --index-url "https://download.pytorch.org/whl/cu126" `
            "torch==2.7.1" "torchaudio==2.7.1"
    }
    "rocm" {
        $targetGfx = if ($plan.Gfx) { $plan.Gfx } else { "gfx1201" }
        & $uvExe pip install --python $VenvPython `
            --index-url "https://repo.amd.com/rocm/whl-multi-arch/" `
            --extra-index-url "https://pypi.org/simple" `
            --index-strategy unsafe-best-match `
            "rocm[libraries,device-$targetGfx]==7.14.1" `
            "torch[device-$targetGfx]==2.11.0+rocm7.14.1" `
            "torchaudio==2.11.0+rocm7.14.1"
    }
    default {
        & $uvExe pip install --python $VenvPython `
            --index-url "https://download.pytorch.org/whl/cpu" `
            torch torchaudio
    }
}
if ($LASTEXITCODE -ne 0) { throw "安装 PyTorch 后端（$($plan.Backend)）失败。" }

Write-Info "第 2/2 步：安装 RVC 实时音频与音效板依赖..."
& $uvExe pip install --python $VenvPython --no-deps torchfcpe torchcrepe resampy
if ($LASTEXITCODE -ne 0) { throw "安装音高算法组件失败。" }

& $uvExe pip install --python $VenvPython `
    numpy scipy sounddevice soundfile soxr librosa webrtcvad-wheels `
    transformers faiss-cpu einops requests onnxruntime local-attention
if ($LASTEXITCODE -ne 0) { throw "安装音频基础依赖失败。" }

Write-Info "正在自检 PyTorch 与 GPU 识别状态..."
& $VenvPython -c "import torch; print('PyTorch:', torch.__version__, '| HIP:', getattr(torch.version, 'hip', None), '| CUDA available:', torch.cuda.is_available(), '| Device:', torch.cuda.get_device_name(0) if torch.cuda.is_available() else 'CPU')"

if ($plan.Backend -eq "zluda") {
    Write-Host ""
    Write-Warn "ZLUDA 模式补充步骤（仅老 A 卡 RX 6000/5000 需要）："
    Write-Host "  1. 安装对应版本的 AMD HIP SDK（Windows 版）。"
    Write-Host "  2. 下载 ZLUDA（https://github.com/lshqqytiger/ZLUDA/releases）并将其中的 nvcuda.dll / cublas64_*.dll / cusparse64_*.dll 放到 engine\.venv\Lib\site-packages\torch\lib\ 目录下。"
    Write-Host "  3. Easy-RVC 引擎内置了 rvc/lib/zluda.py，放置后启动即可自动启用 ZLUDA GPU 加速！"
}

Write-Ok "推理环境配置完成！可直接双击 start-easy-rvc.bat 启动 Easy-RVC。"
