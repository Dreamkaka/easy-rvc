//! Native GPU backend auto-detection and windowless Python/PyTorch runtime installer.
//!
//! Installs into `%LOCALAPPDATA%\EasyRVC\runtime` (writable even when Easy-RVC is installed
//! under `C:\Program Files\Easy-RVC`) with zero visible console/batch windows.

use crate::config::{managed_runtime_dir, user_data_dir, write_json};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeBackend {
    /// Modern NVIDIA RTX 20/30/40/50 & GTX 16 -> PyTorch CUDA 12.8
    Cuda,
    /// Older NVIDIA GTX 10/9 (Pascal/Maxwell) -> PyTorch 2.7.1 + CUDA 12.6
    CudaLegacy,
    /// AMD RDNA 4 (RX 9000) / RDNA 3 (RX 7000) / RDNA 3.5 (AI Max) -> native Windows ROCm 7
    Rocm,
}

impl RuntimeBackend {
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Cuda => "NVIDIA CUDA 12.8",
            Self::CudaLegacy => "NVIDIA CUDA 12.6 (老卡)",
            Self::Rocm => "AMD ROCm 7 (原生)",
        }
    }

    pub fn short_label_en(self) -> &'static str {
        match self {
            Self::Cuda => "NVIDIA CUDA 12.8",
            Self::CudaLegacy => "NVIDIA CUDA 12.6 (Legacy)",
            Self::Rocm => "AMD ROCm 7 (Native)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetectedGpuPlan {
    pub primary_gpu: String,
    pub recommended: Option<RuntimeBackend>,
    pub rocm_gfx: Option<&'static str>,
    pub is_legacy_amd: bool,
}

impl DetectedGpuPlan {
    pub fn backend_choices(&self) -> &'static [RuntimeBackend] {
        match self.recommended {
            Some(RuntimeBackend::Cuda | RuntimeBackend::CudaLegacy) => {
                &[RuntimeBackend::Cuda, RuntimeBackend::CudaLegacy]
            }
            Some(RuntimeBackend::Rocm) => &[RuntimeBackend::Rocm],
            None => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SetupPhase {
    #[default]
    Idle,
    Preparing,
    DownloadingUv,
    CreatingVenv,
    InstallingTorch,
    InstallingDeps,
    Verifying,
    Done,
    Failed,
    Cancelled,
}

impl SetupPhase {
    pub fn is_busy(self) -> bool {
        matches!(
            self,
            Self::Preparing
                | Self::DownloadingUv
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
    pub elapsed_secs: u64,
    pub last_log: String,
    pub error: Option<String>,
    pub verified_runtime: Option<VerifiedRuntime>,
}

pub struct RuntimeManager {
    state: Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: Arc<AtomicBool>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl RuntimeManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(RuntimeSetupSnapshot::default())),
            cancel: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> RuntimeSetupSnapshot {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn start_install(
        &self,
        backend: RuntimeBackend,
        rocm_gfx: Option<&'static str>,
        root: PathBuf,
        server: PathBuf,
    ) {
        let Ok(mut worker) = self.worker.lock() else {
            return;
        };
        {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            if st.phase.is_busy() {
                return;
            }
            *st = RuntimeSetupSnapshot {
                phase: SetupPhase::Preparing,
                ..Default::default()
            };
        }
        self.cancel.store(false, Ordering::SeqCst);
        let state = Arc::clone(&self.state);
        let cancel = Arc::clone(&self.cancel);
        *worker = Some(std::thread::spawn(move || {
            let result = run_install_pipeline(backend, rocm_gfx, &root, &server, &state, &cancel);
            if let Ok(mut st) = state.lock() {
                match result {
                    Ok(runtime) => {
                        st.phase = SetupPhase::Done;
                        st.verified_runtime = Some(runtime);
                    }
                    Err(_) if cancel.load(Ordering::SeqCst) => st.phase = SetupPhase::Cancelled,
                    Err(err) => {
                        st.phase = SetupPhase::Failed;
                        st.error = Some(err);
                    }
                }
            }
        }));
    }
}

impl Drop for RuntimeManager {
    fn drop(&mut self) {
        self.cancel();
        if let Ok(slot) = self.worker.get_mut() {
            if let Some(worker) = slot.take() {
                let _ = worker.join();
            }
        }
    }
}

impl SetupPhase {
    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::Preparing, true) => "检查安装目录和可用空间",
            (Self::Preparing, false) => "Checking the destination and free space",
            (Self::DownloadingUv, true) => "准备依赖管理工具",
            (Self::DownloadingUv, false) => "Preparing the package manager",
            (Self::CreatingVenv, true) => "下载 Python 并创建隔离环境",
            (Self::CreatingVenv, false) => "Downloading Python and creating the environment",
            (Self::InstallingTorch, true) => "下载并安装 PyTorch",
            (Self::InstallingTorch, false) => "Downloading and installing PyTorch",
            (Self::InstallingDeps, true) => "安装音频和推理依赖",
            (Self::InstallingDeps, false) => "Installing audio and inference dependencies",
            (Self::Verifying, true) => "验证音频引擎和推理设备",
            (Self::Verifying, false) => "Testing the audio engine and inference device",
            (Self::Cancelled, true) => "已取消。可重试，已缓存的依赖会复用。",
            (Self::Cancelled, false) => "Cancelled. Retrying reuses cached dependencies.",
            _ => "",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifiedRuntime {
    pub root: PathBuf,
    pub python: PathBuf,
    pub backend: Option<RuntimeBackend>,
    pub summary: String,
}

fn activation_path() -> PathBuf {
    user_data_dir().join("active-runtime.json")
}

pub fn active_runtime() -> Option<VerifiedRuntime> {
    serde_json::from_slice(&std::fs::read(activation_path()).ok()?).ok()
}

pub fn preferred_runtime_root() -> PathBuf {
    active_runtime().map_or_else(managed_runtime_dir, |runtime| runtime.root)
}

const GIB: u64 = 1024 * 1024 * 1024;

impl RuntimeBackend {
    pub fn required_gib(self) -> u64 {
        match self {
            Self::Cuda | Self::CudaLegacy => 10,
            Self::Rocm => 14,
        }
    }
}

#[cfg(windows)]
pub fn available_gib(root: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let existing = root.ancestors().find(|path| path.is_dir())?;
    let wide: Vec<u16> = existing.as_os_str().encode_wide().chain([0]).collect();
    let mut available = 0;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut available), None, None) }.ok()?;
    Some(available / GIB)
}

#[cfg(not(windows))]
pub fn available_gib(_: &Path) -> Option<u64> {
    None
}

pub fn detect_gpu_plan() -> DetectedGpuPlan {
    let gpus = enumerate_hardware_gpus();
    classify_gpus(&gpus)
}

#[cfg(windows)]
fn enumerate_hardware_gpus() -> Vec<String> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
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

