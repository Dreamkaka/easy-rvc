use crate::app_audio::AudioApp;
use crate::runtime_setup::{active_runtime, verify_runtime, VerifiedRuntime};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ModelLoadState {
    #[default]
    Idle,
    Preparing,
    Loading,
    WarmingUp,
    Ready,
    Failed,
}

impl ModelLoadState {
    pub fn is_loading(self) -> bool {
        matches!(self, Self::Preparing | Self::Loading | Self::WarmingUp)
    }
}

#[derive(Debug, Clone)]
pub struct EngineTelemetry {
    pub connected: bool,
    pub running: bool,
    pub model_load: ModelLoadState,
    pub model_stage_detail: Option<String>,
    pub model_load_started_at: Option<Instant>,
    pub model_error: Option<String>,
    pub input_device: Option<String>,
    pub monitor_device: Option<String>,
    pub torch_available: bool,
    pub gpu_name: Option<String>,
    pub rms_db: f32,
    pub gated: bool,
    pub latency_ms: f32,
    pub model_vram_mb: f32,
    pub sfx_playing: bool,
    pub sfx_path: Option<String>,
    pub sfx_playback_id: u64,
    pub sfx_finished: bool,
    pub status_message: String,
    pub last_error: Option<String>,
    pub recent_logs: VecDeque<String>,
    request_id: u64,
    process_id: Option<u32>,
    audio_process_id: Option<u32>,
    starting: bool,
}

impl Default for EngineTelemetry {
    fn default() -> Self {
        Self {
            connected: false,
            running: false,
            model_load: ModelLoadState::Idle,
            model_stage_detail: None,
            model_load_started_at: None,
            model_error: None,
            input_device: None,
            monitor_device: None,
            torch_available: false,
            gpu_name: None,
            rms_db: -90.0,
            gated: true,
            latency_ms: 0.0,
            model_vram_mb: 0.0,
            sfx_playing: false,
            sfx_path: None,
            sfx_playback_id: 0,
            sfx_finished: false,
            status_message: "待机中".into(),
            last_error: None,
            recent_logs: VecDeque::with_capacity(40),
            request_id: 0,
            process_id: None,
            audio_process_id: None,
            starting: false,
        }
    }
}

impl EngineTelemetry {
    pub fn request_id(&self) -> u64 {
        self.request_id
    }

    pub fn audio_process_id(&self) -> Option<u32> {
        self.audio_process_id.or(self.process_id)
    }
}

pub struct StartEngineParams {
    pub model_path: String,
    pub index_path: String,
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    pub virtual_output: bool,
    pub monitor_device: Option<String>,
    pub pitch: i32,
    pub f0_method: String,
    pub index_rate: f32,
    pub latency_mode: String,
    pub threshold_db: f32,
    pub vad_enabled: bool,
    pub monitor_enabled: bool,
    pub voice_enabled: bool,
    pub sfx_volume: f32,
    pub sfx_monitor: bool,
}

struct ChildHandle {
    child: Child,
    stdin: ChildStdin,
}

pub struct EngineBridge {
    telemetry: Arc<Mutex<EngineTelemetry>>,
    handle: Arc<Mutex<Option<ChildHandle>>>,
    runtime: Mutex<Option<VerifiedRuntime>>,
}

