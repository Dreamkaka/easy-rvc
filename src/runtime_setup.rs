//! Native GPU backend auto-detection and windowless Python/PyTorch runtime installer.
//!
//! Installs into `%LOCALAPPDATA%\EasyRVC\runtime` (writable even when Easy-RVC is installed
//! under `C:\Program Files\Easy-RVC`) with zero visible console/batch windows.

use crate::config::managed_runtime_dir;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeBackend {
    /// Modern NVIDIA RTX 20/30/40/50 & GTX 16 -> PyTorch CUDA 12.8
    Cuda,
    /// Older NVIDIA GTX 10/9 (Pascal/Maxwell) -> PyTorch 2.7.1 + CUDA 12.6
    CudaLegacy,
    /// AMD RDNA 4 (RX 9000) / RDNA 3 (RX 7000) / RDNA 3.5 (AI Max) -> native Windows ROCm 7
    Rocm,
    /// Older AMD RX 6000 / RX 5000 / Vega -> CUDA 12.6 PyTorch paired with HIP SDK + ZLUDA
    Zluda,
    /// Universal CPU fallback (Intel iGPU / older AMD / no discrete GPU)
    Cpu,
}

impl RuntimeBackend {
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Cuda => "NVIDIA CUDA 12.8",
            Self::CudaLegacy => "NVIDIA CUDA 12.6 (老卡)",
            Self::Rocm => "AMD ROCm 7 (原生)",
            Self::Zluda => "AMD ZLUDA (RX 6000/5000)",
            Self::Cpu => "CPU 通用模式",
        }
    }

    pub fn short_label_en(self) -> &'static str {
        match self {
            Self::Cuda => "NVIDIA CUDA 12.8",
            Self::CudaLegacy => "NVIDIA CUDA 12.6 (Legacy)",
            Self::Rocm => "AMD ROCm 7 (Native)",
            Self::Zluda => "AMD ZLUDA (RX 6000/5000)",
            Self::Cpu => "CPU Universal",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetectedGpuPlan {
    pub all_gpus: Vec<String>,
    pub primary_gpu: String,
    pub recommended: RuntimeBackend,
    pub rocm_gfx: Option<&'static str>,
    pub is_legacy_amd: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SetupPhase {
    #[default]
    Idle,
    DownloadingUv,
    CreatingVenv,
    InstallingTorch,
    InstallingDeps,
    Verifying,
    Done,
    Failed,
}

impl SetupPhase {
    pub fn is_busy(self) -> bool {
        matches!(
            self,
            Self::DownloadingUv
                | Self::CreatingVenv
                | Self::InstallingTorch
                | Self::InstallingDeps
                | Self::Verifying
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct RuntimeSetupSnapshot {
    pub phase: SetupPhase,
    pub progress: f32,
    pub detail: String,
    pub last_log: String,
    pub verify_summary: Option<String>,
    pub error: Option<String>,
    pub installed_backend: Option<RuntimeBackend>,
}

pub struct RuntimeManager {
    state: Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: Arc<AtomicBool>,
}

impl RuntimeManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(RuntimeSetupSnapshot::default())),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self) -> RuntimeSetupSnapshot {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn start_install(&self, backend: RuntimeBackend, rocm_gfx: Option<&'static str>) {
        {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            if st.phase.is_busy() {
                return;
            }
            *st = RuntimeSetupSnapshot {
                phase: SetupPhase::DownloadingUv,
                progress: 0.06,
                detail: "正在准备运行环境工具 (uv)...".into(),
                last_log: String::new(),
                verify_summary: None,
                error: None,
                installed_backend: Some(backend),
            };
        }

        self.cancel.store(false, Ordering::SeqCst);
        let state = Arc::clone(&self.state);
        let cancel = Arc::clone(&self.cancel);

        std::thread::spawn(move || {
            let result = run_install_pipeline(backend, rocm_gfx, &state, &cancel);
            if let Ok(mut st) = state.lock() {
                match result {
                    Ok(summary) => {
                        st.phase = SetupPhase::Done;
                        st.progress = 1.0;
                        st.detail = "推理环境已就绪，可以开始实时变声！".into();
                        st.verify_summary = Some(summary);
                        st.error = None;
                    }
                    Err(err) => {
                        st.phase = SetupPhase::Failed;
                        st.detail = "环境配置未完成".into();
                        st.error = Some(err);
                    }
                }
            }
        });
    }
}

pub fn detect_gpu_plan() -> DetectedGpuPlan {
    let gpus = enumerate_hardware_gpus();
    classify_gpus(&gpus)
}

#[cfg(windows)]
fn enumerate_hardware_gpus() -> Vec<String> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };

    let mut out = Vec::new();
    unsafe {
        let Ok(factory): Result<IDXGIFactory1, _> = CreateDXGIFactory1() else {
            return out;
        };
        let mut idx = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(idx) {
            idx += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue;
            }
            let nul = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..nul])
                .trim()
                .to_string();
            let low = name.to_lowercase();
            if name.is_empty()
                || low.contains("microsoft basic")
                || low.contains("parsec")
                || low.contains("virtual")
                || low.contains("indirect")
                || low.contains("luminoncore")
            {
                continue;
            }
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn enumerate_hardware_gpus() -> Vec<String> {
    Vec::new()
}

pub fn resolve_amd_rocm_gfx(gpu_name: &str) -> Option<&'static str> {
    let u = gpu_name.to_uppercase();
    if u.contains("9070") || u.contains("R9700") {
        Some("gfx1201")
    } else if u.contains("9060") {
        Some("gfx1200")
    } else if u.contains("7900") || u.contains("W7900") || u.contains("W7800") {
        Some("gfx1100")
    } else if u.contains("7800") || u.contains("7700 XT") || u.contains("W7700") || u.contains("V710") {
        Some("gfx1101")
    } else if u.contains("7600") || u.contains("7700S") {
        Some("gfx1102")
    } else if u.contains("8060S") || u.contains("8050S") || u.contains("AI MAX") {
        Some("gfx1151")
    } else {
        None
    }
}

