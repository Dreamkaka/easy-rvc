use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Debug, Clone)]
pub struct EngineTelemetry {
    pub connected: bool,
    pub running: bool,
    pub rvc_ready: bool,
    pub torch_available: bool,
    pub gpu_name: Option<String>,
    pub rms_db: f32,
    pub gated: bool,
    pub latency_ms: f32,
    pub model_vram_mb: f32,
    pub sfx_playing: bool,
    pub sfx_path: Option<String>,
    pub status_message: String,
    pub last_error: Option<String>,
    pub recent_logs: VecDeque<String>,
}

impl Default for EngineTelemetry {
    fn default() -> Self {
        Self {
            connected: false,
            running: false,
            rvc_ready: false,
            torch_available: false,
            gpu_name: None,
            rms_db: -90.0,
            gated: true,
            latency_ms: 0.0,
            model_vram_mb: 0.0,
            sfx_playing: false,
            sfx_path: None,
            status_message: "待机中".into(),
            last_error: None,
            recent_logs: VecDeque::with_capacity(40),
        }
    }
}

pub struct StartEngineParams {
    pub model_path: String,
    pub index_path: String,
    pub input_device: Option<String>,
    pub output_device: Option<String>,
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
}

impl EngineBridge {
    pub fn new() -> Self {
        Self {
            telemetry: Arc::new(Mutex::new(EngineTelemetry::default())),
            handle: Arc::new(Mutex::new(None)),
        }
    }

    pub fn snapshot(&self) -> EngineTelemetry {
        self.telemetry
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn candidate_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        if let Ok(cwd) = std::env::current_dir() {
            roots.push(cwd);
        }
        if let Ok(exe) = std::env::current_exe() {
            let mut cur = exe.parent();
            for _ in 0..4 {
                if let Some(dir) = cur {
                    let pb = dir.to_path_buf();
                    if !roots.contains(&pb) {
                        roots.push(pb);
                    }
                    cur = dir.parent();
                } else {
                    break;
                }
            }
        }
        roots
    }

    fn resolve_python() -> PathBuf {
        for root in Self::candidate_roots() {
            for rel in [
                ["engine", ".venv", "Scripts", "python.exe"].as_slice(),
                [".venv", "Scripts", "python.exe"].as_slice(),
                ["env", "python.exe"].as_slice(),
            ] {
                let mut p = root.clone();
                for seg in rel {
                    p.push(seg);
                }
                if p.is_file() {
                    return p;
                }
            }
        }
        PathBuf::from("python")
    }

    fn resolve_server_script() -> PathBuf {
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

        let py = Self::resolve_python();
        let script = Self::resolve_server_script();
        if !script.is_file() {
            return Err(format!("找不到实时音频引擎脚本: {}", script.display()));
        }

        let mut cmd = Command::new(&py);
        if let Some(engine_dir) = script.parent() {
            cmd.current_dir(engine_dir);
        }
        cmd.env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8")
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
                                Self::apply_event(&telem_out, &v);
                            }
                        }
                    }
                }
            }
            if let Ok(mut t) = telem_out.lock() {
                t.connected = false;
                t.running = false;
                t.rvc_ready = false;
                t.rms_db = -90.0;
                t.gated = true;
                t.model_vram_mb = 0.0;
                if t.last_error.is_none() {
                    if let Some(last_err_line) = t.recent_logs.back().cloned() {
                        t.last_error = Some(format!("音频引擎意外退出: {last_err_line}"));
                    }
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

    fn apply_event(telemetry: &Arc<Mutex<EngineTelemetry>>, v: &Value) {
        let Ok(mut t) = telemetry.lock() else {
            return;
        };
        let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        match kind {
            "ready" => {
                t.connected = true;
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
                if let Some(sfx) = v.get("sfx_playing").and_then(|x| x.as_bool()) {
                    t.sfx_playing = sfx;
                }
                t.sfx_path = v
                    .get("sfx_path")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
            }
            "state" => {
                t.running = v.get("running").and_then(|x| x.as_bool()).unwrap_or(false);
                t.rvc_ready = v
                    .get("rvc_ready")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                if let Some(mb) = v.get("model_vram_mb").and_then(|x| x.as_f64()) {
                    t.model_vram_mb = mb as f32;
                }
                if let Some(msg) = v.get("message").and_then(|x| x.as_str()) {
                    t.status_message = msg.to_string();
                }
                if !t.running {
                    t.rms_db = -90.0;
                    t.gated = true;
                    t.latency_ms = 0.0;
                    t.model_vram_mb = 0.0;
                }
            }
            "sfx_started" => {
                t.sfx_playing = true;
                t.sfx_path = v
                    .get("path")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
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
        let line = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        writeln!(h.stdin, "{line}").map_err(|e| format!("向引擎发送指令失败: {e}"))?;
        h.stdin.flush().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn start_stream(&self, params: StartEngineParams) -> Result<(), String> {
        if let Ok(mut t) = self.telemetry.lock() {
            t.last_error = None;
            t.status_message = "正在启动音频流与加载模型...".into();
        }
        self.send(json!({
            "cmd": "start",
            "model_path": params.model_path,
            "index_path": params.index_path,
            "input_device": params.input_device,
            "output_device": params.output_device,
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
        }))
    }

    pub fn update_live(&self, patch: Value) {
        let mut map = match patch {
            Value::Object(m) => m,
            _ => return,
        };
        map.insert("cmd".into(), Value::String("update".into()));
        let _ = self.send(Value::Object(map));
    }

    pub fn play_sfx(&self, path: &str) -> Result<(), String> {
        self.send(json!({ "cmd": "play_sfx", "path": path }))
    }

    pub fn stop_sfx(&self) {
        let _ = self.send(json!({ "cmd": "stop_sfx" }));
    }

    pub fn stop_stream(&self) {
        let _ = self.send(json!({ "cmd": "stop" }));
    }

    pub fn shutdown(&self) {
        let _ = self.send(json!({ "cmd": "quit" }));
        if let Ok(mut guard) = self.handle.lock() {
            if let Some(mut h) = guard.take() {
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