impl EngineBridge {
    pub fn new() -> Self {
        Self {
            telemetry: Arc::new(Mutex::new(EngineTelemetry::default())),
            handle: Arc::new(Mutex::new(None)),
            runtime: Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> EngineTelemetry {
        self.telemetry
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn candidate_roots() -> Vec<PathBuf> {
        crate::config::candidate_app_roots()
    }

    /// Checks whether a venv's `pyvenv.cfg` points to a base Python `home` that actually exists
    /// on this machine. Returns `Err(broken_home)` when a `.venv` was copied from another PC.
    fn check_venv_home_valid(python_exe: &std::path::Path) -> Result<(), String> {
        let Some(venv_dir) = python_exe.parent().and_then(|p| p.parent()) else {
            return Ok(());
        };
        let cfg_path = venv_dir.join("pyvenv.cfg");
        let Ok(text) = std::fs::read_to_string(&cfg_path) else {
            return Ok(());
        };
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("home") {
                let rest = rest.trim_start();
                if let Some(home_val) = rest.strip_prefix('=') {
                    let home = home_val.trim();
                    if !home.is_empty() && !std::path::Path::new(home).exists() {
                        return Err(home.to_string());
                    }
                }
            }
        }
        Ok(())
    }

    pub fn probe_runtime() -> Result<Option<VerifiedRuntime>, String> {
        let server = Self::resolve_server_script();
        let state = Arc::new(Mutex::new(Default::default()));
        let cancel = std::sync::atomic::AtomicBool::new(false);
        if let Some(mut runtime) = active_runtime() {
            runtime.summary =
                verify_runtime(&runtime.python, &server, runtime.backend, &state, &cancel)?;
            return Ok(Some(runtime));
        }

        // Existing bundled, legacy managed, and development environments can be
        // reused after the same test as a new install.
        let roots = Self::candidate_roots();
        let mut candidates: Vec<_> = roots
            .iter()
            .flat_map(|root| {
                [
                    root.join("env/python.exe"),
                    root.join("engine/env/python.exe"),
                ]
            })
            .collect();
        candidates.push(crate::config::managed_venv_python());
        candidates.extend(roots.iter().flat_map(|root| {
            [
                root.join("engine/.venv/Scripts/python.exe"),
                root.join(".venv/Scripts/python.exe"),
            ]
        }));
        candidates.dedup();
        let mut error = None;
        for python in candidates.into_iter().filter(|path| path.is_file()) {
            if let Err(home) = Self::check_venv_home_valid(&python) {
                error = Some(format!("Python runtime base folder is missing: {home}"));
                continue;
            }
            match verify_runtime(&python, &server, None, &state, &cancel) {
                Ok(summary) => {
                    return Ok(Some(VerifiedRuntime {
                        root: crate::config::managed_runtime_dir(),
                        python,
                        backend: None,
                        summary,
                    }))
                }
                Err(err) => error = Some(err),
            }
        }
        error.map_or(Ok(None), Err)
    }

    pub fn set_runtime(&self, runtime: VerifiedRuntime) {
        if let Ok(mut active) = self.runtime.lock() {
            *active = Some(runtime);
        }
    }

    pub fn verified_runtime(&self) -> Option<VerifiedRuntime> {
        self.runtime.lock().ok()?.clone()
    }

    pub fn resolve_server_script() -> PathBuf {
        for root in Self::candidate_roots() {
            let p = root.join("engine").join("server.py");
            if p.is_file() {
                return p;
            }
        }
        PathBuf::from("engine").join("server.py")
    }

    pub fn ensure_spawned(&self) -> Result<(), String> {
        let mut guard = self.handle.lock().map_err(|_| "IPC 锁异常".to_string())?;
        if let Some(h) = guard.as_mut() {
            if h.child.try_wait().ok().flatten().is_none() {
                return Ok(());
            }
        }

        let runtime = self.verified_runtime().ok_or(
            "推理环境尚未通过检查，请在设置中完成初始化 / Complete runtime setup in Settings first",
        )?;
        let py = runtime.python;
        let script = Self::resolve_server_script();
        if !script.is_file() {
            return Err(format!("找不到实时音频引擎脚本: {}", script.display()));
        }

        let mut cmd = Command::new(&py);
        if let Some(engine_dir) = script.parent() {
            cmd.current_dir(engine_dir);
        }
        let cache_dir = crate::config::assets_cache_dir();
        let _ = std::fs::create_dir_all(&cache_dir);
        cmd.env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .env("EASY_RVC_CACHE_DIR", &cache_dir)
            .arg("-u")
            .arg(&script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 Python 音频引擎失败 ({}): {e}", py.display()))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法打开引擎 stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法打开引擎 stdout".to_string())?;
        let stderr = child.stderr.take();
        let pid = child.id();
        if let Ok(mut t) = self.telemetry.lock() {
            t.process_id = Some(pid);
            t.audio_process_id = None;
            t.connected = false;
            t.recent_logs.clear();
        }

        let telem_out = Arc::clone(&self.telemetry);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut raw = Vec::new();
            loop {
                raw.clear();
                match reader.read_until(b'\n', &mut raw) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&raw);
                        let trimmed = line.trim();
                        if !trimmed.is_empty() {
                            if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
                                Self::apply_event(&telem_out, pid, &v);
                            }
                        }
                    }
                }
            }
            if let Ok(mut t) = telem_out.lock() {
                if t.process_id != Some(pid) {
                    return;
                }
                let was_in_use = t.running || t.starting;
                t.connected = false;
                t.running = false;
                t.starting = false;
                t.input_device = None;
                t.monitor_device = None;
                if t.model_load.is_loading() || t.model_load == ModelLoadState::Ready {
                    t.model_load = ModelLoadState::Failed;
                    t.model_stage_detail = None;
                    t.model_load_started_at = None;
                    t.model_error = Some(
                        t.recent_logs.back().cloned()
                            .unwrap_or_else(|| "音频引擎意外退出".into()),
                    );
                }
                t.rms_db = -90.0;
                t.gated = true;
                t.model_vram_mb = 0.0;
                if was_in_use && t.last_error.is_none() && t.model_load != ModelLoadState::Failed {
                    t.last_error = Some("音频引擎意外退出".into());
                }
            }
        });

        if let Some(err_stream) = stderr {
            let telem_err = Arc::clone(&self.telemetry);
            std::thread::spawn(move || {
                let mut reader = BufReader::new(err_stream);
                let mut raw = Vec::new();
                loop {
                    raw.clear();
                    match reader.read_until(b'\n', &mut raw) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let line = String::from_utf8_lossy(&raw).trim().to_string();
                            if !line.is_empty() {
                                if let Ok(mut t) = telem_err.lock() {
                                    if t.process_id != Some(pid) {
                                        return;
                                    }
                                    if t.recent_logs.len() >= 40 {
                                        t.recent_logs.pop_front();
                                    }
                                    t.recent_logs.push_back(line);
                                }
                            }
                        }
                    }
                }
            });
        }

        *guard = Some(ChildHandle { child, stdin });
        Ok(())
    }

    fn apply_event(telemetry: &Arc<Mutex<EngineTelemetry>>, pid: u32, v: &Value) {
        let Ok(mut t) = telemetry.lock() else {
            return;
        };
        if t.process_id != Some(pid)
            || v.get("request_id").and_then(Value::as_u64).is_some_and(|id| id != t.request_id)
        {
            return;
        }
        let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let current_sound = v.get("sfx_playback_id").and_then(Value::as_u64) == Some(t.sfx_playback_id);
        match kind {
            "ready" => {
                t.connected = true;
                t.audio_process_id = v.get("pid").and_then(Value::as_u64)
                    .and_then(|pid| u32::try_from(pid).ok());
                t.torch_available = v
                    .get("torch_available")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                t.gpu_name = v
                    .get("gpu_name")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
                t.status_message = "引擎已连接".into();
            }
            "metrics" => {
                if let Some(db) = v.get("rms_db").and_then(|x| x.as_f64()) {
                    t.rms_db = db as f32;
                }
                if let Some(g) = v.get("gated").and_then(|x| x.as_bool()) {
                    t.gated = g;
                }
                if let Some(ms) = v.get("latency_ms").and_then(|x| x.as_f64()) {
                    t.latency_ms = ms as f32;
                }
                if let Some(mb) = v.get("model_vram_mb").and_then(|x| x.as_f64()) {
                    t.model_vram_mb = mb as f32;
                }
                if current_sound {
                    t.sfx_path = v.get("sfx_path").and_then(Value::as_str).map(str::to_owned);
                    t.sfx_playing = t.sfx_path.is_some();
                    t.sfx_finished = !t.sfx_playing;
                }
            }
            "state" => {
                t.running = v.get("running").and_then(|x| x.as_bool()).unwrap_or(false);
                t.starting = false;
                if let Some(device) = v.get("input_device") {
                    t.input_device = device.as_str().map(str::to_owned);
                }
                if let Some(device) = v.get("monitor_device") {
                    t.monitor_device = device.as_str().map(str::to_owned);
                }
                if let Some(mb) = v.get("model_vram_mb").and_then(|x| x.as_f64()) {
                    t.model_vram_mb = mb as f32;
                }
                if let Some(msg) = v.get("message").and_then(|x| x.as_str()) {
                    t.status_message = msg.to_string();
                }
                if !t.running {
                    t.input_device = None;
                    t.monitor_device = None;
                    t.sfx_playing = false;
                    t.sfx_path = None;
                    t.rms_db = -90.0;
                    t.gated = true;
                    t.latency_ms = 0.0;
                    t.model_vram_mb = 0.0;
                }
            }
            "model_progress" => {
                let state = match v.get("stage").and_then(Value::as_str) {
                    Some("preparing") => ModelLoadState::Preparing,
                    Some("loading") => ModelLoadState::Loading,
                    Some("warming_up") => ModelLoadState::WarmingUp,
                    Some("ready") => ModelLoadState::Ready,
                    Some("failed") => ModelLoadState::Failed,
                    _ => return,
                };
                t.model_error = if state == ModelLoadState::Failed {
                    v.get("message")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|message| !message.is_empty())
                        .map(str::to_owned)
                } else {
                    None
                };
                t.model_stage_detail = if state.is_loading() {
                    v.get("detail")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .or_else(|| {
                            if t.model_load == state {
                                t.model_stage_detail.clone()
                            } else {
                                None
                            }
                        })
                } else {
                    None
                };
                if state.is_loading() {
                    if t.model_load_started_at.is_none() {
                        t.model_load_started_at = Some(Instant::now());
                    }
                } else {
                    t.model_load_started_at = None;
                }
                t.model_load = state;
            }
            "sfx_started" if current_sound && !t.sfx_finished => {
                t.sfx_playing = true;
                t.sfx_path = v
                    .get("path")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
            }
            "sfx_failed" if current_sound => {
                t.sfx_playing = false;
                t.sfx_path = None;
                t.sfx_finished = true;
                t.last_error = v.get("message").and_then(Value::as_str).map(str::to_owned);
            }
            "sfx_stopped" => {
                t.sfx_playing = false;
                t.sfx_path = None;
            }
            "log" => {
                if let Some(msg) = v.get("message").and_then(|x| x.as_str()) {
                    t.status_message = msg.to_string();
                    if t.recent_logs.len() >= 40 {
                        t.recent_logs.pop_front();
                    }
                    t.recent_logs.push_back(msg.to_string());
                }
            }
            "error" => {
                if let Some(msg) = v.get("message").and_then(|x| x.as_str()) {
                    t.last_error = Some(msg.to_string());
                    t.status_message = format!("错误: {msg}");
                }
            }
            _ => {}
        }
    }

    pub fn send(&self, payload: Value) -> Result<(), String> {
        self.ensure_spawned()?;
        let mut guard = self.handle.lock().map_err(|_| "IPC 锁异常".to_string())?;
        let Some(h) = guard.as_mut() else {
            return Err("音频引擎未启动".into());
        };
        Self::write_command(h, payload)
    }

    fn write_command(handle: &mut ChildHandle, payload: Value) -> Result<(), String> {
        let line = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        writeln!(handle.stdin, "{line}").map_err(|e| format!("向引擎发送指令失败：{e}"))?;
        handle.stdin.flush().map_err(|e| e.to_string())
    }

    pub fn start_stream(&self, params: StartEngineParams) -> Result<u64, String> {
        let has_model = !params.model_path.is_empty();
        let request_id = {
            let mut t = self.telemetry.lock().map_err(|_| "IPC 锁异常".to_string())?;
            t.request_id += 1;
            t.sfx_playback_id += 1;
            t.last_error = None;
            t.running = false;
            t.starting = true;
            t.input_device = None;
            t.monitor_device = None;
            t.sfx_playing = false;
            t.sfx_path = None;
            t.sfx_finished = false;
            t.model_error = None;
            t.model_stage_detail = None;
            t.model_load_started_at = if has_model { Some(Instant::now()) } else { None };
            t.model_load = if has_model {
                ModelLoadState::Preparing
            } else {
                ModelLoadState::Idle
            };
            t.model_vram_mb = 0.0;
            t.latency_ms = 0.0;
            t.request_id
        };
        let result = self.send(json!({
            "cmd": "start",
            "request_id": request_id,
            "model_path": params.model_path,
            "index_path": params.index_path,
            "input_device": params.input_device,
            "output_device": params.output_device,
            "virtual_output": params.virtual_output,
            "monitor_device": params.monitor_device,
            "pitch": params.pitch,
            "f0_method": params.f0_method,
            "index_rate": params.index_rate,
            "latency_mode": params.latency_mode,
            "threshold_db": params.threshold_db,
            "vad_enabled": params.vad_enabled,
            "monitor_enabled": params.monitor_enabled,
            "voice_enabled": params.voice_enabled,
            "sfx_volume": params.sfx_volume,
            "sfx_monitor": params.sfx_monitor,
        }));
        if let Err(error) = &result {
            if let Ok(mut t) = self.telemetry.lock() {
                if t.request_id == request_id {
                    t.starting = false;
                    if has_model {
                        t.model_load = ModelLoadState::Failed;
                        t.model_stage_detail = None;
                        t.model_load_started_at = None;
                        t.model_error = Some(error.clone());
                    }
                }
            }
        }
        result.map(|()| request_id)
    }

    pub fn update_live(&self, patch: Value) {
        let mut map = match patch {
            Value::Object(m) => m,
            _ => return,
        };
        map.insert("cmd".into(), Value::String("update".into()));
        let _ = self.send(Value::Object(map));
    }

    pub fn play_sfx(&self, path: &str, local_only: bool, monitor: bool) -> Result<(), String> {
        self.play_soundpad(json!({
            "cmd": "play_sfx", "path": path, "local_only": local_only, "monitor": monitor,
        }))
    }

    pub fn play_app_audio(&self, app: &AudioApp) -> Result<(), String> {
        let helper = std::env::current_exe().map_err(|error| error.to_string())?;
        self.play_soundpad(json!({
            "cmd": "play_app_audio", "pid": app.pid, "name": app.name,
            "helper": helper.to_string_lossy(),
        }))
    }

    fn play_soundpad(&self, mut command: Value) -> Result<(), String> {
        let playback_id = {
            let mut t = self.telemetry.lock().map_err(|_| "IPC 锁异常".to_string())?;
            t.sfx_playback_id += 1;
            t.sfx_playing = false;
            t.sfx_path = None;
            t.sfx_finished = false;
            t.sfx_playback_id
        };
        command["sfx_playback_id"] = json!(playback_id);
        let result = self.send(command);
        if result.is_err() {
            if let Ok(mut t) = self.telemetry.lock() {
                if t.sfx_playback_id == playback_id {
                    t.sfx_finished = true;
                }
            }
        }
        result
    }

    pub fn stop_sfx(&self) {
        if let Ok(mut telemetry) = self.telemetry.lock() {
            telemetry.sfx_playback_id += 1;
            telemetry.sfx_playing = false;
            telemetry.sfx_path = None;
            telemetry.sfx_finished = false;
        }
        if let Ok(mut handle) = self.handle.lock() {
            if let Some(handle) = handle.as_mut() {
                let _ = Self::write_command(handle, json!({ "cmd": "stop_sfx" }));
            }
        }
    }

    pub fn stop_stream(&self) {
        self.stop_stream_inner(false);
    }

    pub fn stop_failed_stream(&self) {
        self.stop_stream_inner(true);
    }

    pub fn clear_model_failure(&self) {
        if let Ok(mut telemetry) = self.telemetry.lock() {
            if telemetry.model_load == ModelLoadState::Failed {
                telemetry.model_load = ModelLoadState::Idle;
                telemetry.model_error = None;
            }
        }
    }

    fn stop_stream_inner(&self, preserve_model_status: bool) {
        let request_id = {
            let Ok(mut t) = self.telemetry.lock() else { return };
            t.request_id += 1;
            t.sfx_playback_id += 1;
            t.running = false;
            t.starting = false;
            t.input_device = None;
            t.monitor_device = None;
            t.sfx_playing = false;
            t.sfx_path = None;
            t.sfx_finished = false;
            if !preserve_model_status {
                t.model_load = ModelLoadState::Idle;
                t.model_stage_detail = None;
                t.model_load_started_at = None;
                t.model_error = None;
            }
            t.request_id
        };
        if let Ok(mut guard) = self.handle.lock() {
            if let Some(handle) = guard.as_mut() {
                let _ = Self::write_command(handle, json!({ "cmd": "stop", "request_id": request_id }));
            }
        }
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.handle.lock() {
            if let Some(mut h) = guard.take() {
                let _ = Self::write_command(&mut h, json!({ "cmd": "quit" }));
                let _ = h.child.kill();
                let _ = h.child.wait();
            }
        }
    }
}