fn is_legacy_nvidia(gpu_name: &str) -> bool {
    let u = gpu_name.to_uppercase();
    [
        "GTX 10", "GTX 9", "GT 1030", "MX1", "MX2", "MX3", "TITAN X", "QUADRO P", "QUADRO M",
    ]
    .iter()
    .any(|pat| u.contains(pat))
}

fn is_legacy_discrete_amd(gpu_name: &str) -> bool {
    let u = gpu_name.to_uppercase();
    [
        "RX 6", "RX 5", "VEGA", "RADEON VII", "PRO W6",
    ]
    .iter()
    .any(|pat| u.contains(pat))
}

pub fn classify_gpus(gpus: &[String]) -> DetectedGpuPlan {
    if gpus.is_empty() {
        return DetectedGpuPlan {
            all_gpus: Vec::new(),
            primary_gpu: "未检测到独立显卡".into(),
            recommended: RuntimeBackend::Cpu,
            rocm_gfx: None,
            is_legacy_amd: false,
        };
    }

    // 1. Prefer NVIDIA discrete GPU
    if let Some(nv) = gpus.iter().find(|g| {
        let u = g.to_uppercase();
        u.contains("NVIDIA") || u.contains("GEFORCE") || u.contains("RTX") || u.contains("GTX")
    }) {
        let recommended = if is_legacy_nvidia(nv) {
            RuntimeBackend::CudaLegacy
        } else {
            RuntimeBackend::Cuda
        };
        return DetectedGpuPlan {
            all_gpus: gpus.to_vec(),
            primary_gpu: nv.clone(),
            recommended,
            rocm_gfx: None,
            is_legacy_amd: false,
        };
    }

    // 2. Native Windows ROCm 7 AMD GPU (RX 9000 / RX 7000 / Ryzen AI Max)
    let amd_gpus: Vec<&String> = gpus
        .iter()
        .filter(|g| {
            let u = g.to_uppercase();
            u.contains("AMD") || u.contains("RADEON")
        })
        .collect();

    for amd in &amd_gpus {
        if let Some(gfx) = resolve_amd_rocm_gfx(amd) {
            return DetectedGpuPlan {
                all_gpus: gpus.to_vec(),
                primary_gpu: (*amd).clone(),
                recommended: RuntimeBackend::Rocm,
                rocm_gfx: Some(gfx),
                is_legacy_amd: false,
            };
        }
    }

    // 3. Older discrete AMD GPU (RX 6000 / RX 5000 / Vega)
    if let Some(old_amd) = amd_gpus.iter().find(|g| is_legacy_discrete_amd(g)) {
        return DetectedGpuPlan {
            all_gpus: gpus.to_vec(),
            primary_gpu: (*old_amd).clone(),
            recommended: RuntimeBackend::Zluda,
            rocm_gfx: None,
            is_legacy_amd: true,
        };
    }

    // 4. Integrated AMD / Intel / other -> CPU fallback
    DetectedGpuPlan {
        all_gpus: gpus.to_vec(),
        primary_gpu: gpus[0].clone(),
        recommended: RuntimeBackend::Cpu,
        rocm_gfx: None,
        is_legacy_amd: false,
    }
}

