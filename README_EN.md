<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="Easy-RVC Icon" />
</p>

<h1 align="center">Easy-RVC</h1>

<p align="center">
  <a href="./README.md">简体中文</a> · <b>English</b> · <a href="./README_JA.md">日本語</a>
</p>

<p align="center">
  An ultra-lightweight real-time RVC voice changer and Soundpad built with a native <b>Rust + GPUI</b> desktop interface and a deeply optimized <b>PyTorch GPU inference engine</b>.<br/>
  Zero browser overhead · Automatic NVIDIA & AMD GPU setup · Fast cold start · Ultra-low VRAM · Tri-lingual UI
</p>

![Easy-RVC Main Window (Light · Terracotta)](docs/screenshots/home-light.png)

---

## Highlights

- **Native Rust + GPUI UI · Tri-Lingual (EN / 简体中文 / 日本語) · 14 Studio Themes**:
  - Parallel cold-start initialization, in-memory model metadata, and near-zero idle CPU/GPU usage when minimized to the system tray.
  - Both the desktop client and the Inno Setup Windows installer auto-detect your OS language (**English / 简体中文 / 日本語**), with **7 color palettes × Light / Dark / System** meeting WCAG AA contrast standards.
- **Full-GPU Realtime Pipeline · Fast Cold Start · Low VRAM**:
  - **Pure-PyTorch INT8 Fused-QKV HuBERT**: zero `transformers` dependency (140×+ faster cold import), with accurate **RVC v1 (layer 9)** and **RVC v2 (layer 12)** feature extraction and strict `.index` dimension matching.
  - **AMD ROCm 7 Fast Cold-Start Path**: bypasses slow MIOpen conv tuning via rocBLAS, replaces `rocFFT` JIT compilation in FCPE & Phase Vocoder with exact precomputed DFT/IDFT GEMMs, and overlaps `rocBLAS` warmup with disk loading — cutting RX 9070 cold warmup from ~40s down to **~8s**.
  - **GPU-Resident INT8 `.index` Retrieval + Unified CUDA/HIP Graph + Reflect-Padded Non-48k Resampling**: runs the entire pipeline in a single graph replay (~830 MB VRAM delta, ~12–25 ms steady-state latency), upgrades 32k/40k → 48k output resampling to a 16-lobe reflect-padded sinc filter, reuses HuBERT/F0 caches across voice swaps, and frees 100% of GPU memory when stopped.
- **Drag-and-Drop `.zip` / `.pth` Import · Favorites · Per-Model Memory**:
  - Drop `.pth`, `.index`, `.zip` model archives, or folders directly onto the window to auto-extract and select them while preserving original filenames.
  - Star favorite voices to pin them to the top, and automatically remember **Pitch** and **Index Similarity** per model.
- **SteamVR-Aware Smart Mic Selection · One-Click Routing · Driverless Local Preview**:
  - Always filters out remote-desktop/loopback dummy devices (`Pico Streaming Speaker` loopback, Parsec, ToDesk, Stereo Mix, etc.); deprioritizes idle VR drivers on the desktop (matching your desktop headset mic) while automatically trusting and following your active Quest (Virtual Desktop), Pico Connect, Oculus, or ALVR headset mic & audio whenever SteamVR (`vrserver.exe`) is running — with full manual override in Settings.
  - Hijacks Windows' default microphone to VB-CABLE when active and cleanly restores it on stop or crash recovery; supports **Preview Voice Locally (No Driver)** to audition voices in your headphones before installing VB-CABLE.
- **Built-in Soundpad + App Audio Capture + Rate-Limit-Free Auto-Updater**:
  - Play local WAV/MP3/FLAC/OGG/M4A clips or capture audio from any running app to **Speakers + Mic**, **Speakers Only**, or **Mic Only**, with per-clip volume (`50%–200%`), click-free 35 ms fade-out, and custom global shortcuts.
  - Rate-limit-free GitHub Releases update check via `/releases/latest` 302 redirects + streaming download + pure-Rust SHA-256 verification, plus one-click **Copy Diagnostics**.

---

## UI Showcase

### 1. Real-Time Voice Changer & Studio Themes

| Dark · Cobalt | Dark · Sage |
| :---: | :---: |
| ![Dark Cobalt](docs/screenshots/home-dark-cobalt.png) | ![Dark Sage](docs/screenshots/home-dark-sage.png) |

| First-Run Onboarding & Model Import | Soundpad & App Audio Capture |
| :---: | :---: |
| ![Onboarding](docs/screenshots/setup-wizard.png) | ![Soundpad](docs/screenshots/soundpad.png) |