impl Drop for EngineBridge {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soundpad_completion_only_uses_the_latest_clip() {
        let t = Arc::new(Mutex::new(EngineTelemetry {
            process_id: Some(42),
            sfx_playback_id: 9,
            ..EngineTelemetry::default()
        }));
        let metrics = |playback, path| {
            EngineBridge::apply_event(&t, 42, &json!({
                "type": "metrics", "sfx_playback_id": playback, "sfx_path": path,
            }));
        };
        metrics(8, None::<&str>);
        assert!(!t.lock().unwrap().sfx_finished);
        metrics(9, Some("clip.wav"));
        assert!(t.lock().unwrap().sfx_playing);
        metrics(9, None);
        EngineBridge::apply_event(&t, 42, &json!({
            "type": "sfx_started", "sfx_playback_id": 9, "path": "clip.wav",
        }));
        assert!(t.lock().unwrap().sfx_finished);
        assert!(!t.lock().unwrap().sfx_playing);
    }

    #[test]
    fn monitor_name_follows_the_confirmed_stream() {
        let t = Arc::new(Mutex::new(EngineTelemetry {
            process_id: Some(42),
            request_id: 7,
            ..EngineTelemetry::default()
        }));
        for (request, state) in [
            (7, json!({"running": true, "monitor_device": "Actual monitor"})),
            (6, json!({"running": true, "monitor_device": "Stale monitor"})),
            (7, json!({"running": true, "rvc_ready": true})),
        ] {
            let mut event = state;
            event["type"] = json!("state");
            event["request_id"] = json!(request);
            EngineBridge::apply_event(&t, 42, &event);
        }
        assert_eq!(t.lock().unwrap().monitor_device.as_deref(), Some("Actual monitor"));
        EngineBridge::apply_event(&t, 42, &json!({"type": "state", "request_id": 7, "running": false}));
        assert!(t.lock().unwrap().monitor_device.is_none());
    }

