# Easy-RVC

基于 **Rust + GPUI** 原生桌面前端与深度优化 **RVC 实时推理引擎** 的轻量级实时变声器与 Soundpad 音效板。无需浏览器内核，开箱自动检测显卡与本地环境，兼顾极低延迟与极简上手体验。

![Easy-RVC 实时变声主界面（浅色 · 暖陶）](docs/screenshots/home-light.png)

---

## 核心特性

- **原生 GPUI 桌面前端 + 14 套工作室主题**：启动秒开、低内存占用；支持 **7 套配色（暖陶 / 松烟 / 琥珀 / 墨岩 / 钴蓝 / 绛红 / 绛紫）× 浅色 / 深色 / 跟随系统**，全部满足 WCAG AA 对比度标准；收进托盘后自动暂停 GPU 监控与高频刷新，待机占用近乎为零。
- **全链路 GPU 实时推理加速**：
  - **纯 PyTorch HuBERT / ContentVec**：摆脱重型 `transformers` 依赖，冷启动导入提速 **140×+**，100% 兼容标准 RVC v1/v2 `.pth` 与 `.index` 模型；
  - **GPU 常驻 `.index` 检索 + 全链路 CUDA / HIP Graph**：开启音色相似度融合（Index）时依然全程运行在 GPU 与 CUDA Graph / SOLA Graph 中，消除 CPU↔GPU 反复同步；
  - 支持 **FCPE（低延迟聊天）** 与 **RMVPE（唱歌/转音）** 双音高提取算法，以及 `160ms / 280ms / 440ms` 三档延迟预设。
- **智能环境检测与一键安装（NVIDIA CUDA + AMD 原生 ROCm 7）**：
  - 首次启动先检测本地常见目录（含 **`uv`、`Conda`、系统 Python 与虚拟环境**）以及 **VB-CABLE** 虚拟声卡驱动；
  - 常见目录未命中时自动**多线程并行全盘扫描**（实时展示磁盘进度与目录数，支持一键「跳过扫描」）；
  - 若已有 GPU 版 PyTorch 仅缺音频小依赖，自动 `.pth` 复用并补齐；若全盘均未安装，弹窗提示并提供 **「安装依赖」** 按钮，自动复用本机 `uv` 与缓存。
- **一键接管麦克风 & 崩溃安全恢复**：开启变声后自动切换 Windows 默认麦克风至 VB-CABLE；停止、异常退出或重启时自动还原原默认麦克风，不留脏状态。
- **分贝门限 + WebRTC VAD 杂音过滤**：实时电平表与降噪门限红线 `1:1` 对齐，自动过滤呼吸声、键盘声和背景杂音并在静音时跳过推理。
- **内置 Soundpad 音效板 + 应用音源 + 自定义全局快捷键**：
  - 支持 WAV / MP3 / FLAC / OGG / M4A 本地音效与任意软件音频捕获（如音乐播放器/浏览器）；
  - 三种清晰去向：**扬声器和麦克风** / **仅扬声器（免装推理环境即可试听）** / **仅麦克风**；
  - 所有全局热键均可在 **「设置 → 快捷键」** 中直接按键录制并实时生效（默认 `Ctrl+Alt+M` 开关变声、`Ctrl+Alt+0` 停止音效、`Ctrl+Alt+1~9` 播放音效）。

---

## 界面预览

### 1. 实时变声与多套工作室主题

| 深色 · 钴蓝（Cobalt） | 深色 · 松烟（Sage） |
| :---: | :---: |
| ![深色钴蓝](docs/screenshots/home-dark-cobalt.png) | ![深色松烟](docs/screenshots/home-dark-sage.png) |

| 快捷明暗 / 配色浮窗 | 外观、配色与关闭行为设置 |
| :---: | :---: |
| ![快捷配色浮窗](docs/screenshots/theme-palette-popover.png) | ![外观与配色设置](docs/screenshots/settings-appearance.png) |

### 2. 首次环境检测向导 & Soundpad 音效板

| 首次环境检测与配置（PyTorch + VB-CABLE） | Soundpad 音效板 & 应用音源 |
| :---: | :---: |
| ![首次环境检测向导](docs/screenshots/setup-wizard.png) | ![Soundpad 音效板](docs/screenshots/soundpad.png) |