### 2. Preferences & Tools

| Model & Sound Folders | GPU Runtime & One-Click Diagnostics |
| :---: | :---: |
| ![Folders](docs/screenshots/settings-folders.png) | ![Runtime](docs/screenshots/settings-runtime.png) |

| Engine Algorithm, Latency & Index | Microphone Selection & VB-CABLE |
| :---: | :---: |
| ![Engine](docs/screenshots/settings-engine.png) | ![Microphone](docs/screenshots/settings-microphone.png) |

| Custom Global Hotkeys | Themes, Dark Mode & Tri-Lingual UI |
| :---: | :---: |
| ![Hotkeys](docs/screenshots/settings-hotkeys.png) | ![Appearance](docs/screenshots/settings-appearance.png) |

---

## Hardware Support

| GPU | Auto-Matched Backend |
| :--- | :--- |
| **NVIDIA RTX 20 / 30 / 40 / 50, GTX 16** | PyTorch CUDA 12.8 (`cu128`) |
| **NVIDIA GTX 10 / 9, MX (Legacy)** | PyTorch 2.7.1 + CUDA 12.6 (`cu126`) |
| **AMD RX 9000 (RDNA 4) / RX 7000 (RDNA 3) / Ryzen AI Max (RDNA 3.5)** | Native Windows AMD ROCm 7 |
| **Integrated / No Discrete GPU** | Local Soundpad & Microphone Tester work out of the box |

---

## Usage Guide

1. **Install & First-Run Setup**:
   - Download `Easy-RVC-Setup-<version>.exe` from [Releases](https://github.com/lumia1998/easy-rvc/releases) and choose your install directory.
   - On launch, Easy-RVC automatically detects existing local CUDA/ROCm PyTorch environments (`uv` / Conda / system Python) and VB-CABLE, or offers one-click setup.
2. **Import Voice Models**:
   - Drag and drop `.pth`, `.index`, `.zip` archives, or model folders onto the window (or click **+ Import**). Original filenames are preserved, and subfolders become filter tabs.
   - Click the star `☆` on any card to pin favorites to the top.
3. **Real-Time Voice Changing & Monitoring**:
   - Select a voice and click **Start Voice Changer** (`Ctrl+Alt+M`). Toggle **Monitor My Voice** to hear yourself live in your headphones.
   - **Pitch tips** (saved per model): Male → Female `+10` to `+12` st; Female → Male `-10` to `-12` st; Same gender around `0` st.
   - **Noise Gate & VAD**: Keep **Voice Only (VAD)** enabled and place the red threshold marker just above your idle room noise floor.
   - Most games and voice apps automatically follow the hijacked Windows default mic; if an app (Discord, OBS, etc.) uses a fixed input device, pick `Easy-RVC Virtual Mic (VB-Audio Virtual Cable)` or `CABLE Output` as its **Input Device**.
4. **Algorithm & Latency Tuning** (**Settings → Engine**):
   - Use **FCPE** for low-latency voice chat and **RMVPE** for singing; choose `160ms` (Fast), `280ms` (Balanced, default), or `440ms` (Quality).
5. **Soundpad, Hotkeys & System Tray**:
   - Drop audio clips into the Soundpad folder, adjust per-clip volume (`50%–200%`) via `...`, or capture any running app's audio.
   - Customize all global hotkeys in **Settings → Hotkeys**.
   - Click or double-click the system tray icon to restore the window; right-click to toggle voice changing or exit cleanly (restoring your original default microphone).

---

## Build & Test from Source

```powershell
# Add Windows SDK x64 bin (fxc.exe & rc.exe) and cargo to PATH
$sdk = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -Last 1).DirectoryName
$env:PATH = "$sdk;$env:USERPROFILE\.cargo\bin;$env:PATH"

# Rust unit tests (55 tests) & Release build
cargo test --locked
cargo build --release --locked

# Python engine unit tests (23 tests)
$env:PYTHONPATH = "engine"
.\engine\.venv\Scripts\python.exe -m unittest discover -s engine\tests -v

# Package single-file Windows installer (requires Inno Setup 6)
.\scripts\build_installer.ps1
```

## Acknowledgments & License

Built on Rust [GPUI](https://www.gpui.rs/) and a streamlined [Applio / RVC](https://github.com/IAHispano/Applio) real-time engine. See [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) for full third-party attributions.

---

## License

This project is licensed under the [MIT License](./LICENSE).
