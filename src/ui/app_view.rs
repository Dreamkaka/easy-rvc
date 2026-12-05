use crate::app_audio::{self, AudioApp};
use crate::config::{AppConfig, CloseAction, F0Method, LatencyMode};
use crate::engine_bridge::{EngineBridge, EngineTelemetry, ModelLoadState, StartEngineParams};
use crate::gpu_monitor::{GpuMonitor, GpuStats};
use crate::i18n::{LanguageSetting, Strings};
use crate::scanner::{scan_models, scan_sounds, SoundClip, VoiceModel};
use crate::ui::hotkeys::{GlobalHotkeyListener, HotkeyAction};
use crate::ui::theme::{Palette, ThemeMode};
use crate::ui::tray::{TrayAction, TrayController};
use crate::win_audio::{
    AudioEnvironment, apply_recording_route, capture_recording_route, hide_window,
    inspect_audio_environment, launch_vbcable_installer, launch_vbcable_organizer,
    open_folder, open_url, set_vbcable_render_visible, show_window,
};
use gpui::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Home,
    Soundpad,
    Settings,
}

pub(super) fn model_load_label(state: ModelLoadState, s: Strings) -> &'static str {
    match state {
        ModelLoadState::Idle => s.t("变声待机", "Voice Changer Idle"),
        ModelLoadState::Preparing => s.t("正在启动推理引擎", "Starting the Inference Engine"),
        ModelLoadState::Loading => s.t("正在加载模型", "Loading the Model"),
        ModelLoadState::WarmingUp => s.t("正在预热模型", "Warming Up the Model"),
        ModelLoadState::Ready => s.t("变声已就绪", "Voice Changer Ready"),
        ModelLoadState::Failed => s.t("模型加载失败", "Model Failed"),
    }
}

enum SoundpadSource {
    File(String),
    App(AudioApp),
}

struct PendingAudioStart {
    request_id: u64,
    cable_capture_id: String,
    wait_for_model: bool,
    soundpad_source: Option<SoundpadSource>,
}

