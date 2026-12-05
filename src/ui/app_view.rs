use crate::app_audio::{self, AudioApp};
use crate::config::{AppConfig, CloseAction, F0Method, LatencyMode};
use crate::engine_bridge::{EngineBridge, EngineTelemetry, ModelLoadState, StartEngineParams};
use crate::gpu_monitor::{GpuMonitor, GpuStats};
use crate::i18n::{LanguageSetting, Strings};
use crate::scanner::{SoundClip, VoiceModel, scan_models, scan_sounds};
use crate::ui::hotkeys::{GlobalHotkeyListener, HotkeyAction};
use crate::ui::theme::{self, ThemeMode};
use crate::ui::tray::{TrayAction, TrayController};
use crate::win_audio::{
    AudioEnvironment, apply_recording_route, capture_recording_route, hide_window,
    inspect_audio_environment, launch_vbcable_installer, launch_vbcable_organizer, open_folder,
    open_url, set_vbcable_render_visible, show_window,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::sidebar::{Sidebar, SidebarFooter, SidebarHeader, SidebarMenu, SidebarMenuItem};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Subscription, Styled, Window, div, px, rgba,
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

    // gpui-kit interactive component states
    pub model_search_input: Entity<InputState>,
    pub model_search_query: String,
    pub pitch_slider: Entity<SliderState>,
    pub gate_slider: Entity<SliderState>,
    pub sfx_vol_slider: Entity<SliderState>,
    pub index_rate_slider: Entity<SliderState>,
    _subscriptions: Vec<Subscription>,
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

        theme::apply_theme(config.theme_mode, Some(window), cx);

        let audio_env = inspect_audio_environment();
        if audio_env.has_vbcable() {
            let _ = set_vbcable_render_visible(false);
        }
        let engine = Arc::new(EngineBridge::new());
        let gpu_monitor = GpuMonitor::start();
        let gpu_stats = gpu_monitor.snapshot();
        let tray = TrayController::new();
        let hotkeys = GlobalHotkeyListener::start();
        let hwnd_raw = Self::extract_hwnd(window);

        let initial_strings = Strings::new(config.language.resolve());
        let initial_pitch = config.pitch_for_model(config.selected_model_path.as_deref()) as f32;
        let initial_threshold = config.threshold_db;
        let initial_sfx_vol = (config.sfx_volume * 100.0).round();
        let initial_index_rate = (config.index_rate * 100.0).round();

        let model_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(initial_strings.t(
                "搜索声音模型名称...",
                "Search voice models...",
            ))
        });

        let pitch_slider = cx.new(|_| {
            SliderState::new()
                .min(-24.0)
                .max(24.0)
                .step(1.0)
                .default_value(initial_pitch)
        });
        let gate_slider = cx.new(|_| {
            SliderState::new()
                .min(-75.0)
                .max(-10.0)
                .step(1.0)
                .default_value(initial_threshold)
        });
        let sfx_vol_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .default_value(initial_sfx_vol)
        });
        let index_rate_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(5.0)
                .default_value(initial_index_rate)
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(
            &model_search_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.model_search_query = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &pitch_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(val) => {
                    this.set_pitch_internal(val.end().round() as i32, false, cx);
                }
                SliderEvent::Release(val) => {
                    this.set_pitch_internal(val.end().round() as i32, true, cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &gate_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(val) => {
                    this.set_threshold_db_internal(val.end().round(), false, cx);
                }
                SliderEvent::Release(val) => {
                    this.set_threshold_db_internal(val.end().round(), true, cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &sfx_vol_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(val) => {
                    this.set_sfx_volume_internal(val.end() / 100.0, false, cx);
                }
                SliderEvent::Release(val) => {
                    this.set_sfx_volume_internal(val.end() / 100.0, true, cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &index_rate_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(val) => {
                    this.set_index_rate_internal(val.end() / 100.0, false, cx);
                }
                SliderEvent::Release(val) => {
                    this.set_index_rate_internal(val.end() / 100.0, true, cx);
                }
            },
        ));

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
            model_search_input,
            model_search_query: String::new(),
            pitch_slider,
            gate_slider,
            sfx_vol_slider,
            index_rate_slider,
            _subscriptions: subscriptions,
        }
    }

    pub fn strings(&self) -> Strings {
        Strings::new(self.config.language.resolve())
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
                self.banner_notice = Some((
                    snap.model_error.clone().unwrap_or_else(|| label.into()),
                    true,
                ));
            } else if snap.model_load == ModelLoadState::Ready && self.active_tab != ActiveTab::Home
            {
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

        if self
            .pending_audio_start
            .as_ref()
            .is_some_and(|start| start.can_route(telemetry))
        {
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

    pub fn toggle_quick_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let currently_dark = self.config.theme_mode.is_dark();
        self.config.theme_mode = if currently_dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        self.config.save();
        theme::apply_theme(self.config.theme_mode, Some(window), cx);
        cx.notify();
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode, window: &mut Window, cx: &mut Context<Self>) {
        self.config.theme_mode = mode;
        self.config.save();
        theme::apply_theme(mode, Some(window), cx);
        cx.notify();
    }

    pub fn set_language(
        &mut self,
        lang: LanguageSetting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.language = lang;
        self.config.save();
        let s = self.strings();
        let placeholder = s.t("搜索声音模型名称...", "Search voice models...");
        self.model_search_input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
        });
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

    fn set_pitch_internal(&mut self, pitch: i32, persist: bool, cx: &mut Context<Self>) {
        let clamped = pitch.clamp(-24, 24);
        let key = self.config.selected_model_path.clone();
        self.config.set_pitch_for_model(key.as_deref(), clamped);
        if persist {
            self.config.save();
        }
        if self.enabled {
            self.engine.update_live(json!({ "pitch": clamped }));
        }
        cx.notify();
    }

    pub fn set_pitch(&mut self, pitch: i32, window: &mut Window, cx: &mut Context<Self>) {
        let clamped = pitch.clamp(-24, 24);
        self.set_pitch_internal(clamped, true, cx);
        self.pitch_slider.update(cx, |slider, cx| {
            slider.set_value(clamped as f32, window, cx);
        });
    }

    pub fn select_model(&mut self, pth_path: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.selected_model_path.as_deref() == Some(&pth_path) {
            return;
        }
        self.config.flush_selected_model_sidecar();
        self.config.selected_model_path = Some(pth_path);
        self.config.save();
        let pitch = self.current_pitch() as f32;
        self.pitch_slider.update(cx, |slider, cx| {
            slider.set_value(pitch, window, cx);
        });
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

    fn set_index_rate_internal(&mut self, rate: f32, persist: bool, cx: &mut Context<Self>) {
        let clamped = rate.clamp(0.0, 1.0);
        self.config.index_rate = clamped;
        if persist {
            self.config.save();
        }
        if self.enabled {
            self.engine.update_live(json!({ "index_rate": clamped }));
        }
        cx.notify();
    }

    pub fn set_index_rate(&mut self, rate: f32, window: &mut Window, cx: &mut Context<Self>) {
        let clamped = rate.clamp(0.0, 1.0);
        self.set_index_rate_internal(clamped, true, cx);
        self.index_rate_slider.update(cx, |slider, cx| {
            slider.set_value((clamped * 100.0).round(), window, cx);
        });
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

    pub fn reset_engine_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.strings();
        self.config.reset_engine_defaults();
        self.config.save();
        let rate_pct = (self.config.index_rate * 100.0).round();
        self.index_rate_slider.update(cx, |slider, cx| {
            slider.set_value(rate_pct, window, cx);
        });
        if self.enabled {
            self.start_voice_pipeline(true, cx);
        }
        self.banner_notice = Some((
            s.t("已恢复默认配置。", "Restored default settings.")
                .into(),
            false,
        ));
        cx.notify();
    }

    fn set_threshold_db_internal(&mut self, db: f32, persist: bool, cx: &mut Context<Self>) {
        let clamped = db.clamp(-75.0, -10.0);
        self.config.threshold_db = clamped;
        if persist {
            self.config.save();
        }
        if self.enabled || self.telemetry.running {
            self.engine.update_live(json!({ "threshold_db": clamped }));
        }
        cx.notify();
    }

    pub fn set_threshold_db(&mut self, db: f32, window: &mut Window, cx: &mut Context<Self>) {
        let clamped = db.clamp(-75.0, -10.0);
        self.set_threshold_db_internal(clamped, true, cx);
        self.gate_slider.update(cx, |slider, cx| {
            slider.set_value(clamped, window, cx);
        });
    }

    pub fn set_vad_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.vad_enabled = enabled;
        self.config.save();
        if self.enabled || self.telemetry.running {
            self.engine
                .update_live(json!({ "vad_enabled": self.config.vad_enabled }));
        }
        cx.notify();
    }

    pub fn set_monitor_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.monitor_enabled = enabled;
        self.config.save();
        if self.enabled || self.telemetry.running {
            self.engine
                .update_live(json!({ "monitor_enabled": self.config.monitor_enabled }));
        }
        cx.notify();
    }

    fn set_sfx_volume_internal(&mut self, vol: f32, persist: bool, cx: &mut Context<Self>) {
        let clamped = vol.clamp(0.0, 1.0);
        self.config.sfx_volume = clamped;
        if persist {
            self.config.save();
        }
        self.engine.update_live(json!({ "sfx_volume": clamped }));
        cx.notify();
    }

    pub fn set_sfx_monitor(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.config.sfx_monitor = enabled;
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

    pub fn rescan_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            let pitch = self.current_pitch() as f32;
            self.pitch_slider.update(cx, |slider, cx| {
                slider.set_value(pitch, window, cx);
            });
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

    pub fn pick_models_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.strings();
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(s.t("选择声音模型目录", "Select Voice Models Folder"))
            .pick_folder()
        {
            self.config.models_dir = dir.to_string_lossy().to_string();
            self.config.save();
            self.rescan_models(window, cx);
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
            self.tray
                .set_model_status(model_load_label(self.telemetry.model_load, s));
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
                s.t("未找到可用的麦克风，请检查设备连接。", "No microphone found.")
                    .into(),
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
        if !self
            .audio_env
            .render_devices
            .iter()
            .any(|endpoint| endpoint.id == vb_render.id)
        {
            if let Err(error) = set_vbcable_render_visible(true) {
                self.banner_notice = Some((error, true));
                cx.notify();
                return;
            }
        }
        let monitor_dev = self
            .audio_env
            .default_physical_speaker()
            .map(|d| d.name.clone());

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
        self.tray
            .set_model_status(model_load_label(self.telemetry.model_load, s));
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

    fn render_sidebar(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        let vb_ok = self.audio_env.has_vbcable();
        let is_dark = cx.theme().is_dark();
        let voice_ready = self.telemetry.model_load == ModelLoadState::Ready;
        let success_color = cx.theme().success;
        let primary_color = cx.theme().primary;
        let primary_fg = cx.theme().primary_foreground;
        let fg_color = cx.theme().foreground;
        let muted_fg = cx.theme().muted_foreground;

        let mut home_item = SidebarMenuItem::new(s.t("实时变声", "Voice Changer"))
            .icon(IconName::Mic)
            .active(self.active_tab == ActiveTab::Home)
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_tab = ActiveTab::Home;
                cx.notify();
            }));
        if voice_ready {
            home_item = home_item.suffix(move |_, _| {
                div().size(px(8.0)).rounded_full().bg(success_color)
            });
        }

        let soundpad_item = SidebarMenuItem::new(s.t("音效板", "Soundpad"))
            .icon(IconName::Music)
            .active(self.active_tab == ActiveTab::Soundpad)
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_tab = ActiveTab::Soundpad;
                cx.notify();
            }));

        let settings_item = SidebarMenuItem::new(s.t("设置", "Settings"))
            .icon(IconName::Settings)
            .active(self.active_tab == ActiveTab::Settings)
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_tab = ActiveTab::Settings;
                cx.notify();
            }));

        let menu = SidebarMenu::new()
            .child(home_item)
            .child(soundpad_item)
            .child(settings_item);

        let header = SidebarHeader::new().child(
            h_flex()
                .w_full()
                .items_center()
                .gap(px(10.0))
                .py(px(4.0))
                .child(
                    div()
                        .size(px(30.0))
                        .rounded(px(8.0))
                        .bg(primary_color)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(IconName::AudioWaveform)
                                .size(px(16.0))
                                .text_color(primary_fg),
                        ),
                )
                .child(
                    v_flex()
                        .gap(px(1.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(fg_color)
                                .child("Easy-RVC"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(muted_fg)
                                .child(s.t("实时 AI 变声器", "Realtime Voice AI")),
                        ),
                ),
        );

        let footer = SidebarFooter::new().child(
            v_flex()
                .w_full()
                .gap(px(8.0))
                .child(
                    Button::new("sidebar-theme-toggle")
                        .ghost()
                        .small()
                        .w_full()
                        .icon(if is_dark { IconName::Moon } else { IconName::Sun })
                        .label(if is_dark {
                            s.t("深色外观 · 切换", "Dark · Switch")
                        } else {
                            s.t("浅色外观 · 切换", "Light · Switch")
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_quick_theme(window, cx);
                        })),
                )
                .child(if vb_ok {
                    Tag::success()
                        .outline()
                        .small()
                        .rounded_full()
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(Icon::new(IconName::Check).size(px(12.0)))
                                .child(s.t("虚拟麦正常", "Virtual Mic OK")),
                        )
                } else {
                    Tag::warning()
                        .outline()
                        .small()
                        .rounded_full()
                        .child(s.t("需安装 VB-CABLE", "Need VB-CABLE"))
                }),
        );

        Sidebar::new("main-sidebar")
            .w(px(208.0))
            .collapsible(false)
            .header(header)
            .footer(footer)
            .child(menu)
    }

    fn render_telemetry_bar(&self, s: Strings, cx: &Context<Self>) -> impl IntoElement {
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
        let engine_spec = format!("{} · {}", self.config.f0_method.short_label(), latency_tag);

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
                    "VRAM {:.0}% ({:.1}/{:.0}G)",
                    self.gpu_stats.vram_pct,
                    self.gpu_stats.vram_used_gb,
                    self.gpu_stats.vram_total_gb
                )
            }
        } else {
            s.t("总显存 --", "VRAM --").into()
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
        let is_failed = self.telemetry.model_load == ModelLoadState::Failed;

        h_flex()
            .w_full()
            .px(px(16.0))
            .py(px(8.0))
            .bg(cx.theme().sidebar)
            .border_t_1()
            .border_color(cx.theme().border)
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .overflow_hidden()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().foreground)
                            .child(model_or_gpu),
                    )
                    .child(
                        Tag::secondary()
                            .outline()
                            .xsmall()
                            .child(engine_spec),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        (if model_vram_active {
                            Tag::primary().outline()
                        } else {
                            Tag::secondary().outline()
                        })
                        .xsmall()
                        .rounded_full()
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(Icon::new(IconName::Cpu).size(px(11.0)))
                                .child(model_vram_text),
                        ),
                    )
                    .child(
                        Tag::secondary()
                            .outline()
                            .xsmall()
                            .rounded_full()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(Icon::new(IconName::Gauge).size(px(11.0)))
                                    .child(total_vram_text),
                            ),
                    )
                    .child(
                        (if is_failed {
                            Tag::danger().outline()
                        } else {
                            Tag::warning().outline()
                        })
                        .xsmall()
                        .rounded_full()
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(Icon::new(IconName::Clock).size(px(11.0)))
                                .child(infer_text),
                        ),
                    )
                    .child(
                        Tag::success()
                            .outline()
                            .xsmall()
                            .rounded_full()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(Icon::new(IconName::Zap).size(px(11.0)))
                                    .child(gpu_text),
                            ),
                    ),
            )
    }

    fn render_close_dialog(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        let remember = self.close_dialog_remember;
        let backdrop = if cx.theme().is_dark() {
            rgba(0x000000B3)
        } else {
            rgba(0x00000066)
        };

        div()
            .absolute()
            .inset_0()
            .bg(backdrop)
            .flex()
            .items_center()
            .justify_center()
            .child(
                v_flex()
                    .w(px(420.0))
                    .p(px(22.0))
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .shadow_lg()
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(s.t("关闭窗口", "Close Window")),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(cx.theme().muted_foreground)
                            .child(s.t(
                                "要收进右下角托盘继续在后台变声，还是直接退出并恢复原麦克风？",
                                "Minimize to system tray to keep running, or exit and restore your microphone?",
                            )),
                    )
                    .child(
                        Checkbox::new("close-remember-checkbox")
                            .checked(remember)
                            .label(s.t("记住我的选择，下次不再提示", "Remember my choice"))
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.close_dialog_remember = *checked;
                                cx.notify();
                            })),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_end()
                            .gap(px(8.0))
                            .mt(px(4.0))
                            .child(
                                Button::new("btn-close-cancel")
                                    .ghost()
                                    .label(s.t("取消", "Cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_close_dialog = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("btn-close-exit")
                                    .danger()
                                    .label(s.t("直接退出", "Exit"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_close_exit(cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-close-tray")
                                    .primary()
                                    .label(s.t("最小化到后台", "Minimize to Tray"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_close_minimize(cx);
                                    })),
                            ),
                    ),
            )
    }
}