fn update_status(
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    phase: SetupPhase,
    progress: f32,
    detail: impl Into<String>,
) {
    if let Ok(mut st) = state.lock() {
        st.phase = phase;
        st.progress = progress;
        st.detail = detail.into();
    }
}

fn push_log(state: &Arc<Mutex<RuntimeSetupSnapshot>>, line: &str) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut st) = state.lock() {
        st.last_log = trimmed.chars().take(120).collect();
    }
}

fn run_hidden_command(
    program: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: &Arc<AtomicBool>,
) -> Result<String, String> {
    if cancel.load(Ordering::SeqCst) {
        return Err("已取消环境配置".into());
    }
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动 {}: {e}", program.display()))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let state_err = Arc::clone(state);
    let err_thread = std::thread::spawn(move || {
        let mut last = String::new();
        if let Some(err) = stderr {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    push_log(&state_err, &line);
                    last = line;
                }
            }
        }
        last
    });

    let mut collected_out = String::new();
    if let Some(out) = stdout {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if !line.trim().is_empty() {
                push_log(state, &line);
                if !collected_out.is_empty() {
                    collected_out.push('\n');
                }
                collected_out.push_str(&line);
            }
            if cancel.load(Ordering::SeqCst) {
                let _ = child.kill();
                break;
            }
        }
    }

    // Poll wait so cancellation works even when stdout is quiet
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("已取消环境配置".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(120)),
            Err(e) => return Err(format!("等待子进程失败: {e}")),
        }
    };

    let last_err = err_thread.join().unwrap_or_default();
    if !status.success() {
        let detail = if !last_err.is_empty() {
            last_err
        } else if !collected_out.is_empty() {
            collected_out
        } else {
            format!("进程退出码 {:?}", status.code())
        };
        return Err(detail);
    }
    Ok(collected_out)
}

fn ensure_uv(
    tools_dir: &Path,
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: &Arc<AtomicBool>,
) -> Result<PathBuf, String> {
    let mut candidates = vec![tools_dir.join("uv.exe")];
    if let Ok(profile) = std::env::var("USERPROFILE") {
        candidates.push(PathBuf::from(&profile).join(".local").join("bin").join("uv.exe"));
        candidates.push(PathBuf::from(&profile).join(".cargo").join("bin").join("uv.exe"));
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            candidates.push(dir.join("uv.exe"));
        }
    }
    for c in candidates {
        if c.is_file() {
            return Ok(c);
        }
    }

    std::fs::create_dir_all(tools_dir).map_err(|e| format!("无法创建工具目录: {e}"))?;
    let zip_path = tools_dir.join("uv.zip");
    let ps_cmd = format!(
        "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
         Invoke-WebRequest -Uri 'https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-pc-windows-msvc.zip' -OutFile '{}' -UseBasicParsing; \
         Expand-Archive -Path '{}' -DestinationPath '{}' -Force; \
         Remove-Item -Path '{}' -Force -ErrorAction SilentlyContinue",
        zip_path.display(),
        zip_path.display(),
        tools_dir.display(),
        zip_path.display()
    );

    update_status(
        state,
        SetupPhase::DownloadingUv,
        0.10,
        "正在下载便携包管理器 uv（无需预装 Python）...",
    );
    run_hidden_command(
        Path::new("powershell"),
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd],
        &[],
        state,
        cancel,
    )
    .map_err(|e| format!("下载 uv 失败，请检查网络连接：{e}"))?;

    for entry in walkdir::WalkDir::new(tools_dir).into_iter().flatten() {
        if entry.file_type().is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("uv.exe"))
        {
            return Ok(entry.into_path());
        }
    }
    Err("下载完成后未找到 uv.exe".into())
}