impl PendingAudioStart {
    fn can_route(&self, telemetry: &EngineTelemetry) -> bool {
        telemetry.request_id() == self.request_id
            && telemetry.running
            && (!self.wait_for_model || telemetry.model_load == ModelLoadState::Ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_waits_for_the_current_model_or_soundpad_stream() {
        let mut telemetry = EngineTelemetry::default();
        let mut pending = PendingAudioStart {
            request_id: telemetry.request_id(),
            cable_capture_id: "virtual".into(),
            wait_for_model: true,
            soundpad_source: None,
        };
        assert!(!pending.can_route(&telemetry));
        telemetry.running = true;
        telemetry.model_load = ModelLoadState::WarmingUp;
        assert!(!pending.can_route(&telemetry));
        telemetry.model_load = ModelLoadState::Ready;
        assert!(pending.can_route(&telemetry));
        pending.request_id += 1;
        assert!(!pending.can_route(&telemetry));
        pending.request_id = telemetry.request_id();
        pending.wait_for_model = false;
        telemetry.model_load = ModelLoadState::Idle;
        assert!(pending.can_route(&telemetry));
    }
}

pub struct EasyRvcApp {
    pub config: AppConfig,
    pub active_tab: ActiveTab,
    pub models: Vec<VoiceModel>,
    pub sounds: Vec<SoundClip>,
    pub soundpad_apps: Option<Vec<AudioApp>>,
    pub soundpad_app: Option<AudioApp>,
    pub audio_env: AudioEnvironment,
    pub engine: Arc<EngineBridge>,
    pub telemetry: EngineTelemetry,
    pub gpu_monitor: GpuMonitor,
    pub gpu_stats: GpuStats,
    pub tray: TrayController,
    pub hotkeys: GlobalHotkeyListener,

    pub enabled: bool,
    pending_audio_start: Option<PendingAudioStart>,
    pub hwnd_raw: isize,
    pub minimized_to_tray: bool,
    pub show_close_dialog: bool,
    pub close_dialog_remember: bool,
    pub allow_real_close: bool,
    pub banner_notice: Option<(String, bool)>,
}

impl EasyRvcApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut config = AppConfig::load();
        let recovery_error = config.restore_recording_route().err();
        let models = scan_models(Path::new(&config.models_dir));
        let sounds = scan_sounds(Path::new(&config.soundpad_dir));

        let valid_selected = config
            .selected_model_path
            .as_deref()
            .map(|p| models.iter().any(|m| m.pth_path.to_string_lossy() == p))
            .unwrap_or(false);
        if !valid_selected {
            config.selected_model_path = models
                .first()
                .map(|m| m.pth_path.to_string_lossy().to_string());
            config.save();
        }

        let audio_env = inspect_audio_environment();
        // Keep the internal virtual speaker hidden while standing by so the Windows volume list stays clean.
        if audio_env.has_vbcable() {
            let _ = set_vbcable_render_visible(false);
        }
        let engine = Arc::new(EngineBridge::new());
        let gpu_monitor = GpuMonitor::start();
        let gpu_stats = gpu_monitor.snapshot();
        let tray = TrayController::new();
        let hotkeys = GlobalHotkeyListener::start();
        let hwnd_raw = Self::extract_hwnd(window);

        let view_entity = cx.entity().clone();
        window.on_window_should_close(cx, move |_window, cx| {
            view_entity.update(cx, |this, cx| this.handle_window_close_request(cx))
        });

        cx.spawn(async move |weak_view, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(80))
                .await;

            let keep_going = weak_view
                .update(cx, |this, cx| {
                    this.poll_tray_and_telemetry(cx);
                })
                .is_ok();
            if !keep_going {
                break;
            }
        })
        .detach();

        Self {
            config,
            active_tab: ActiveTab::Home,
            models,
            sounds,
            soundpad_apps: None,
            soundpad_app: None,
            audio_env,
            engine,
            telemetry: EngineTelemetry::default(),
            gpu_monitor,
            gpu_stats,
            tray,
            hotkeys,
            enabled: false,
            pending_audio_start: None,
            hwnd_raw,
            minimized_to_tray: false,
            show_close_dialog: false,
            close_dialog_remember: true,
            allow_real_close: false,
            banner_notice: recovery_error.map(|error| (error, true)),
        }
    }

    pub fn strings(&self) -> Strings {
        Strings::new(self.config.language.resolve())
    }

    pub fn palette(&self) -> Palette {
        Palette::from_mode(self.config.theme_mode)
    }

    fn extract_hwnd(window: &Window) -> isize {
        if let Ok(handle) = HasWindowHandle::window_handle(window) {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                return win32.hwnd.get();
            }
        }
        0
    }

    fn poll_tray_and_telemetry(&mut self, cx: &mut Context<Self>) {
        for action in self.tray.poll_actions() {
            match action {
                TrayAction::ShowWindow => {
                    self.minimized_to_tray = false;
                    show_window(self.hwnd_raw);
                    cx.notify();
                }
                TrayAction::ToggleVoice => {
                    self.toggle_master_switch(cx);
                }
                TrayAction::Quit => {
                    self.perform_clean_exit(cx);
                    return;
                }
            }
        }

        for hk in self.hotkeys.poll_actions() {
            match hk {
                HotkeyAction::ToggleVoice => self.toggle_master_switch(cx),
                HotkeyAction::StopSfx => self.stop_soundpad(cx),
                HotkeyAction::PlaySfxIndex(idx) => {
                    if let Some(clip) = self.sounds.get(idx) {
                        let p = clip.path.to_string_lossy().to_string();
                        self.play_soundpad_clip(&p, cx);
                    }
                }
            }
        }

        let snap = self.engine.snapshot();
        let model_changed = snap.model_load != self.telemetry.model_load
            || snap.model_error != self.telemetry.model_error;
        if model_changed {
            let s = self.strings();
            let label = model_load_label(snap.model_load, s);
            self.tray.set_model_status(label);
            if snap.model_load == ModelLoadState::Failed {
                self.banner_notice = Some((snap.model_error.clone().unwrap_or_else(|| label.into()), true));
            } else if snap.model_load == ModelLoadState::Ready && self.active_tab != ActiveTab::Home {
                self.banner_notice = Some((label.into(), false));
            }
        }
        if let Some(error) = &snap.last_error {
            if snap.last_error != self.telemetry.last_error {
                self.banner_notice = Some((error.clone(), true));
            }
        }
        let audio_route_changed = self.update_audio_route(&snap);
        if !self.minimized_to_tray {
            let g_snap = self.gpu_monitor.snapshot();

            let engine_changed = (snap.rms_db - self.telemetry.rms_db).abs() > 0.3
                || snap.gated != self.telemetry.gated
                || snap.running != self.telemetry.running
                || snap.monitor_device != self.telemetry.monitor_device
                || model_changed
                || audio_route_changed
                || snap.sfx_playing != self.telemetry.sfx_playing
                || snap.status_message != self.telemetry.status_message
                || snap.last_error != self.telemetry.last_error
                || (snap.latency_ms - self.telemetry.latency_ms).abs() > 0.5
                || (snap.model_vram_mb - self.telemetry.model_vram_mb).abs() > 1.0;

            let gpu_changed = (g_snap.gpu_util_pct - self.gpu_stats.gpu_util_pct).abs() > 0.5
                || (g_snap.vram_pct - self.gpu_stats.vram_pct).abs() > 0.1
                || g_snap.gpu_name != self.gpu_stats.gpu_name;

            self.gpu_stats = g_snap;

            if engine_changed || gpu_changed {
                cx.notify();
            }
        }
        self.telemetry = snap;
    }

    fn update_audio_route(&mut self, telemetry: &EngineTelemetry) -> bool {
        let start_failed = self.pending_audio_start.as_ref().is_some_and(|start| {
            start.request_id == telemetry.request_id()
                && !telemetry.running
                && telemetry.last_error.is_some()
        });
        let model_failed = self.enabled && telemetry.model_load == ModelLoadState::Failed;
        let disconnected = self.telemetry.running && !telemetry.connected && !telemetry.running;
        if start_failed || model_failed || disconnected {
            self.enabled = false;
            self.pending_audio_start = None;
            self.soundpad_app = None;
            if !disconnected {
                self.engine.stop_failed_stream();
            }
            if let Err(error) = self.config.restore_recording_route() {
                self.banner_notice = Some((error, true));
            }
            let _ = set_vbcable_render_visible(false);
            return true;
        }

        let sound_finished = telemetry.sfx_finished
            && (!self.telemetry.sfx_finished
                || telemetry.sfx_playback_id != self.telemetry.sfx_playback_id);
        if sound_finished && self.pending_audio_start.is_none() {
            self.soundpad_app = None;
            if !self.enabled {
                if let Err(error) = self.cleanup_audio_and_restore_mic() {
                    self.banner_notice = Some((error, true));
                }
            }
            return true;
        }

        if self.pending_audio_start.as_ref().is_some_and(|start| start.can_route(telemetry)) {
            let start = self.pending_audio_start.take().expect("pending audio start");
            if let Err(error) = self.route_microphone(start.cable_capture_id) {
                self.banner_notice = Some((error, true));
            }
            if let Some(source) = start.soundpad_source {
                self.send_soundpad_source(source);
            }
            return true;
        }
        false
    }

    fn route_microphone(&mut self, cable_capture_id: String) -> Result<(), String> {
        let backup = capture_recording_route(cable_capture_id)?;
        self.config.mic_route_backup = Some(backup.clone());
        if let Err(error) = self.config.save_checked() {
            self.config.mic_route_backup = None;
            return Err(format!("无法保存麦克风恢复记录，默认设备未切换：{error}"));
        }
        if let Err(error) = apply_recording_route(&backup) {
            return match self.config.restore_recording_route() {
                Ok(()) => Err(error),
                Err(restore_error) => Err(format!("{error}。{restore_error}")),
            };
        }
        Ok(())
    }

    fn handle_window_close_request(&mut self, cx: &mut Context<Self>) -> bool {
        if self.allow_real_close {
            return true;
        }

        match self.config.close_action {
            CloseAction::Ask => {
                self.show_close_dialog = true;
                cx.notify();
                false
            }
            CloseAction::MinimizeToTray => {
                self.minimize_to_tray(cx);
                false
            }
            CloseAction::Exit => {
                self.perform_clean_exit(cx);
                true
            }
        }
    }

    pub fn minimize_to_tray(&mut self, cx: &mut Context<Self>) {
        self.show_close_dialog = false;
        self.minimized_to_tray = true;
        hide_window(self.hwnd_raw);
        cx.notify();
    }

    pub fn perform_clean_exit(&mut self, cx: &mut Context<Self>) {
        self.show_close_dialog = false;
        self.allow_real_close = true;
        self.config.flush_selected_model_sidecar();
        self.config.save();
        let _ = self.cleanup_audio_and_restore_mic();
        cx.quit();
    }

    pub fn confirm_close_minimize(&mut self, cx: &mut Context<Self>) {
        if self.close_dialog_remember {
            self.config.close_action = CloseAction::MinimizeToTray;
            self.config.save();
        }
        self.minimize_to_tray(cx);
    }

    pub fn confirm_close_exit(&mut self, cx: &mut Context<Self>) {
        if self.close_dialog_remember {
            self.config.close_action = CloseAction::Exit;
            self.config.save();
        }
        self.perform_clean_exit(cx);
    }

    pub fn toggle_quick_theme(&mut self, cx: &mut Context<Self>) {
        let currently_dark = self.config.theme_mode.is_dark();
        self.config.theme_mode = if currently_dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        self.config.save();
        cx.notify();
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.config.theme_mode = mode;
        self.config.save();
        cx.notify();
    }

    pub fn set_language(&mut self, lang: LanguageSetting, cx: &mut Context<Self>) {
        self.config.language = lang;
        self.config.save();
        cx.notify();
    }

    pub fn open_external_link(&self, url: &str) {
        let _ = open_url(url);
    }

    pub fn selected_model(&self) -> Option<&VoiceModel> {
        let target = self.config.selected_model_path.as_deref()?;
        self.models
            .iter()
            .find(|m| m.pth_path.to_string_lossy() == target)
    }

    pub fn current_pitch(&self) -> i32 {
        self.config
            .pitch_for_model(self.config.selected_model_path.as_deref())
    }

    pub fn set_pitch(&mut self, pitch: i32, cx: &mut Context<Self>) {
        let clamped = pitch.clamp(-24, 24);
        let key = self.config.selected_model_path.clone();
        self.config.set_pitch_for_model(key.as_deref(), clamped);
        self.config.save();
        if self.enabled {
            self.engine.update_live(json!({ "pitch": clamped }));
        }
        cx.notify();
    }

    pub fn select_model(&mut self, pth_path: String, cx: &mut Context<Self>) {
        if self.config.selected_model_path.as_deref() == Some(&pth_path) {
            return;
        }
        self.config.flush_selected_model_sidecar();
        self.config.selected_model_path = Some(pth_path);
        self.config.save();
        if self.enabled {
            self.start_voice_pipeline(true, cx);
        }
        cx.notify();
    }

    pub fn set_f0_method(&mut self, method: F0Method, cx: &mut Context<Self>) {
        if self.config.f0_method == method {
            return;
        }
        self.config.f0_method = method;
        self.config.save();
        if self.enabled {
            self.start_voice_pipeline(true, cx);
        }
        cx.notify();
    }

    pub fn set_index_rate(&mut self, rate: f32, cx: &mut Context<Self>) {
        let clamped = rate.clamp(0.0, 1.0);
        self.config.index_rate = clamped;
        self.config.save();
        if self.enabled {
            self.engine.update_live(json!({ "index_rate": clamped }));
        }
        cx.notify();
    }

    pub fn set_latency_mode(&mut self, mode: LatencyMode, cx: &mut Context<Self>) {
        if self.config.latency_mode == mode {
            return;
        }
        self.config.latency_mode = mode;
        self.config.save();
        if self.enabled {
            self.start_voice_pipeline(true, cx);
        }
        cx.notify();
    }

    pub fn reset_engine_defaults(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        self.config.reset_engine_defaults();
        self.config.save();
        if self.enabled {
            self.start_voice_pipeline(true, cx);
        }
        self.banner_notice = Some((
            s.t(
                "已恢复默认配置。",
                "Restored default settings.",
            )
            .into(),
            false,
        ));
        cx.notify();
    }

    pub fn set_threshold_db(&mut self, db: f32, cx: &mut Context<Self>) {
        let clamped = db.clamp(-75.0, -10.0);
        self.config.threshold_db = clamped;
        self.config.save();
        if self.enabled || self.telemetry.running {
            self.engine.update_live(json!({ "threshold_db": clamped }));
        }
        cx.notify();
    }

    pub fn toggle_vad(&mut self, cx: &mut Context<Self>) {
        self.config.vad_enabled = !self.config.vad_enabled;
        self.config.save();
        if self.enabled || self.telemetry.running {
            self.engine
                .update_live(json!({ "vad_enabled": self.config.vad_enabled }));
        }
        cx.notify();
    }

    pub fn toggle_monitor(&mut self, cx: &mut Context<Self>) {
        self.config.monitor_enabled = !self.config.monitor_enabled;
        self.config.save();
        if self.enabled || self.telemetry.running {
            self.engine
                .update_live(json!({ "monitor_enabled": self.config.monitor_enabled }));
        }
        cx.notify();
    }

    pub fn set_sfx_volume(&mut self, vol: f32, cx: &mut Context<Self>) {
        let clamped = vol.clamp(0.0, 1.0);
        self.config.sfx_volume = clamped;
        self.config.save();
        self.engine.update_live(json!({ "sfx_volume": clamped }));
        cx.notify();
    }

    pub fn toggle_sfx_monitor(&mut self, cx: &mut Context<Self>) {
        self.config.sfx_monitor = !self.config.sfx_monitor;
        self.config.save();
        self.engine
            .update_live(json!({ "sfx_monitor": self.config.sfx_monitor }));
        cx.notify();
    }

    pub fn refresh_devices(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        self.audio_env = inspect_audio_environment();
        self.banner_notice = Some((
            if self.audio_env.has_vbcable() {
                s.t(
                    "虚拟声卡已就绪，回到首页点击开启即可使用。",
                    "VB-CABLE is ready. Go to Voice Changer and click Start.",
                )
                .into()
            } else {
                s.t(
                    "尚未检测到虚拟声卡，请点击右侧按钮一键安装。",
                    "VB-CABLE not detected. Click Install on the right.",
                )
                .into()
            },
            !self.audio_env.has_vbcable(),
        ));
        cx.notify();
    }

    pub fn rescan_models(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        self.models = scan_models(Path::new(&self.config.models_dir));
        let still_exists = self
            .config
            .selected_model_path
            .as_deref()
            .map(|p| self.models.iter().any(|m| m.pth_path.to_string_lossy() == p))
            .unwrap_or(false);
        if !still_exists {
            self.config.selected_model_path = self
                .models
                .first()
                .map(|m| m.pth_path.to_string_lossy().to_string());
            self.config.save();
        }
        self.banner_notice = Some((
            if s.is_zh() {
                format!("已扫描到 {} 个声音模型", self.models.len())
            } else {
                format!("Found {} voice model(s)", self.models.len())
            },
            false,
        ));
        cx.notify();
    }

    pub fn rescan_sounds(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        self.sounds = scan_sounds(Path::new(&self.config.soundpad_dir));
        self.banner_notice = Some((
            if s.is_zh() {
                format!("已扫描到 {} 个本地音效", self.sounds.len())
            } else {
                format!("Found {} sound clip(s)", self.sounds.len())
            },
            false,
        ));
        cx.notify();
    }

    pub fn open_models_folder(&self) {
        open_folder(&self.config.models_dir);
    }

    pub fn open_soundpad_folder(&self) {
        open_folder(&self.config.soundpad_dir);
    }

    pub fn pick_models_folder(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(s.t("选择声音模型目录", "Select Voice Models Folder"))
            .pick_folder()
        {
            self.config.models_dir = dir.to_string_lossy().to_string();
            self.config.save();
            self.rescan_models(cx);
        }
    }

    pub fn pick_soundpad_folder(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(s.t("选择音效文件目录", "Select Soundpad Folder"))
            .pick_folder()
        {
            self.config.soundpad_dir = dir.to_string_lossy().to_string();
            self.config.save();
            self.rescan_sounds(cx);
        }
    }

    pub fn trigger_vbcable_install(&mut self, cx: &mut Context<Self>) {
        match launch_vbcable_installer() {
            Ok(msg) => self.banner_notice = Some((msg, false)),
            Err(err) => self.banner_notice = Some((err, true)),
        }
        cx.notify();
    }

    pub fn trigger_vbcable_organize(&mut self, cx: &mut Context<Self>) {
        match launch_vbcable_organizer() {
            Ok(msg) => {
                self.audio_env = inspect_audio_environment();
                self.banner_notice = Some((msg, false));
            }
            Err(err) => self.banner_notice = Some((err, true)),
        }
        cx.notify();
    }

    pub fn toggle_master_switch(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        if self.enabled {
            self.config.flush_selected_model_sidecar();
            if self.soundpad_app.is_some() {
                self.start_voice_pipeline(false, cx);
                return;
            }
            let restore = self.cleanup_audio_and_restore_mic();
            self.enabled = false;
            self.telemetry = self.engine.snapshot();
            self.tray.set_model_status(model_load_label(self.telemetry.model_load, s));
            self.banner_notice = Some(match restore {
                Ok(()) => (s.t("已关闭变声。", "Voice changer stopped.").into(), false),
                Err(error) => (error, true),
            });
            cx.notify();
        } else {
            self.start_voice_pipeline(true, cx);
        }
    }

    fn start_voice_pipeline(&mut self, enable_rvc: bool, cx: &mut Context<Self>) {
        let s = self.strings();
        self.audio_env = inspect_audio_environment();

        let Some(vb_render) = self.audio_env.vbcable_render.clone() else {
            self.banner_notice = Some((
                s.t(
                    "请先在「设置」里安装虚拟声卡 (VB-CABLE)。",
                    "Please install VB-CABLE in Settings first.",
                )
                .into(),
                true,
            ));
            self.active_tab = ActiveTab::Settings;
            cx.notify();
            return;
        };
        let Some(vb_capture) = self.audio_env.vbcable_capture.clone() else {
            self.banner_notice = Some((
                s.t(
                    "未检测到虚拟麦克风 (CABLE Output)，请检查系统声音设置。",
                    "CABLE Output not found. Check Windows Sound settings.",
                )
                .into(),
                true,
            ));
            cx.notify();
            return;
        };

        let chosen_mic = self
            .config
            .preferred_input_device
            .as_deref()
            .and_then(|name| {
                self.audio_env
                    .capture_devices
                    .iter()
                    .find(|d| d.name == name && !d.is_virtual_cable)
            })
            .or_else(|| self.audio_env.default_physical_mic())
            .cloned();

        if enable_rvc && chosen_mic.is_none() {
            self.banner_notice = Some((
                s.t("未找到可用的麦克风，请检查设备连接。", "No microphone found.").into(),
                true,
            ));
            cx.notify();
            return;
        }
        if let Err(error) = self.config.restore_recording_route() {
            self.banner_notice = Some((error, true));
            cx.notify();
            return;
        }
        if !self.audio_env.render_devices.iter().any(|endpoint| endpoint.id == vb_render.id) {
            if let Err(error) = set_vbcable_render_visible(true) {
                self.banner_notice = Some((error, true));
                cx.notify();
                return;
            }
        }
        let monitor_dev = self.audio_env.default_physical_speaker().map(|d| d.name.clone());

        let (model_path, index_path) = if enable_rvc {
            if let Some(m) = self.selected_model() {
                (
                    m.pth_path.to_string_lossy().to_string(),
                    m.index_path
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_default(),
                )
            } else {
                (String::new(), String::new())
            }
        } else {
            (String::new(), String::new())
        };

        let wait_for_model = !model_path.is_empty();
        let params = StartEngineParams {
            model_path,
            index_path,
            input_device: chosen_mic.filter(|_| enable_rvc).map(|mic| mic.name),
            output_device: Some(vb_render.name.clone()),
            monitor_device: monitor_dev,
            pitch: self.current_pitch(),
            f0_method: self.config.f0_method.as_str().to_string(),
            index_rate: self.config.index_rate,
            latency_mode: self.config.latency_mode.as_str().to_string(),
            threshold_db: self.config.threshold_db,
            vad_enabled: self.config.vad_enabled,
            monitor_enabled: self.config.monitor_enabled,
            voice_enabled: enable_rvc,
            sfx_volume: self.config.sfx_volume,
            sfx_monitor: self.config.sfx_monitor,
        };

        let started = self.engine.start_stream(params);
        self.telemetry = self.engine.snapshot();
        self.tray.set_model_status(model_load_label(self.telemetry.model_load, s));
        let Ok(request_id) = started else {
            self.pending_audio_start = None;
            self.enabled = false;
            self.banner_notice = started.err().map(|error| (error, true));
            let _ = set_vbcable_render_visible(false);
            cx.notify();
            return;
        };

        self.banner_notice = self.telemetry.model_error.clone().map(|error| (error, true));
        self.pending_audio_start = Some(PendingAudioStart {
            request_id,
            cable_capture_id: vb_capture.id,
            wait_for_model,
            soundpad_source: self.soundpad_app.clone().map(SoundpadSource::App),
        });
        self.enabled = enable_rvc;
        cx.notify();
    }

    pub fn play_soundpad_clip(&mut self, path: &str, cx: &mut Context<Self>) {
        self.play_soundpad_source(SoundpadSource::File(path.to_owned()), cx);
    }

    pub fn refresh_soundpad_apps(&mut self, cx: &mut Context<Self>) {
        match app_audio::audio_apps(self.engine.snapshot().process_id()) {
            Ok(apps) => self.soundpad_apps = Some(apps),
            Err(error) => self.banner_notice = Some((error, true)),
        }
        cx.notify();
    }

    pub fn play_soundpad_app(&mut self, app: AudioApp, cx: &mut Context<Self>) {
        self.soundpad_apps = None;
        self.play_soundpad_source(SoundpadSource::App(app), cx);
    }

    fn play_soundpad_source(&mut self, source: SoundpadSource, cx: &mut Context<Self>) {
        if self.pending_audio_start.is_none() && !self.engine.snapshot().running && !self.enabled {
            self.start_voice_pipeline(false, cx);
        }
        if let Some(start) = &mut self.pending_audio_start {
            self.soundpad_app = match &source {
                SoundpadSource::App(app) => Some(app.clone()),
                SoundpadSource::File(_) => None,
            };
            start.soundpad_source = Some(source);
            cx.notify();
            return;
        }
        if !self.engine.snapshot().running {
            return;
        }
        if !self.enabled && self.config.mic_route_backup.is_none() {
            if let Some(cable) = self.audio_env.vbcable_capture.as_ref() {
                if let Err(error) = self.route_microphone(cable.id.clone()) {
                    self.banner_notice = Some((error, true));
                }
            }
        }
        self.send_soundpad_source(source);
        cx.notify();
    }

    fn send_soundpad_source(&mut self, source: SoundpadSource) {
        let result = match source {
            SoundpadSource::File(path) => {
                self.soundpad_app = None;
                self.engine.play_sfx(&path)
            }
            SoundpadSource::App(app) => {
                let result = self.engine.play_app_audio(&app);
                self.soundpad_app = Some(app);
                result
            }
        };
        if let Err(err) = result {
            self.soundpad_app = None;
            self.banner_notice = Some((
                if self.strings().is_zh() {
                    format!("播放失败：{err}")
                } else {
                    format!("Playback error: {err}")
                },
                true,
            ));
        }
    }

    pub fn stop_soundpad(&mut self, cx: &mut Context<Self>) {
        self.soundpad_app = None;
        if self.enabled {
            if let Some(start) = &mut self.pending_audio_start {
                start.soundpad_source = None;
            }
            if self.engine.snapshot().running {
                self.engine.stop_sfx();
            }
        } else if self.pending_audio_start.is_some() || self.engine.snapshot().running {
            if let Err(error) = self.cleanup_audio_and_restore_mic() {
                self.banner_notice = Some((error, true));
            }
        }
        cx.notify();
    }

    pub fn cleanup_audio_and_restore_mic(&mut self) -> Result<(), String> {
        self.pending_audio_start = None;
        self.soundpad_app = None;
        self.engine.stop_stream();
        let restore = self.config.restore_recording_route();
        let _ = set_vbcable_render_visible(false);
        restore
    }

    fn render_sidebar(&self, p: Palette, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        let vb_ok = self.audio_env.has_vbcable();
        let nav_items = [
            (ActiveTab::Home, "●", s.t("变声", "Voice")),
            (ActiveTab::Soundpad, "♪", s.t("音效板", "Soundpad")),
            (ActiveTab::Settings, "⚙", s.t("设置", "Settings")),
        ];

        div()
            .w(px(180.0))
            .flex_shrink_0()
            .h_full()
            .bg(p.bg_sidebar)
            .border_r(px(0.5))
            .border_color(p.border)
            .flex()
            .flex_col()
            .justify_between()
            .p(px(14.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                            // Wordmark
                    .child(
                        div()
                            .px(px(6.0))
                            .pt(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded(px(8.0))
                                    .bg(p.accent)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(13.0))
                                    .text_color(p.accent_fg)
                                    .child("R"),
                            )
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .text_color(p.text_primary)
                                    .child("Easy-RVC"),
                            ),
                    )
                    // Clean vertical nav
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .children(nav_items.into_iter().map(|(tab, icon, label)| {
                                let active = self.active_tab == tab;
                                div()
                                    .id(("sidebar-nav", tab as usize))
                                    .px(px(10.0))
                                    .py(px(9.0))
                                    .rounded(px(8.0))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .bg(if active { p.accent } else { p.bg_sidebar })
                                    .border(px(0.5))
                                    .border_color(if active { p.accent } else { p.bg_sidebar })
                                    .text_color(if active {
                                        p.accent_fg
                                    } else {
                                        p.text_secondary
                                    })
                                    .hover(|st| if active { st } else { st.bg(p.bg_hover) })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.active_tab = tab;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .w(px(16.0))
                                            .flex()
                                            .justify_center()
                                            .text_size(px(12.0))
                                            .text_color(if active {
                                                p.accent_fg
                                            } else if tab == ActiveTab::Home
                                                && self.telemetry.model_load == ModelLoadState::Ready
                                            {
                                                p.success_text
                                            } else {
                                                p.text_muted
                                            })
                                            .child(icon),
                                    )
                                    .child(div().text_size(px(13.0)).child(label))
                            })),
                    ),
            )
            // Bottom quick controls
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .pt(px(12.0))
                    .border_t(px(0.5))
                    .border_color(p.border)
                    .child(
                        div()
                            .id("sidebar-theme-toggle")
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .bg(p.bg_card)
                            .border(px(0.5))
                            .border_color(p.border)
                            .cursor_pointer()
                            .hover(|st| st.bg(p.bg_hover))
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_quick_theme(cx);
                            }))
                            .child(if p.is_dark {
                                s.t("🌙 深色", "🌙 Dark")
                            } else {
                                s.t("☀ 浅色", "☀ Light")
                            })
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.text_muted)
                                    .child(s.t("切换", "Switch")),
                            ),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(12.0))
                            .text_color(if vb_ok { p.text_secondary } else { p.warning })
                            .child(
                                div()
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .rounded_full()
                                    .bg(if vb_ok { p.success } else { p.warning }),
                            )
                            .child(if vb_ok {
                                s.t("虚拟麦正常", "Virtual Mic OK")
                            } else {
                                s.t("需装虚拟麦", "Need VB-CABLE")
                            }),
                    ),
            )
    }

    fn render_telemetry_bar(&self, p: Palette, s: Strings) -> impl IntoElement {
        let model_or_gpu = self
            .selected_model()
            .map(|m| m.display_name.clone())
            .or_else(|| self.gpu_stats.gpu_name.clone())
            .unwrap_or_else(|| s.t("未选模型", "No Model").into());

        let latency_tag = match self.config.latency_mode {
            LatencyMode::Fast => "160ms",
            LatencyMode::Balanced => "280ms",
            LatencyMode::Quality => "440ms",
        };
        let engine_spec = format!("{} / {}", self.config.f0_method.short_label(), latency_tag);

        let model_vram_text = if self.telemetry.model_load.is_loading() {
            s.t("模型显存 加载中", "Model VRAM ...").into()
        } else if self.telemetry.model_vram_mb >= 1024.0 {
            let gb = self.telemetry.model_vram_mb / 1024.0;
            if s.is_zh() {
                format!("模型显存 {:.2}G", gb)
            } else {
                format!("Model {:.2}G", gb)
            }
        } else if self.telemetry.model_vram_mb > 0.5 {
            if s.is_zh() {
                format!("模型显存 {:.0}M", self.telemetry.model_vram_mb)
            } else {
                format!("Model {:.0}M", self.telemetry.model_vram_mb)
            }
        } else {
            s.t("模型显存 0M", "Model 0M").into()
        };

        let total_vram_text = if self.gpu_stats.vram_total_gb > 0.1 {
            if s.is_zh() {
                format!(
                    "总显存 {:.0}% ({:.1}/{:.0}G)",
                    self.gpu_stats.vram_pct,
                    self.gpu_stats.vram_used_gb,
                    self.gpu_stats.vram_total_gb
                )
            } else {
                format!(
                    "Total {:.0}% ({:.1}/{:.0}G)",
                    self.gpu_stats.vram_pct,
                    self.gpu_stats.vram_used_gb,
                    self.gpu_stats.vram_total_gb
                )
            }
        } else {
            s.t("总显存 --", "Total --").into()
        };

        let infer_text = match self.telemetry.model_load {
            ModelLoadState::Ready if self.telemetry.latency_ms > 0.0 => {
                format!("{:.1} ms", self.telemetry.latency_ms)
            }
            ModelLoadState::Preparing => s.t("启动中", "Starting").into(),
            ModelLoadState::Loading => s.t("加载中", "Loading").into(),
            ModelLoadState::WarmingUp => s.t("预热中", "Warming up").into(),
            ModelLoadState::Ready => s.t("就绪", "Ready").into(),
            ModelLoadState::Failed => s.t("加载失败", "Failed").into(),
            ModelLoadState::Idle => s.t("待机", "Idle").into(),
        };

        let gpu_text = format!("GPU {:.0}%", self.gpu_stats.gpu_util_pct);
        let model_vram_active = self.telemetry.model_vram_mb > 0.5;

        div()
            .px(px(16.0))
            .py(px(9.0))
            .bg(p.bg_card)
            .border_t(px(0.5))
            .border_color(p.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .overflow_hidden()
            // Model and engine settings
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_primary)
                            .child(model_or_gpu),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_muted)
                            .child(engine_spec),
                    ),
            )
            // Right: Model VRAM pill + Total GPU VRAM pill + Inference ms (amber) + GPU util % (green)
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    // Dedicated RVC model VRAM capsule (highlighted when loaded)
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(3.0))
                            .rounded_full()
                            .bg(if model_vram_active { p.accent_soft } else { p.bg_pill })
                            .border(px(0.5))
                            .border_color(if model_vram_active { p.accent } else { p.border })
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(12.0))
                            .text_color(if model_vram_active {
                                p.accent_text
                            } else {
                                p.text_secondary
                            })
                            .child("◈")
                            .child(model_vram_text),
                    )
                    // System total VRAM capsule
                    .child(
                        div()
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded_full()
                            .bg(p.bg_pill)
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child("◐")
                            .child(total_vram_text),
                    )
                    // Inference latency in warm gold/amber
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(12.0))
                            .text_color(if self.telemetry.model_load == ModelLoadState::Failed {
                                p.danger_text
                            } else {
                                p.amber
                            })
                            .child("◷")
                            .child(infer_text),
                    )
                    // GPU utilization in crisp green
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(12.0))
                            .text_color(p.success_text)
                            .child("⚡")
                            .child(gpu_text),
                    ),
            )
    }

    fn render_close_dialog(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let remember = self.close_dialog_remember;
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(p.modal_backdrop)
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(400.0))
                    .p(px(22.0))
                    .rounded(px(14.0))
                    .bg(p.bg_card)
                    .border(px(0.5))
                    .border_color(p.border_strong)
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .text_color(p.text_primary)
                            .child(s.t("关闭窗口", "Close Window")),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(p.text_secondary)
                            .child(s.t(
                                "要收进右下角托盘继续在后台变声，还是直接退出并恢复原麦克风？",
                                "Minimize to system tray to keep running, or exit and restore your microphone?",
                            )),
                    )
                    .child(
                        div()
                            .id("close-remember-checkbox")
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_dialog_remember = !this.close_dialog_remember;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .rounded(px(4.0))
                                    .border(px(0.5))
                                    .border_color(if remember { p.accent } else { p.border_strong })
                                    .bg(if remember { p.accent } else { p.bg_input })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .text_color(p.accent_fg)
                                    .child(if remember { "✓" } else { "" }),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .child(s.t(
                                        "记住我的选择，下次不再提示",
                                        "Remember my choice",
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .mt(px(4.0))
                            .child(
                                div()
                                    .id("btn-close-cancel")
                                    .px(px(12.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.bg_subtle)
                                    .text_size(px(13.0))
                                    .text_color(p.text_secondary)
                                    .cursor_pointer()
                                    .hover(|st| st.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_close_dialog = false;
                                        cx.notify();
                                    }))
                                    .child(s.t("取消", "Cancel")),
                            )
                            .child(
                                div()
                                    .id("btn-close-exit")
                                    .px(px(12.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.danger_soft)
                                    .text_size(px(13.0))
                                    .text_color(p.danger_text)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_close_exit(cx);
                                    }))
                                    .child(s.t("直接退出", "Exit")),
                            )
                            .child(
                                div()
                                    .id("btn-close-tray")
                                    .px(px(14.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.accent)
                                    .text_size(px(13.0))
                                    .text_color(p.accent_fg)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_close_minimize(cx);
                                    }))
                                    .child(s.t("最小化到后台", "Minimize to Tray")),
                            ),
                    ),
            )
    }
}

