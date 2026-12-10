<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="Easy-RVC Icon" />
</p>

<h1 align="center">Easy-RVC</h1>

<p align="center">
  <b>简体中文</b> · <a href="./README_EN.md">English</a> · <a href="./README_JA.md">日本語</a>
</p>

<p align="center">
  基于 <b>Rust + GPUI</b> 原生桌面前端与深度优化 <b>RVC 实时 GPU 推理引擎</b> 的轻量级实时变声器与 Soundpad 音效板。<br/>
  零浏览器内核 · 自动识别 NVIDIA / AMD 显卡 · 极速冷启动 · 超低显存 · 中/英/日三语开箱即用
</p>

![Easy-RVC 实时变声主界面（浅色 · 暖陶）](docs/screenshots/home-light.png)

---

## 核心特性

- **原生 Rust + GPUI 桌面端 · 三语自动适配 · 14 套工作室主题**：
  - 并行冷启动与内存直读配置，无 Electron/WebView 内存开销；最小化到系统托盘后自动暂停高频刷新与 GPU 轮询，待机占用近乎为零。
  - 应用界面与 Windows 安装程序均支持 **简体中文 / English / 日本語** 自动跟随系统语言切换，支持 **7 套配色（暖陶 / 松烟 / 琥珀 / 墨岩 / 钴蓝 / 绛红 / 绛紫）× 浅色 / 深色 / 跟随系统**（全套通过 WCAG AA 对比度校验）。
- **全链路 GPU 实时加速 · 极速冷启动 · 超低显存**：
  - **纯 PyTorch INT8 + Fused-QKV HuBERT**：彻底移除重型 `transformers` 依赖，冷导入提速 **140×+**；完整兼容标准 **RVC v1（第 9 层特征）** 与 **RVC v2（第 12 层特征）** `.pth` / `.index` 模型。
  - **AMD ROCm 7 深度冷启动优化**：绕过 MIOpen 慢速在线卷积搜索并采用精确预计算 DFT/IDFT 矩阵替代 `rocFFT` 编译，叠加 `rocBLAS` 并行预热与 `ROCFFT_RTC_CACHE_PATH` 缓存，RX 9070 冷启动预热从 ~40s 直降至 **~8s**。
  - **GPU 常驻 INT8 `.index` 检索 + 统一 CUDA/HIP Graph**：将特征提取、F0、Index 融合、合成网络、反射填充高阶重采样（32k/40k → 48k）与 SOLA 相位声码器合并为单次 Graph 回放，显存增量约 **~830 MB**，稳态推理 **~12–25 ms**；跨模型切换复用 HuBERT/F0 缓存实现秒切，停止变声后立刻释放全部显存。
- **拖放导入模型 · 收藏置顶 · 单模型参数记忆**：
  - 直接将 `.pth` / `.index` / `.zip` 模型包或文件夹拖进窗口即可自动解压导入（保留原始模型文件名不改名），按模型独立记住 **音调（Pitch）** 与 **音色相似度（Index）**，支持常用音色星标置顶。
- **SteamVR 感知智能选麦 · 一键接管虚拟麦克风 · 崩溃安全恢复**：
  - 始终过滤远控/回环假麦（UU 远程 / ToDesk / 向日葵 / 立体声混音 / `Pico Streaming Speaker` 回环阵列）；**SteamVR 未启动时**自动降低闲置 VR 驱动优先级并优先匹配桌面耳麦；**SteamVR 运行中（检测到 `vrserver.exe`）**自动信任并切到当前 Quest（Virtual Desktop）/ Pico 互联 / Oculus / ALVR 等 VR 头显默认麦与监听输出（也可随时在设置中手动锁定任意设备）。
  - 开启变声自动接管 Windows 默认麦克风至 VB-CABLE；停止、退出或异常崩溃重启时自动还原原默认麦克风，不留脏状态；未安装驱动前也可一键 **「本机试听变声（免装驱动）」**。
- **内置 Soundpad 音效板 + 应用音源捕获 + 免限流在线更新**：
  - 支持 WAV / MP3 / FLAC / OGG / M4A 本地音效与任意软件音频捕获（如音乐播放器/浏览器），支持单曲独立音量（`50%–200%`）、停止 35ms 平滑淡出与自定义全局快捷键。
  - 内置基于 GitHub Releases 302 跳转的**免 API 限流**版本检测与 SHA-256 校验安装器升级，并支持一键复制完整系统诊断报告。

---

## 界面预览

### 1. 实时变声与深浅工作室主题

| 深色 · 钴蓝（Cobalt） | 深色 · 松烟（Sage） |
| :---: | :---: |
| ![深色钴蓝](docs/screenshots/home-dark-cobalt.png) | ![深色松烟](docs/screenshots/home-dark-sage.png) |

| 新手空态与拖放导入引导 | Soundpad 音效板与应用音源 |
| :---: | :---: |
| ![新手引导与模型导入](docs/screenshots/setup-wizard.png) | ![Soundpad 音效板](docs/screenshots/soundpad.png) |

### 2. 偏好设置全览