    #[test]
    fn model_progress_belongs_to_the_current_start_request() {
        let telemetry = Arc::new(Mutex::new(EngineTelemetry {
            process_id: Some(42),
            request_id: 7,
            model_load: ModelLoadState::Preparing,
            ..EngineTelemetry::default()
        }));
        let current = || telemetry.lock().unwrap().model_load;
        let progress = |pid, request_id, stage| {
            EngineBridge::apply_event(
                &telemetry,
                pid,
                &json!({"type": "model_progress", "request_id": request_id, "stage": stage}),
            );
        };
        progress(42, 6, "ready");
        progress(41, 7, "ready");
        assert_eq!(current(), ModelLoadState::Preparing);
        progress(42, 7, "loading");
        assert_eq!(current(), ModelLoadState::Loading);
        EngineBridge::apply_event(
            &telemetry,
            42,
            &json!({"type": "model_progress", "request_id": 7, "stage": "loading", "detail": "正在加载语音编码器"}),
        );
        assert_eq!(
            telemetry.lock().unwrap().model_stage_detail.as_deref(),
            Some("正在加载语音编码器")
        );
        progress(42, 7, "warming_up");
        assert_eq!(current(), ModelLoadState::WarmingUp);
        progress(42, 7, "ready");
        assert_eq!(current(), ModelLoadState::Ready);
        assert!(telemetry.lock().unwrap().model_stage_detail.is_none());
        EngineBridge::apply_event(
            &telemetry,
            42,
            &json!({"type": "error", "message": "Soundpad error"}),
        );
        assert_eq!(current(), ModelLoadState::Ready);

        EngineBridge::apply_event(
            &telemetry,
            42,
            &json!({"type": "model_progress", "request_id": 7, "stage": "failed", "message": "Invalid weights"}),
        );
        assert_eq!(current(), ModelLoadState::Failed);
        assert_eq!(telemetry.lock().unwrap().model_error.as_deref(), Some("Invalid weights"));
        EngineBridge::apply_event(
            &telemetry,
            42,
            &json!({"type": "model_progress", "request_id": 7, "stage": "failed", "message": "  "}),
        );
        assert_eq!(current(), ModelLoadState::Failed);
        assert!(telemetry.lock().unwrap().model_error.is_none());
    }

    #[test]
    fn detects_broken_pyvenv_home() {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "easy-rvc-venv-check-{}-{suffix}",
            std::process::id()
        ));
        let scripts = base.join("Scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        let venv_py = scripts.join("python.exe");
        std::fs::write(&venv_py, b"").unwrap();
        std::fs::write(
            base.join("pyvenv.cfg"),
            "home = Z:\\definitely-does-not-exist-easy-rvc\\python\nversion_info = 3.12.0\n",
        )
        .unwrap();

        let err = EngineBridge::check_venv_home_valid(&venv_py).unwrap_err();
        assert!(err.contains("definitely-does-not-exist-easy-rvc"));

        // Valid existing directory passes cleanly
        std::fs::write(
            base.join("pyvenv.cfg"),
            format!("home = {}\nversion_info = 3.12.0\n", base.display()),
        )
        .unwrap();
        assert!(EngineBridge::check_venv_home_valid(&venv_py).is_ok());

        let _ = std::fs::remove_dir_all(&base);
    }
}