fn run_install_pipeline(
    backend: RuntimeBackend,
    rocm_gfx: Option<&'static str>,
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: &Arc<AtomicBool>,
) -> Result<String, String> {
    let runtime_dir = managed_runtime_dir();
    let tools_dir = runtime_dir.join("tools");
    let python_dir = runtime_dir.join(".python");
    let venv_dir = runtime_dir.join(".venv");
    let venv_py = venv_dir.join("Scripts").join("python.exe");

    std::fs::create_dir_all(&runtime_dir).map_err(|e| format!("无法创建运行时目录: {e}"))?;

    let uv = ensure_uv(&tools_dir, state, cancel)?;

    update_status(
        state,
        SetupPhase::CreatingVenv,
        0.22,
        "正在拉取独立 Python 3.12 并创建隔离环境...",
    );
    if venv_dir.exists() {
        let _ = std::fs::remove_dir_all(&venv_dir);
    }

    let py_dir_str = python_dir.to_string_lossy().to_string();
    let venv_str = venv_dir.to_string_lossy().to_string();
    let venv_py_str = venv_py.to_string_lossy().to_string();
    let uv_envs = [
        ("UV_PYTHON_INSTALL_DIR", py_dir_str.as_str()),
        ("UV_LINK_MODE", "copy"),
        ("PYTHONUTF8", "1"),
    ];

    run_hidden_command(&uv, &["venv", &venv_str, "--python", "3.12"], &uv_envs, state, cancel)
        .map_err(|e| format!("创建 Python 3.12 环境失败：{e}"))?;

    let gfx = rocm_gfx.unwrap_or("gfx1201");
    let torch_label = match backend {
        RuntimeBackend::Cuda => "PyTorch (NVIDIA CUDA 12.8)".to_string(),
        RuntimeBackend::CudaLegacy => "PyTorch 2.7.1 (NVIDIA CUDA 12.6)".to_string(),
        RuntimeBackend::Rocm => format!("PyTorch (AMD ROCm 7 · {gfx})"),
        RuntimeBackend::Zluda => "PyTorch 2.7.1 (ZLUDA CUDA 兼容层)".to_string(),
        RuntimeBackend::Cpu => "PyTorch (CPU 通用版)".to_string(),
    };
    update_status(
        state,
        SetupPhase::InstallingTorch,
        0.45,
        format!("正在下载并安装 {torch_label}（体积约 1–3 GB，请稍候）..."),
    );

    match backend {
        RuntimeBackend::Cuda => {
            run_hidden_command(
                &uv,
                &[
                    "pip",
                    "install",
                    "--python",
                    &venv_py_str,
                    "--index-url",
                    "https://download.pytorch.org/whl/cu128",
                    "torch",
                    "torchaudio",
                ],
                &uv_envs,
                state,
                cancel,
            )?;
        }
        RuntimeBackend::CudaLegacy | RuntimeBackend::Zluda => {
            run_hidden_command(
                &uv,
                &[
                    "pip",
                    "install",
                    "--python",
                    &venv_py_str,
                    "--index-url",
                    "https://download.pytorch.org/whl/cu126",
                    "torch==2.7.1",
                    "torchaudio==2.7.1",
                ],
                &uv_envs,
                state,
                cancel,
            )?;
        }
        RuntimeBackend::Rocm => {
            let rocm_pkg = format!("rocm[libraries,device-{gfx}]==7.14.1");
            let torch_pkg = format!("torch[device-{gfx}]==2.11.0+rocm7.14.1");
            run_hidden_command(
                &uv,
                &[
                    "pip",
                    "install",
                    "--python",
                    &venv_py_str,
                    "--index-url",
                    "https://repo.amd.com/rocm/whl-multi-arch/",
                    "--extra-index-url",
                    "https://pypi.org/simple",
                    "--index-strategy",
                    "unsafe-best-match",
                    &rocm_pkg,
                    &torch_pkg,
                    "torchaudio==2.11.0+rocm7.14.1",
                ],
                &uv_envs,
                state,
                cancel,
            )?;
        }
        RuntimeBackend::Cpu => {
            run_hidden_command(
                &uv,
                &[
                    "pip",
                    "install",
                    "--python",
                    &venv_py_str,
                    "--index-url",
                    "https://download.pytorch.org/whl/cpu",
                    "torch",
                    "torchaudio",
                ],
                &uv_envs,
                state,
                cancel,
            )?;
        }
    }

    update_status(
        state,
        SetupPhase::InstallingDeps,
        0.78,
        "正在安装实时音频、VAD 与人声特征组件...",
    );
    run_hidden_command(
        &uv,
        &[
            "pip",
            "install",
            "--python",
            &venv_py_str,
            "--no-deps",
            "torchfcpe",
            "torchcrepe",
            "resampy",
        ],
        &uv_envs,
        state,
        cancel,
    )?;

    run_hidden_command(
        &uv,
        &[
            "pip",
            "install",
            "--python",
            &venv_py_str,
            "numpy",
            "scipy",
            "sounddevice",
            "soundfile",
            "soxr",
            "librosa",
            "webrtcvad-wheels",
            "transformers",
            "faiss-cpu",
            "einops",
            "requests",
            "onnxruntime",
            "local-attention",
        ],
        &uv_envs,
        state,
        cancel,
    )?;

    update_status(
        state,
        SetupPhase::Verifying,
        0.94,
        "正在验证 PyTorch 与显卡加速状态...",
    );
    let summary = run_hidden_command(
        &venv_py,
        &[
            "-c",
            "import torch; dev = torch.cuda.get_device_name(0) if torch.cuda.is_available() else 'CPU'; print(f'PyTorch {torch.__version__} · {dev}')",
        ],
        &uv_envs,
        state,
        cancel,
    )?;

    Ok(summary.lines().last().unwrap_or("已就绪").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_modern_and_legacy_nvidia_amd_and_cpu() {
        let nv = classify_gpus(&[
            "Intel(R) UHD Graphics 770".into(),
            "NVIDIA GeForce RTX 4070 SUPER".into(),
        ]);
        assert_eq!(nv.recommended, RuntimeBackend::Cuda);
        assert!(nv.primary_gpu.contains("4070"));

        let nv_old = classify_gpus(&["NVIDIA GeForce GTX 1060 6GB".into()]);
        assert_eq!(nv_old.recommended, RuntimeBackend::CudaLegacy);

        let rx9070 = classify_gpus(&["AMD Radeon RX 9070 XT".into()]);
        assert_eq!(rx9070.recommended, RuntimeBackend::Rocm);
        assert_eq!(rx9070.rocm_gfx, Some("gfx1201"));

        let rx7800 = classify_gpus(&["AMD Radeon RX 7800 XT".into()]);
        assert_eq!(rx7800.recommended, RuntimeBackend::Rocm);
        assert_eq!(rx7800.rocm_gfx, Some("gfx1101"));

        let rx6750 = classify_gpus(&["AMD Radeon RX 6750 XT".into()]);
        assert_eq!(rx6750.recommended, RuntimeBackend::Zluda);
        assert!(rx6750.is_legacy_amd);

        let intel = classify_gpus(&["Intel(R) Iris(R) Xe Graphics".into()]);
        assert_eq!(intel.recommended, RuntimeBackend::Cpu);
    }
}