| 模型与音效目录（内置国内直连模型库） | 显卡运行环境与一键诊断 |
| :---: | :---: |
| ![模型与音效目录](docs/screenshots/settings-folders.png) | ![显卡运行环境](docs/screenshots/settings-runtime.png) |

| 声音算法、延迟预设与音色相似度 | 麦克风智能选麦与 VB-CABLE 路由 |
| :---: | :---: |
| ![声音算法与延迟](docs/screenshots/settings-engine.png) | ![麦克风与 VB-CABLE](docs/screenshots/settings-microphone.png) |

| 全局快捷键（实时按键录制） | 7 套配色、明暗模式与中/英/日三语 |
| :---: | :---: |
| ![全局快捷键](docs/screenshots/settings-hotkeys.png) | ![外观与配色设置](docs/screenshots/settings-appearance.png) |

---

## 硬件与运行环境支持

| 显卡类型 | 自动匹配推理后端 |
| :--- | :--- |
| **NVIDIA RTX 20 / 30 / 40 / 50、GTX 16 系列** | PyTorch CUDA 12.8（`cu128`） |
| **NVIDIA GTX 10 / 9、MX 等老卡** | PyTorch 2.7.1 + CUDA 12.6（`cu126`） |
| **AMD RX 9000 (RDNA 4) / RX 7000 (RDNA 3) / Ryzen AI Max (RDNA 3.5)** | Windows 原生 AMD ROCm 7（按 `gfx` 架构自动匹配） |
| **核显 / 无独显** | 本地 Soundpad 音效板试听与麦克风测试开箱可用 |

> 推理依赖默认安装在 `%LOCALAPPDATA%\EasyRVC\runtime`（可在向导或「设置 → 运行环境」中自定义更短路径，自动满足 Windows ROCm 路径长度安全上限）。简体中文系统默认自动启用国内下载加速源（南大 PyTorch / 阿里云 & 清华 PyPI / npmmirror Python / HF-Mirror 权重），可在「设置 → 运行环境」随时切换为 `自动 / 国内镜像 / 官方源`，且任意源失败均会自动回退备用源。

---

## 详细使用指南

### 第一步：安装与环境就绪