impl Render for EasyRvcApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();

        let content = match self.active_tab {
            ActiveTab::Home => self.render_home_tab(s, cx).into_any_element(),
            ActiveTab::Soundpad => self.render_soundpad_tab(s, cx).into_any_element(),
            ActiveTab::Settings => self.render_settings_tab(s, cx).into_any_element(),
        };

        let mut right_pane = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(cx.theme().background);

        if let Some((msg, is_warn)) = &self.banner_notice {
            let alert = if *is_warn {
                Alert::error("banner-alert", msg.clone())
            } else {
                Alert::success("banner-alert", msg.clone())
            };
            right_pane = right_pane.child(alert.banner().small().on_close(cx.listener(
                |this, _, _, cx| {
                    this.banner_notice = None;
                    cx.notify();
                },
            )));
        }

        right_pane = right_pane
            .child(
                div()
                    .id("main-scroll-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(div().px(px(22.0)).py(px(16.0)).child(content)),
            )
            .child(self.render_telemetry_bar(s, cx));

        let mut root = h_flex()
            .relative()
            .size_full()
            .font_family(cx.theme().font_family.clone())
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_sidebar(s, cx))
            .child(right_pane);

        if self.show_close_dialog {
            root = root.child(self.render_close_dialog(s, cx));
        }

        root
    }
}
