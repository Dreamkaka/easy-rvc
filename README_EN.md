<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="Easy-RVC Icon" />
</p>

<h1 align="center">Easy-RVC</h1>

<p align="center">
  <a href="./README.md">简体中文</a> · <b>English</b> · <a href="./README_JA.md">日本語</a>
</p>

An ultra-lightweight real-time RVC voice changer and Soundpad built with a native **Rust + GPUI** desktop interface and a deeply optimized **PyTorch GPU inference engine**. Zero browser engine overhead, automatic GPU/runtime discovery, ultra-low VRAM usage, and instant model switching.

![Easy-RVC Main Window](docs/screenshots/home-light.png)

---

## Highlights

- **Native Rust + GPUI UI · Tri-Lingual (EN / 简体中文 / 日本語) · 14 Studio Themes**:
  - Parallel cold-start initialization, in-memory model metadata (zero UI-thread disk I/O), and near-zero idle overhead when minimized to tray.
  - Auto-detects Windows locale for both the desktop app and the Inno Setup Windows installer (with custom install directory selection).
- **Full-GPU Realtime Pipeline & Low VRAM Footprint**:
  - **Pure-PyTorch INT8 Fused-QKV HuBERT**: zero `transformers` dependency (140×+ faster cold import), 100% compatible with standard RVC v1/v2 `.pth` & `.index` models.
  - **GPU-Resident INT8 `.index` Retrieval + Shared CUDA/HIP Graph Pool**: cuts total GPU VRAM delta by **~204 MB** (~850 MB default preset) while maintaining **~12–15 ms** steady-state inference latency.
  - **Instant Model Switching & Zero Idle VRAM**: keeps HuBERT & F0 predictors warm in GPU memory while switching voices (3–5× faster swaps), and releases all caches immediately when voice changing stops.
  - Supports **FCPE** (low-latency chat) and **RMVPE** (singing/vibrato), `160ms / 280ms / 440ms` interval presets, `mmap` fast weight loading, pinned-memory DMA, precomputed Phase Vocoder tables, and NVIDIA TF32 + cuDNN benchmark.
- **Drag-and-Drop `.zip` / `.pth` Import · Favorites · Per-Model Memory**:
  - Drop `.pth`, `.index`, `.zip` model archives, or folders directly onto the window to auto-extract and select them (original model names are always preserved).
  - Star favorite voices to pin them to the top, and automatically remember both **Pitch** and **Index Similarity** per model.
- **Automatic CUDA / AMD ROCm 7 Discovery & Driverless Local Preview**:
  - Automatically scans common local Python/uv/Conda directories (with parallel full-disk fallback and one-click Skip), or installs GPU PyTorch with one click.
  - **Preview Voice Locally (No Driver)**: audition any model straight in your headphones before installing VB-CABLE.
  - One-click **Copy Diagnostics** report (GPU, runtime, audio devices, recent logs) and quiet background GitHub Release update checks.
- **Built-in Soundpad + App Audio Capture + Per-Clip Volume & Smooth Fade-Out**:
  - Play local WAV/MP3/FLAC/OGG/M4A clips or capture audio from any running app to Speakers, Mic, or Both; customize per-clip volume (`50%–200%`) with click-free 35 ms fade-out on stop and custom global shortcuts.

---

## Hardware Support

| GPU | Auto-Matched Backend |
| :--- | :--- |
| **NVIDIA RTX 20/30/40/50, GTX 16** | PyTorch CUDA 12.8 (`cu128`) |
| **NVIDIA GTX 10/9, MX (Legacy)** | PyTorch 2.7.1 + CUDA 12.6 (`cu126`) |
| **AMD RX 9000 (RDNA 4) / RX 7000 (RDNA 3) / Ryzen AI Max (RDNA 3.5)** | Native Windows AMD ROCm 7 |
| **Integrated / No Discrete GPU** | Local Soundpad & Microphone Tester work out of the box |

---

## Quick Start

1. Download `Easy-RVC-Setup-<version>.exe` from [Releases](https://github.com/lumia1998/easy-rvc/releases) and run the installer.
2. On first launch, Easy-RVC automatically detects existing local CUDA/ROCm PyTorch runtimes and VB-CABLE (or offers one-click installation).
3. Drag & drop `.pth` or `.zip` RVC voice models directly into the window (or click **Import**).
4. Pick a voice and click **Start Voice Changer** (`Ctrl+Alt+M`) — or click **Preview Voice Locally** to test in your headphones first.

---

## Build from Source

```powershell
# Add Windows SDK x64 fxc.exe and cargo to PATH
$fxc = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -Last 1).DirectoryName
$env:PATH = "$fxc;$env:USERPROFILE\.cargo\bin;$env:PATH"

cargo test
cargo build --release
.\scripts\build_installer.ps1
```

## Acknowledgments & License

Built on Rust [GPUI](https://www.gpui.rs/) and a streamlined [Applio / RVC](https://github.com/IAHispano/Applio) real-time engine. See [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) for full third-party attributions.