1. 前往 [Releases](https://github.com/lumia1998/easy-rvc/releases) 下载最新 `Easy-RVC-Setup-<version>.exe`，按引导选择安装目录并启动（安装程序自动跟随系统语言显示中文 / English / 日本語）。
2. 首次启动会自动检测本地 PyTorch（支持复用本机已有的 `uv` / Conda / 系统 Python CUDA 或 ROCm 环境）与 **VB-CABLE 虚拟麦克风驱动**：
   - 未检测到 GPU 推理环境时，点击 **「安装依赖」** 一键自动配置；
   - 未安装虚拟麦克风驱动时，点击 **「安装驱动」** 并在弹出的 VB-Audio 窗口点击 `Install Driver`（若提示重启请先重启系统）。
   - 如果暂时不想装驱动，也完全可以先用 **「本机试听变声（免装驱动）」** 在耳机里体验变声效果。

### 第二步：导入与管理 RVC 声音模型

- **拖放导入（最推荐）**：直接把下载好的 `.pth`、`.index`、`.zip` 模型压缩包或整个模型文件夹拖进主窗口，软件会自动安全解压到模型目录并保留原始模型名称。
- **点击导入 / 在线获取**：也可以点击顶部 **「+ 导入模型」** 选择文件，或通过「设置 → 模型与音效」直达 **魔搭 ModelScope（国内直连）** 与 **HuggingFace** RVC 模型库。
- **收藏与分类**：点击模型卡片右上角的星标 `☆` 可置顶常用音色并通过顶部 `★ 收藏` 一键筛选；子文件夹会自动识别为顶部分类标签。

### 第三步：开启实时变声、调音调与降噪门限

1. 在左侧列表选中音色，右侧面板点击 **「开启实时变声」**（默认快捷键 `Ctrl+Alt+M`）。
2. **调音调（Pitch，按模型自动记住）**：
   - 男声 → 女声 / 二次元少女：通常设为 **`+10` ~ `+12` st**；
   - 女声 → 男声：通常设为 **`-10` ~ `-12` st**；
   - 同性别换音色：设为 **`0` st** 上下微调。
3. **调降噪与门限（防键盘声/电流声）**：
   - 保持 **「只传人声（VAD）」** 开启；
   - 不说话时观察实时电平条跳动位置，将 **红线门限** 拖到环境底噪右侧一点点即可在安静时完全静音、节省 GPU 算力。
4. **开启监听**：打开右侧 **「监听我的变声」** 开关，即可在自己的耳机里实时听到变声后的声音。
5. **在游戏 / 语音软件中使用**：开启变声后 Easy-RVC 会自动把 Windows 默认麦克风切为 `Easy-RVC 虚拟麦克风 (VB-Audio Virtual Cable)`，绝大多数游戏与语音软件无需额外设置；若个别软件（如 Discord / QQ / YY / OBS）指定了固定设备，只需在其语音设置的**输入设备（麦克风）**中选择 `Easy-RVC 虚拟麦克风` 或 `CABLE Output`（**不要改输出扬声器**）。

### 第四步：算法与延迟预设调优

在 **「设置 → 算法与延迟」** 中按使用场景选择：
- **音高提取算法**：日常开黑聊天选 **FCPE（低延迟、显存低）**；唱歌、戏腔或大跨度转音选 **RMVPE（音高更稳）**。
- **处理间隔预设**：
  - `极速 160ms`：极致跟手，适合快节奏 FPS / 对话；
  - `均衡 280ms`（默认推荐）：延迟与音质最佳平衡；
  - `高质 440ms`：更长语音上下文，适合录播、唱歌与朗读。
- **音色相似度（Index）**：仅对带 `IDX` 徽标的模型生效，默认 `50%`；想更贴近目标角色原声可调高到 `65%–75%`，想咬字更自然可降到 `20%–35%`（同样按模型独立记忆）。

### 第五步：Soundpad 音效板与软件音源

1. 切换到左侧 **「音效板」**，点击 **「打开目录」** 放入 WAV / MP3 / FLAC / OGG / M4A 音频即可自动识别。
2. 选择 **播放去向**：
   - **扬声器和麦克风**：自己和语音频道里的队友同时听到；
   - **仅扬声器**：仅本机试听（无需安装 Python 或 VB-CABLE 即可使用）；
   - **仅麦克风**：只发给队友，不打扰自己。
3. **单曲音量与快捷键**：点击每个音效卡片的 `...` 可单独调节 `50%–200%` 音量增益；点击 **「选择应用」** 可直接捕获浏览器、网易云、QQ 音乐等软件的声音发送到麦克风。
4. **全局热键自定义**：前往 **「设置 → 快捷键」** 可直接按键录制开关变声、停止音效与 `1~9` 音效槽位快捷键（默认 `Ctrl+Alt+M` / `Ctrl+Alt+0` / `Ctrl+Alt+1~9`），冲突时会自动高亮提示。

### 第六步：托盘待机与在线更新

- 关闭窗口可选择收进系统托盘；**左键单击或双击**托盘图标直接唤回主界面，**右键**可快捷开关变声或退出并恢复原默认麦克风。
- 前往 **「设置」** 顶部点击 **「检查更新」** 即可自动检测最新 GitHub Release、流式下载并通过 SHA-256 校验后一键启动安装升级。

---

## 常见问题（FAQ）

- **Q：开了「监听我的变声」却听不到声音，电平一直是 `-90 dB`？**
  - 前往 **「设置 → 麦克风」** 检查当前选中的「实际输入设备」是不是你的真实耳麦，点击右上角 **「测试麦克风」** 确认说话时电平条有跳动；同时确认门限红线没有拉得过高（一般 `-48 dB` ~ `-40 dB` 即可）。
- **Q：队友听到的还是我的原声？**
  - 先确认左下角显示绿色 **「虚拟麦已就绪」**，再进入对应游戏或语音软件（Discord / QQ / KOOK / YY）的音频设置，把**麦克风输入设备**手动选为 `Easy-RVC 虚拟麦克风 (VB-Audio Virtual Cable)`。
- **Q：遇到环境报错如何快速反馈排查？**
  - 进入 **「设置 → 运行环境」** 点击右上角 **「复制诊断信息」**，一键复制显卡、PyTorch/ROCm/CUDA、音频设备与最近日志到剪贴板，发 Issue 时粘贴即可快速定位。

---

## 从源码构建与测试

### 1. 编译 Release 版本

```powershell
# GPUI Release 构建与图标嵌入需将 Windows SDK x64 bin（含 fxc.exe 与 rc.exe）及 cargo 加入 PATH
$sdk = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -Last 1).DirectoryName
$env:PATH = "$sdk;$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --release --locked
```

### 2. 打包单文件 Windows 安装程序

```powershell
# 若本机未装 Inno Setup 6，先执行：winget install JRSoftware.InnoSetup
.\scripts\build_installer.ps1
```

编译完成后会在 `dist/` 生成 `Easy-RVC-Setup-<version>.exe`。本地开发调试也可直接运行 [`start-easy-rvc.bat`](./start-easy-rvc.bat)。

### 3. 运行单元测试

```powershell
# Rust 单元测试（55 项，含日语 i18n 100% 覆盖率、ICO 解码、虚拟麦过滤与更新解析校验）
cargo test --locked

# Python 引擎单元测试（23 项，含 RVC v1/v2、反射填充重采样、VAD 与 Soundpad 混音）
$env:PYTHONPATH = "engine"
.\engine\.venv\Scripts\python.exe -m unittest discover -s engine\tests -v
```

---

## 致谢与第三方声明

核心推理模块基于开源 [Applio / RVC](https://github.com/IAHispano/Applio) 裁剪优化，桌面 UI 基于 Rust [GPUI](https://www.gpui.rs/) 构建。完整开源许可与归属信息请见 [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md)。

---

## 开源协议

本项目采用 [MIT License](./LICENSE) 开源。