### 3. 偏好设置全览

| 模型与音效目录（内置模型库直达） | 显卡运行环境（CUDA / ROCm 状态） |
| :---: | :---: |
| ![模型与音效目录](docs/screenshots/settings-folders.png) | ![运行环境](docs/screenshots/settings-runtime.png) |

| 声音算法、延迟预设与音色相似度 | 麦克风测试、虚拟声卡与路由说明 |
| :---: | :---: |
| ![算法与延迟](docs/screenshots/settings-engine.png) | ![麦克风与虚拟声卡](docs/screenshots/settings-microphone.png) |

| 自定义全局快捷键（实时按键录入） |
| :---: |
| ![全局快捷键](docs/screenshots/settings-hotkeys.png) |

---

## 硬件与运行环境支持

| 显卡类型 | 自动匹配方案 |
| :--- | :--- |
| **NVIDIA RTX 20 / 30 / 40 / 50、GTX 16 系列** | PyTorch CUDA 12.8（`cu128`） |
| **NVIDIA GTX 10 / 9、MX 等老卡** | PyTorch 2.7.1 + CUDA 12.6（`cu126`） |
| **AMD RX 9000 (RDNA 4) / RX 7000 (RDNA 3) / Ryzen AI Max (RDNA 3.5)** | Windows 原生 AMD ROCm 7（按 `gfx` 架构自动匹配） |
| **核显 / 无独显** | 本地 Soundpad 音效板试听与麦克风测试可正常使用 |

> 依赖默认安装在 `%LOCALAPPDATA%\EasyRVC\runtime`（支持在弹窗或「设置 → 运行环境」中自定义更短路径，自动满足 Windows ROCm `MAX_PATH` 安全上限）。

---

## 快速开始

1. 从 [Releases](https://github.com/lumia1998/easy-rvc/releases) 下载 `Easy-RVC-Setup-<version>.exe` 安装并启动。
2. 首次启动会自动检测本机 PyTorch（含 `uv` / Conda / 全盘扫描）与 VB-CABLE 驱动：
   - 已有本地 CUDA / ROCm PyTorch 时会自动复用并补齐轻量音频依赖；
   - 若未检测到依赖，在弹窗或「设置 → 运行环境」点击 **安装依赖** 即可一键完成；
   - 若尚未安装虚拟麦克风驱动，点击 **安装驱动**，在弹出的 VB-Audio 窗口中点击 `Install Driver`（如提示重启请先重启 Windows）。
3. 将解压后的 `.pth` 模型（及可选 `.index` 文件）放入模型文件夹（支持多级子目录，按模型自动记忆音调 Pitch）。
4. 回到 **实时变声** 页选择音色，点击 **开启实时变声**（或按 `Ctrl+Alt+M`）即可生效。若某款游戏或语音软件未跟随系统默认麦克风，在该软件语音设置中将输入设备选为 `CABLE Output` 即可。

---

## 从源码构建与打包安装程序

### 1. 编译 Release 版本

```powershell
# GPUI Release 构建需将 Windows SDK 的 fxc.exe 与 cargo 加入 PATH
$fxc = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -Last 1).DirectoryName
$env:PATH = "$fxc;$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --release
```

### 2. 打包单文件 Windows 安装程序

```powershell
# 若本机未装 Inno Setup 6，先执行：winget install JRSoftware.InnoSetup
.\scripts\build_installer.ps1
```

编译完成后会在 `dist/` 生成 `Easy-RVC-Setup-<version>.exe`。开发调试也可直接运行 [`start-easy-rvc.bat`](./start-easy-rvc.bat)。

### 3. 运行测试

```powershell
# Rust 单元测试（42 项）
cargo test

# Python 实时音频与声码器单元测试（21 项）
$env:PYTHONPATH = "engine"
.\engine\.venv\Scripts\python.exe -m unittest discover -s engine\tests -v
```

---

## 致谢与第三方声明

核心推理模块基于开源 [Applio / RVC](https://github.com/IAHispano/Applio) 裁剪优化，桌面 UI 基于 Rust [GPUI](https://www.gpui.rs/) 构建。完整开源许可与归属信息请见 [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md)。
