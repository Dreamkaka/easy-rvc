# Easy-RVC

基于 **Rust + GPUI** 与裁剪版 **Applio RVC 引擎** 的实时变声器和 Soundpad 音效板。项目使用导出的 RVC 音色模型进行推理。

## 核心特性

- **极致轻量原生前端（GPUI）**：启动秒开，无需浏览器内核；收进系统托盘后停止界面刷新，GPU 占用归零。
- **一键切换麦克风**：变声就绪后，Windows 默认录音切换至 VB-CABLE。停止、引擎失败或崩溃重启时，按原先的系统默认和通信默认恢复。
- **多级目录自动扫描**：设置页只需指定模型目录，自动递归发现所有子目录中的 `.pth`（自动过滤训练底模 `G_*/D_*`），并自动配对同目录 `.index`，且**按模型记住上次调好的音调（Pitch）**。
- **分贝门限 + VAD 杂音过滤**：实时可视化音量条 + 门限红线 + 智能人声检测（VAD），自动拦截呼吸声、键盘声和无人声时的背景杂音并跳过推理。
- **内置 Soundpad 音效板 + 全局热键**：点击本地音频（WAV/MP3/FLAC/OGG/M4A）直接混入虚拟麦，**完全不走变声器**，原音质输出且支持独立本地自听。支持全屏游戏/托盘后台全局热键：
  - `Ctrl + Alt + M`：一键开启/关闭实时变声
  - `Ctrl + Alt + 1` ~ `9`：直接播放音效板前 9 个音效
  - `Ctrl + Alt + 0`：立即停止播放音效

- **应用音源**：先在音乐软件中播放，再在音效板点击「选择应用」。选中应用的声音会按音效板音量直接送入虚拟麦，可与变声后的麦克风一起使用。选择本地音效会切换音效板音源。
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
uv pip install --python .venv\Scripts\python.exe numpy scipy sounddevice soundfile soxr librosa webrtcvad-wheels transformers faiss-cpu einops requests onnxruntime local-attention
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

### 实时推理与显存

- 引擎读取模型声明的输出采样率，并统一重采样到 48 kHz 进行实时混音。兼容 40、44.1 和 48 kHz 等使用受支持声码器的 RVC 导出模型。
- AMD RDNA 4（`gfx120x`）原生 ROCm 默认以 FP16 运行 ContentVec 和 RMVPE 的神经网络。合成器和音频处理采用 FP32。需要对比时，可在 PowerShell 中设定 `$env:EASY_RVC_FP16 = "0"` 后启动程序。
- 音色索引按需加载到 CPU。FAISS 的 IVF 近似检索每次最多搜索 48 个分区，只把混合后的特征送回 GPU。将索引强度设为 0 会释放索引内存。
- v1 模型支持 256 维投影索引和与嵌入器匹配的原始 HuBERT 索引。使用原始索引时，先检索再投影到模型所需的 256 维。
- 麦克风采集和变声推理异步运行。音效板独立播放，模型加载或运行失败期间会静音麦克风通道。
- 耳返启动时优先选用 Windows 普通默认播放设备，首页显示实际打开的输出设备。音效板单独使用时，播放结束后恢复默认麦克风。