    // 1. Explicit gfx target embedded in adapter / diagnostic strings
    for known in ["GFX1201", "GFX1200", "GFX1151", "GFX1100", "GFX1101", "GFX1102"] {
        if u.contains(known) {
            return Some(match known {
                "GFX1201" => "gfx1201",
                "GFX1200" => "gfx1200",
                "GFX1151" => "gfx1151",
                "GFX1100" => "gfx1100",
                "GFX1101" => "gfx1101",
                _ => "gfx1102",
            });
        }
    }

    // 2. Exact known SKUs for optimal architecture wheel selection
    if u.contains("9070") || u.contains("R9700") {
        Some("gfx1201")
    } else if u.contains("9060") {
        Some("gfx1200")
    } else if u.contains("7900") || u.contains("W7900") || u.contains("W7800") {
        Some("gfx1100")
    } else if u.contains("7800")
        || u.contains("7700 XT")
        || u.contains("W7700")
        || u.contains("V710")
    {
        Some("gfx1101")
    } else if u.contains("7600") || u.contains("7700S") {
        Some("gfx1102")
    } else if u.contains("8060S") || u.contains("8050S") || u.contains("AI MAX") {
        Some("gfx1151")
    } else if is_amd_series(&u, &["RX 9", "PRO W9", "RADEON AI PRO R9"]) {
        // 3. Architecture-family fallback for newer RDNA 4 SKUs
        Some("gfx1201")
    } else if is_amd_series(&u, &["RX 7", "PRO W7"]) {
        // 4. Architecture-family fallback for other RDNA 3 SKUs
        Some("gfx1100")
    } else if is_amd_series(&u, &["RADEON 80"]) {
        // 5. Architecture-family fallback for Strix Halo / RDNA 3.5 APUs
        Some("gfx1151")
    } else {
        None
    }
}

fn is_amd_series(upper_gpu_name: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| {
        if let Some(pos) = upper_gpu_name.find(prefix) {
            let after = &upper_gpu_name[pos + prefix.len()..];
            after
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_digit())
        } else {
            false
        }
    })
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
    ["RX 6", "RX 5", "VEGA", "RADEON VII", "PRO W6"]
        .iter()
        .any(|pat| u.contains(pat))
}