impl Render for EasyRvcApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let s = self.strings();

        let content = match self.active_tab {
            ActiveTab::Home => self.render_home_tab(p, s, cx).into_any_element(),
            ActiveTab::Soundpad => self.render_soundpad_tab(p, s, cx).into_any_element(),
            ActiveTab::Settings => self.render_settings_tab(p, s, cx).into_any_element(),
        };

        let mut right_pane = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(p.bg_canvas);

        if let Some((msg, is_warn)) = &self.banner_notice {
            right_pane = right_pane.child(
                div()
                    .px(px(20.0))
                    .py(px(9.0))
                    .bg(if *is_warn { p.danger_soft } else { p.success_soft })
                    .border_b(px(0.5))
                    .border_color(if *is_warn { p.danger } else { p.success })
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(12.0))
                    .text_color(if *is_warn {
                        p.danger_text
                    } else {
                        p.success_text
                    })
                    .child(msg.clone())
                    .child(
                        div()
                            .id("dismiss-banner")
                            .cursor_pointer()
                            .px(px(6.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.banner_notice = None;
                                cx.notify();
                            }))
                            .child("✕"),
                    ),
            );
        }

        right_pane = right_pane
            .child(
                div()
                    .id("main-scroll-body")
                    .flex_1()
                    .overflow_y_scroll()
                    .px(px(24.0))
                    .py(px(20.0))
                    .child(content),
            )
            .child(self.render_telemetry_bar(p, s));

        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .font_family("Microsoft YaHei UI")
            .bg(p.bg_canvas)
            .text_color(p.text_primary)
            .child(self.render_sidebar(p, s, cx))
            .child(right_pane);

        if self.show_close_dialog {
            root = root.child(self.render_close_dialog(p, s, cx));
        }

        root
    }
}
