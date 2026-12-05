# Easy-RVC

基于 **Rust + GPUI（原生 GPU 渲染，无 WebView2/Electron 负担）** 与裁剪版 **Applio 实时 RVC 引擎** 打造的极简实时变声器 + Soundpad 音效板。

## 核心特性

- **极致轻量原生前端（GPUI）**：启动秒开，无需浏览器内核；收进系统托盘后停止界面刷新，GPU 占用归零。
- **一键劫持当前麦克风**：开启开关后自动采集物理麦 → RVC 变声 → 写入 **VB-CABLE** → 通过 Windows Core Audio COM (`IPolicyConfig`) 将系统默认录音与通信设备自动切换至 `CABLE Output`。关闭或异常崩溃重启均会自动还原原始物理麦。
- **多级目录自动扫描**：设置页只需指定模型目录，自动递归发现所有子目录中的 `.pth`（自动过滤训练底模 `G_*/D_*`），并自动配对同目录 `.index`，且**按模型记住上次调好的音调（Pitch）**。
- **分贝门限 + VAD 杂音过滤**：实时可视化音量条 + 门限红线 + 智能人声检测（VAD），自动拦截呼吸声、键盘声和无人声时的背景杂音并跳过推理。
- **内置 Soundpad 音效板 + 全局热键**：点击本地音频（WAV/MP3/FLAC/OGG/M4A）直接混入虚拟麦，**完全不走变声器**，原音质输出且支持独立本地自听。支持全屏游戏/托盘后台全局热键：
  - `Ctrl + Alt + M`：一键开启/关闭实时变声
  - `Ctrl + Alt + 1` ~ `9`：直接播放音效板前 9 个音效
  - `Ctrl + Alt + 0`：立即停止播放音效
- **首次关闭友好弹窗**：第一次点击关闭按钮时弹窗询问「最小化到后台（托盘）」还是「直接退出」，支持记住选择并在设置中随时修改。

## 直接运行（本机已全部预装配置完毕）

双击根目录的 [`start-easy-rvc.bat`](./start-easy-rvc.bat)（或直接运行 `target\release\easy-rvc.exe`）。

## 环境重建参考

### 1. 准备 Python 实时推理环境（建议使用 `uv`）

```powershell
cd engine
uv venv --python 3.12
# AMD RX 9070 (gfx1201) 原生 Windows ROCm：
uv pip install --python .venv\Scripts\python.exe --index-url https://repo.amd.com/rocm/whl-multi-arch/ --extra-index-url https://pypi.org/simple --index-strategy unsafe-best-match "rocm[libraries,device-gfx1201]==7.14.1" "torch[device-gfx1201]==2.11.0+rocm7.14.1" "torchaudio==2.11.0+rocm7.14.1"
# 其余精简实时音频依赖：
uv pip install --python .venv\Scripts\python.exe --no-deps torchfcpe torchcrepe resampy
uv pip install --python .venv\Scripts\python.exe numpy scipy sounddevice soundfile soxr librosa webrtcvad-wheels transformers faiss-cpu einops requests tqdm onnxruntime local-attention
```

- **NVIDIA 显卡**：将上面的 PyTorch 换成 CUDA 轮子（如 `--extra-index-url https://download.pytorch.org/whl/cu128`）即可。

### 2. 重新编译 GPUI Release 正式版

```powershell
# GPUI Release 构建需将 Windows SDK 的 fxc.exe 与 cargo 加入 PATH
$fxc = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -Last 1).DirectoryName
$env:PATH = "$fxc;$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --release
```

### 3. 首次使用步骤

1. 若系统尚未安装虚拟声卡，点击「设置」→ **一键安装 VB-CABLE**（也可提前将 `VBCABLE_Setup_x64.exe` 放进 `drivers/` 目录实现离线静默安装）。
2. 在「设置」中选择你的模型目录（支持多级子文件夹）与音效目录。
3. 回到「首页变声」，选择音色模型，点击 **立即开启** 即可全局生效。