pub fn classify_gpus(gpus: &[String]) -> DetectedGpuPlan {
    if gpus.is_empty() {
        return DetectedGpuPlan {
            primary_gpu: "未检测到受支持的独立显卡".into(),
            recommended: None,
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
            primary_gpu: nv.clone(),
            recommended: Some(recommended),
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
                primary_gpu: (*amd).clone(),
                recommended: Some(RuntimeBackend::Rocm),
                rocm_gfx: Some(gfx),
                is_legacy_amd: false,
            };
        }
    }

    // 3. Older discrete AMD GPU (RX 6000 / RX 5000 / Vega)
    if let Some(old_amd) = amd_gpus.iter().find(|g| is_legacy_discrete_amd(g)) {
        return DetectedGpuPlan {
            primary_gpu: (*old_amd).clone(),
            recommended: None,
            rocm_gfx: None,
            is_legacy_amd: true,
        };
    }

    // 4. Integrated AMD / Intel / other -> no supported realtime GPU backend
    DetectedGpuPlan {
        primary_gpu: gpus[0].clone(),
        recommended: None,
        rocm_gfx: None,
        is_legacy_amd: false,
    }
}

fn update_status(state: &Mutex<RuntimeSetupSnapshot>, phase: SetupPhase) {
    if let Ok(mut st) = state.lock() {
        st.phase = phase;
        st.elapsed_secs = 0;
        st.last_log.clear();
    }
}

#[cfg(windows)]
struct ProcessJob(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl ProcessJob {
    fn attach(child: &std::process::Child) -> windows::core::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let job = Self(CreateJobObjectW(None, None)?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            )?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle()))?;
            Ok(job)
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessJob {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

fn run_hidden(
    command: &mut Command,
    timeout: Duration,
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    if cancel.load(Ordering::SeqCst) {
        return Err("Installation cancelled".into());
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);

    let mut child = command
        .spawn()
        .map_err(|err| format!("{}: {err}", command.get_program().to_string_lossy()))?;
    #[cfg(windows)]
    let job = ProcessJob::attach(&child).ok();

    fn read_output(
        pipe: impl std::io::Read + Send + 'static,
        state: Arc<Mutex<RuntimeSetupSnapshot>>,
    ) -> std::thread::JoinHandle<Vec<String>> {
        std::thread::spawn(move || {
            let mut tail = std::collections::VecDeque::new();
            for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line);
                for line in line
                    .trim()
                    .split('\r')
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                {
                    if let Ok(mut snap) = state.lock() {
                        snap.last_log = line.chars().take(240).collect();
                    }
                    if tail.len() == 12 {
                        tail.pop_front();
                    }
                    tail.push_back(line.to_owned());
                }
            }
            tail.into()
        })
    }

    let out = read_output(child.stdout.take().unwrap(), Arc::clone(state));
    let err = read_output(child.stderr.take().unwrap(), Arc::clone(state));
    let started = Instant::now();
    let status = loop {
        let elapsed = started.elapsed();
        if let Ok(mut snap) = state.lock() {
            snap.elapsed_secs = elapsed.as_secs();
        }
        let cancelled = cancel.load(Ordering::SeqCst);
        if cancelled || elapsed >= timeout {
            #[cfg(windows)]
            drop(job);
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancelled {
                "Installation cancelled"
            } else {
                "Operation timed out"
            }
            .into());
        }
        if let Some(status) = child.try_wait().map_err(|err| err.to_string())? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    #[cfg(windows)]
    drop(job);
    let stdout = out.join().unwrap_or_default().join("\n");
    let stderr = err.join().unwrap_or_default().join("\n");
    if status.success() {
        Ok(stdout)
    } else {
        Err(format!("{status}\n{stderr}\n{stdout}")
            .trim_end()
            .to_string())
    }
}

fn run_hidden_command(
    program: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let mut command = Command::new(program);
    command.args(args).envs(envs.iter().copied());
    run_hidden(&mut command, Duration::from_secs(7200), state, cancel)
}

