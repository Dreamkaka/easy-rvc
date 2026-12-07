# Easy-RVC

基于 **Rust + GPUI** 与裁剪版 **Applio RVC 引擎** 的实时变声器和 Soundpad 音效板。项目使用导出的 RVC 音色模型进行推理。

## 核心特性

- **极致轻量原生前端（GPUI）**：启动秒开，无需浏览器内核；收进系统托盘后停止界面刷新，GPU 占用归零。
- **一键切换麦克风**：变声就绪后，Windows 默认录音切换至 VB-CABLE。停止、引擎失败或崩溃重启时，按原先的系统默认和通信默认恢复。
- **多级目录自动扫描**：设置页只需指定模型目录，自动递归发现所有子目录中的 `.pth`（自动过滤训练底模 `G_*/D_*`），并自动配对同目录 `.index`，且**按模型记住上次调好的音调（Pitch）**。
- **分贝门限 + VAD 杂音过滤**：实时可视化音量条 + 门限红线 + 智能人声检测（VAD），自动拦截呼吸声、键盘声和无人声时的背景杂音并跳过推理。
- **内置 Soundpad 音效板 + 全局热键**：本地音效（WAV/MP3/FLAC/OGG/M4A）默认仅在本机试听。顶部可选择播放到扬声器和麦克风、仅扬声器或仅麦克风。右键音效可为本次播放单独选择输出。全屏游戏和托盘后台也可以使用全局热键：
  - `Ctrl + Alt + M`：一键开启/关闭实时变声
  - `Ctrl + Alt + 1` ~ `9`：直接播放音效板前 9 个音效
  - `Ctrl + Alt + 0`：立即停止播放音效

- **应用音源**：让音乐软件开始播放，再在音效板点「选择应用」。右键应用可选择本次输出。「仅麦克风」会将该应用切到虚拟声卡，并在断开时尝试恢复原设备。该模式的应用音量由 Windows 混音器控制。
- **首次关闭友好弹窗**：第一次点击关闭按钮时弹窗询问「最小化到后台（托盘）」还是「直接退出」，支持记住选择并在设置中随时修改。

## 直接运行与打包单文件安装程序

- **客户端内置首次引导（零 `.bat`、无需安装 Rust/Python）**：
  - 直接运行 `easy-rvc.exe`，首次启动会自动检测本机是否安装了 **VB-CABLE 虚拟声卡** 以及 **AI 推理运行环境**。
  - 初始化向导显示推荐后端、存储位置和所需空间。运行环境默认存到 `%LOCALAPPDATA%\EasyRVC\runtime`，可在下载前换盘。安装会验证音频引擎与所选设备，失败或取消后可重试，已有的可用环境会保留。
    - **NVIDIA 显卡**：现代 RTX / GTX 16 使用 CUDA 12.8，老款 GTX 10 / 9 使用 CUDA 12.6（PyTorch 2.7.1）。
    - **支持的 AMD 显卡**：按型号匹配 Windows ROCm 7 架构。驱动或 GPU 测试失败时，可以检查驱动后重试，或选择 CPU。
    - **老款 AMD、Intel 核显或无独显**：向导默认使用 CPU。已有的手动环境可以通过启动检查后继续使用。
- **一键打包标准单文件安装程序 `Easy-RVC-Setup-<version>.exe`**：
  ```powershell
  # 若本机未装 Inno Setup 6，先执行一次：winget install JRSoftware.InnoSetup
  .\scripts\build_installer.ps1
  ```
  编译完成后会在 `dist/` 生成单个标准安装程序，默认装入 `Program Files\Easy-RVC`。
- **开发调试 / 便携目录运行**：也可直接运行 [`start-easy-rvc.bat`](./start-easy-rvc.bat) 或 [`setup-env.bat`](./setup-env.bat)。

## 环境重建参考

### 1. 一键自动配置（推荐）

直接双击根目录的 [`setup-env.bat`](./setup-env.bat)，或按需手动指定后端：

```powershell
# 自动检测显卡并配置
.\setup-env.bat
# 手动指定后端（auto / cuda / cuda-legacy / rocm / zluda / cpu）
.\setup-env.bat -Backend cuda -Force
.\setup-env.bat -Backend rocm -Gfx gfx1201 -Force
```

如需手动执行 `uv` 命令，可参考 [`scripts/setup_env.ps1`](./scripts/setup_env.ps1)。

### 2. 重新编译 GPUI Release 正式版

```powershell
# GPUI Release 构建需将 Windows SDK 的 fxc.exe 与 cargo 加入 PATH
$fxc = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -Last 1).DirectoryName
$env:PATH = "$fxc;$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --release
```

### 3. 首次使用步骤

1. 若系统尚未安装虚拟声卡，在向导中点击 **安装驱动**，按提示确认管理员权限并运行 VB-CABLE 安装程序。按驱动提示重启 Windows 后，Easy-RVC 会自动重新检测。
2. 在首页选择存放 `.pth` 模型的文件夹，或在「设置」里查看推荐下载地址。模型文件夹支持多级子文件夹。
3. 回到「首页变声」，选择音色模型，点击 **立即开启** 即可全局生效。

### 实时推理与显存

- 引擎读取模型声明的输出采样率，并统一重采样到 48 kHz 进行实时混音。兼容 40、44.1 和 48 kHz 等使用受支持声码器的 RVC 导出模型。
- AMD RDNA 4（`gfx120x`）原生 ROCm 默认以 FP16 运行 ContentVec 和 RMVPE 的神经网络。合成器和音频处理采用 FP32。需要对比时，可在 PowerShell 中设定 `$env:EASY_RVC_FP16 = "0"` 后启动程序。
- 音色索引按需加载到 CPU。FAISS 的 IVF 近似检索每次最多搜索 48 个分区，只把混合后的特征送回 GPU。将索引强度设为 0 会释放索引内存。
- v1 模型支持 256 维投影索引和与嵌入器匹配的原始 HuBERT 索引。使用原始索引时，先检索再投影到模型所需的 256 维。
- 麦克风采集和变声推理异步运行。音效板独立播放，模型加载或运行失败期间会静音麦克风通道。
- 耳返启动时优先选用 Windows 普通默认播放设备，首页显示实际打开的输出设备。音效板单独使用时，播放结束后恢复默认麦克风。
