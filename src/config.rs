use crate::i18n::LanguageSetting;
use crate::ui::theme::ThemeMode;
use crate::win_audio::{self, MicRouteBackup};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    static FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let sequence = FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = parent.join(format!(".easyrvc-{}-{sequence}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
    let write_result = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = write_result.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_can_replace_existing_preferences() {
        let suffix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("easy-rvc-config-test-{}-{suffix}", std::process::id()));
        let path = dir.join("config.json");
        write_json(&path, &"first").unwrap();
        write_json(&path, &"second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "\"second\"");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum F0Method {
    Fcpe,
    Rmvpe,
}

impl F0Method {
    pub fn as_str(&self) -> &'static str {
        match self {
            F0Method::Fcpe => "fcpe",
            F0Method::Rmvpe => "rmvpe",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            F0Method::Fcpe => "FCPE",
            F0Method::Rmvpe => "RMVPE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LatencyMode {
    Fast,
    Balanced,
    Quality,
}

impl LatencyMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            LatencyMode::Fast => "fast",
            LatencyMode::Balanced => "balanced",
            LatencyMode::Quality => "quality",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseAction {
    Ask,
    MinimizeToTray,
    Exit,
}

/// Per-model settings persisted right inside the model's folder as `<model_stem>.easyrvc.json`
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ModelSidecarConfig {
    pub pitch: i32,
}

impl ModelSidecarConfig {
    pub fn sidecar_path_for(pth_path: &Path) -> PathBuf {
        let stem = pth_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("model");
        pth_path.with_file_name(format!("{stem}.easyrvc.json"))
    }

    pub fn load_for(pth_path: &Path) -> Option<Self> {
        let path = Self::sidecar_path_for(pth_path);
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str::<Self>(&text).ok()
    }

    pub fn save_for(&self, pth_path: &Path) {
        let _ = write_json(&Self::sidecar_path_for(pth_path), self);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub models_dir: String,
    pub soundpad_dir: String,
    pub selected_model_path: Option<String>,
    /// Fallback pitch cache if a model directory is read-only
    pub model_pitches: HashMap<String, i32>,
    pub latency_mode: LatencyMode,
    pub f0_method: F0Method,
    pub index_rate: f32,
    pub threshold_db: f32,
    pub vad_enabled: bool,
    pub monitor_enabled: bool,
    pub sfx_volume: f32,
    pub sfx_monitor: bool,
    pub preferred_input_device: Option<String>,
    pub close_action: CloseAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    saved_original_mic_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mic_route_backup: Option<MicRouteBackup>,
    pub theme_mode: ThemeMode,
    pub language: LanguageSetting,
}

impl Default for AppConfig {
    fn default() -> Self {
        let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            models_dir: base.join("models").to_string_lossy().to_string(),
            soundpad_dir: base.join("sounds").to_string_lossy().to_string(),
            selected_model_path: None,
            model_pitches: HashMap::new(),
            latency_mode: LatencyMode::Balanced,
            f0_method: F0Method::Fcpe,
            index_rate: 0.5,
            threshold_db: -45.0,
            vad_enabled: true,
            monitor_enabled: false,
            sfx_volume: 0.85,
            sfx_monitor: true,
            preferred_input_device: None,
            close_action: CloseAction::Ask,
            saved_original_mic_id: None,
            mic_route_backup: None,
            theme_mode: ThemeMode::System,
            language: LanguageSetting::Auto,
        }
    }
}

impl AppConfig {
    pub fn config_file_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("EasyRVC");
            let _ = fs::create_dir_all(&dir);
            return dir.join("config.json");
        }
        PathBuf::from("easy-rvc-config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_file_path();
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&content) {
                return cfg;
            }
        }
        let cfg = Self::default();
        let _ = fs::create_dir_all(&cfg.models_dir);
        let _ = fs::create_dir_all(&cfg.soundpad_dir);
        cfg
    }

    pub fn save(&self) {
        let _ = self.save_checked();
    }

    pub fn save_checked(&self) -> io::Result<()> {
        write_json(&Self::config_file_path(), self)
    }

    pub fn restore_recording_route(&mut self) -> Result<(), String> {
        let backup = self.mic_route_backup.clone().or_else(|| {
            let original = self.saved_original_mic_id.as_deref()?;
            let cable = win_audio::inspect_audio_environment().vbcable_capture?;
            Some(MicRouteBackup::from_legacy(cable.id, original))
        });
        let Some(backup) = backup else { return Ok(()) };
        win_audio::restore_recording_route(&backup)?;

        let route = self.mic_route_backup.take();
        let legacy = self.saved_original_mic_id.take();
        if let Err(error) = self.save_checked() {
            self.mic_route_backup = route;
            self.saved_original_mic_id = legacy;
            return Err(format!("麦克风已恢复，但无法更新恢复记录：{error}"));
        }
        Ok(())
    }

    /// Reads pitch from `<model_stem>.easyrvc.json` inside the model's folder first,
    /// falling back to the global cache.
    pub fn pitch_for_model(&self, model_path: Option<&str>) -> i32 {
        let Some(p) = model_path else {
            return 0;
        };
        if let Some(sidecar) = ModelSidecarConfig::load_for(Path::new(p)) {
            return sidecar.pitch.clamp(-24, 24);
        }
        self.model_pitches.get(p).copied().unwrap_or(0).clamp(-24, 24)
    }

    /// Saves pitch both into `<model_stem>.easyrvc.json` inside the model's directory
    /// and into the fallback global map.
    pub fn set_pitch_for_model(&mut self, model_path: Option<&str>, pitch: i32) {
        let clamped = pitch.clamp(-24, 24);
        if let Some(p) = model_path {
            self.model_pitches.insert(p.to_string(), clamped);
            ModelSidecarConfig { pitch: clamped }.save_for(Path::new(p));
        }
    }

    /// Ensures the currently selected model's sidecar config is flushed before exit.
    pub fn flush_selected_model_sidecar(&self) {
        if let Some(p) = self.selected_model_path.as_deref() {
            let pitch = self.pitch_for_model(Some(p));
            ModelSidecarConfig { pitch }.save_for(Path::new(p));
        }
    }

    pub fn reset_engine_defaults(&mut self) {
        self.f0_method = F0Method::Fcpe;
        self.latency_mode = LatencyMode::Balanced;
        self.index_rate = 0.5;
        self.threshold_db = -45.0;
        self.vad_enabled = true;
    }
}