pub fn verify_runtime(
    python: &Path,
    server: &Path,
    backend: Option<RuntimeBackend>,
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let engine = server
        .parent()
        .filter(|_| server.is_file())
        .ok_or("Audio engine files are missing")?;
    let backend = match backend {
        Some(RuntimeBackend::Cuda | RuntimeBackend::CudaLegacy) => "cuda",
        Some(RuntimeBackend::Rocm) => "rocm",
        None => "auto",
    };
    let mut command = Command::new(python);
    command
        .current_dir(engine)
        .env("PYTHONUTF8", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("EASY_RVC_CACHE_DIR", crate::config::assets_cache_dir())
        .arg(server)
        .args(["--check-runtime", backend]);
    let output = run_hidden(&mut command, Duration::from_secs(120), state, cancel)?;
    output
        .lines()
        .find_map(|line| line.strip_prefix("Runtime verified: "))
        .map(str::to_owned)
        .ok_or("The audio engine returned no verification result".into())
}

fn ensure_uv(
    tools_dir: &Path,
    download_dir: &Path,
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let uv = tools_dir.join("uv.exe");
    if uv.is_file() {
        return Ok(uv);
    }
    std::fs::create_dir_all(tools_dir).map_err(|err| err.to_string())?;
    let script = r#"
        $ErrorActionPreference = 'Stop'
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        $zip = Join-Path $env:EASY_RVC_DOWNLOAD_DIR 'uv.zip'
        Invoke-WebRequest -Uri 'https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-pc-windows-msvc.zip' -OutFile $zip -UseBasicParsing -TimeoutSec 180
        Expand-Archive -LiteralPath $zip -DestinationPath $env:EASY_RVC_DOWNLOAD_DIR -Force
        $exe = Get-ChildItem -LiteralPath $env:EASY_RVC_DOWNLOAD_DIR -Recurse -Filter 'uv.exe' -File | Select-Object -First 1
        if (!$exe) { throw 'The uv archive is missing uv.exe' }
        Move-Item -LiteralPath $exe.FullName -Destination $env:EASY_RVC_UV_PATH -Force
    "#;
    let mut command = Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("EASY_RVC_DOWNLOAD_DIR", download_dir)
        .env("EASY_RVC_UV_PATH", &uv);
    run_hidden(&mut command, Duration::from_secs(210), state, cancel)?;
    Ok(uv)
}

struct PendingEnvironment(Option<PathBuf>);

impl Drop for PendingEnvironment {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

fn run_install_pipeline(
    backend: RuntimeBackend,
    rocm_gfx: Option<&'static str>,
    runtime_dir: &Path,
    server: &Path,
    state: &Arc<Mutex<RuntimeSetupSnapshot>>,
    cancel: &AtomicBool,
) -> Result<VerifiedRuntime, String> {
    if !runtime_dir.is_absolute() {
        return Err("The runtime folder must be an absolute path".into());
    }
    let required = backend.required_gib();
    if let Some(free) = available_gib(runtime_dir) {
        if free < required {
            return Err(format!(
                "{}: {free} GiB free, {required} GiB required",
                runtime_dir.display()
            ));
        }
    }
    // Each venv stays where uv created it. Activation happens only after the engine test.
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| err.to_string())?
        .as_nanos();
    let parent = runtime_dir.join("environments");
    std::fs::create_dir_all(&parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    let session = parent.join(format!("{}-{timestamp}", std::process::id()));
    std::fs::create_dir(&session).map_err(|err| err.to_string())?;
    let mut pending = PendingEnvironment(Some(session.clone()));
    let venv_dir = session.join("venv");
    let venv_py = venv_dir.join("Scripts").join("python.exe");
    let python_dir = runtime_dir.join(".python");
    let cache_dir = runtime_dir.join("uv-cache");
    let temp_dir = session.join("temp");
    std::fs::create_dir(&temp_dir).map_err(|err| err.to_string())?;

    update_status(state, SetupPhase::DownloadingUv);
    let uv = ensure_uv(&runtime_dir.join("tools"), &session, state, cancel)?;
    let _ = std::fs::remove_file(session.join("uv.zip"));
    let py_dir = python_dir.to_string_lossy();
    let cache = cache_dir.to_string_lossy();
    let temp = temp_dir.to_string_lossy();
    let venv = venv_dir.to_string_lossy();
    let venv_py_str = venv_py.to_string_lossy();
    let uv_envs = [
        ("UV_PYTHON_INSTALL_DIR", py_dir.as_ref()),
        ("UV_CACHE_DIR", cache.as_ref()),
        ("UV_LINK_MODE", "hardlink"),
        ("TEMP", temp.as_ref()),
        ("TMP", temp.as_ref()),
        ("UV_HTTP_TIMEOUT", "90"),
        ("UV_NO_CONFIG", "1"),
        ("PYTHONUTF8", "1"),
    ];

    update_status(state, SetupPhase::CreatingVenv);
    run_hidden_command(
        &uv,
        &["venv", "--managed-python", "--python", "3.12", &venv],
        &uv_envs,
        state,
        cancel,
    )?;
    update_status(state, SetupPhase::InstallingTorch);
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
        RuntimeBackend::CudaLegacy => {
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
            let gfx = rocm_gfx.ok_or("A supported AMD GPU is required for ROCm")?;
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
    }

    update_status(state, SetupPhase::InstallingDeps);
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

    update_status(state, SetupPhase::Verifying);
    let summary = verify_runtime(&venv_py, server, Some(backend), state, cancel)?;
    if cancel.load(Ordering::SeqCst) {
        return Err("Installation cancelled".into());
    }
    let runtime = VerifiedRuntime {
        root: runtime_dir.to_owned(),
        python: venv_py,
        backend: Some(backend),
        summary,
    };
    write_json(&activation_path(), &runtime)
        .map_err(|err| format!("Could not activate the runtime: {err}"))?;
    pending.0 = None;
    let _ = std::fs::remove_dir(&temp_dir);
    Ok(runtime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn cancellation_does_not_wait_for_a_child_with_no_stdout() {
        let state = Arc::new(Mutex::new(RuntimeSetupSnapshot::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancel);
        let requested = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            signal.store(true, Ordering::SeqCst);
        });

        let mut child = Command::new("powershell.exe");
        child.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 10"]);
        let started = Instant::now();
        let result = run_hidden(&mut child, Duration::from_secs(8), &state, &cancel);
        requested.join().unwrap();
        assert_eq!(result.unwrap_err(), "Installation cancelled");
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn classifies_modern_and_legacy_nvidia_amd_and_unsupported_gpus() {
        let nv = classify_gpus(&[
            "Intel(R) UHD Graphics 770".into(),
            "NVIDIA GeForce RTX 4070 SUPER".into(),
        ]);
        assert_eq!(nv.recommended, Some(RuntimeBackend::Cuda));
        assert!(nv.primary_gpu.contains("4070"));
        assert_eq!(
            nv.backend_choices(),
            &[RuntimeBackend::Cuda, RuntimeBackend::CudaLegacy]
        );

        let nv_old = classify_gpus(&["NVIDIA GeForce GTX 1060 6GB".into()]);
        assert_eq!(nv_old.recommended, Some(RuntimeBackend::CudaLegacy));

        let rx9070 = classify_gpus(&["AMD Radeon RX 9070 XT".into()]);
        assert_eq!(rx9070.recommended, Some(RuntimeBackend::Rocm));
        assert_eq!(rx9070.rocm_gfx, Some("gfx1201"));
        assert_eq!(rx9070.backend_choices(), &[RuntimeBackend::Rocm]);

        let rx7800 = classify_gpus(&["AMD Radeon RX 7800 XT".into()]);
        assert_eq!(rx7800.recommended, Some(RuntimeBackend::Rocm));
        assert_eq!(rx7800.rocm_gfx, Some("gfx1101"));

        let rx6750 = classify_gpus(&["AMD Radeon RX 6750 XT".into()]);
        assert_eq!(rx6750.recommended, None);
        assert!(rx6750.is_legacy_amd);
        assert!(rx6750.backend_choices().is_empty());

        let intel = classify_gpus(&["Intel(R) Iris(R) Xe Graphics".into()]);
        assert_eq!(intel.recommended, None);
        assert!(intel.backend_choices().is_empty());

        // Architecture-family fallbacks for newer / unlisted RDNA 4 & RDNA 3 SKUs
        assert_eq!(resolve_amd_rocm_gfx("AMD Radeon RX 9080 XT"), Some("gfx1201"));
        assert_eq!(resolve_amd_rocm_gfx("AMD Radeon PRO W9800"), Some("gfx1201"));
        assert_eq!(resolve_amd_rocm_gfx("AMD Radeon RX 7950 XTX"), Some("gfx1100"));
        assert_eq!(resolve_amd_rocm_gfx("AMD Radeon 8040S Graphics"), Some("gfx1151"));
        assert_eq!(resolve_amd_rocm_gfx("AMD Custom GPU (gfx1200)"), Some("gfx1200"));
        assert_eq!(resolve_amd_rocm_gfx("AMD Radeon RX 6800 XT"), None);
    }
}
