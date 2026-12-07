use crate::app_audio::{self, AudioApp};
pub use crate::config::SoundpadOutput;
use crate::config::{AppConfig, CloseAction, F0Method, LatencyMode};
use crate::engine_bridge::{
    EngineBridge, EngineTelemetry, ModelLoadState, StartEngineParams, StopOutcome,
};
use crate::gpu_monitor::{GpuMonitor, GpuStats};
use crate::i18n::{LanguageSetting, Strings};
use crate::runtime_setup::{
    available_gib, detect_gpu_plan, preferred_runtime_root, DetectedGpuPlan, RuntimeBackend,
    RuntimeManager, RuntimeSetupSnapshot, SetupPhase,
};
use crate::scanner::{SoundClip, VoiceModel, scan_models, scan_sounds};
use crate::ui::hotkeys::{GlobalHotkeyListener, HotkeyAction};
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, StatusTone, action_button, icon_button, pill_button,
    spectrum_checkbox, status_badge,
};
use crate::ui::theme::{self, ThemeMode};
use crate::ui::tray::{TrayAction, TrayController};
use crate::win_audio::{
    AudioEnvironment, apply_recording_route, capture_recording_route, hide_window,
    inspect_audio_environment, launch_vbcable_installer, launch_vbcable_organizer, open_folder,
    open_url, set_vbcable_render_visible, show_window,
};
use gpui_kit::assets::IconName;
use gpui_kit::base::FocusTrapElement;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme, Icon, h_flex, v_flex};
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, Role, StatefulInteractiveElement, Subscription, Styled, Toggled, Window, div, px, rgba,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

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

#[derive(Clone)]
enum SoundpadSource {
    File(String),
    App(AudioApp),
}

#[derive(Clone)]
struct SoundpadPlayback {
    source: SoundpadSource,
    output: SoundpadOutput,
}

struct PendingAudioStart {
    request_id: u64,
    cable_capture_id: Option<String>,
    wait_for_model: bool,
    soundpad_source: Option<SoundpadPlayback>,
}

impl PendingAudioStart {
    fn can_route(&self, telemetry: &EngineTelemetry) -> bool {
        telemetry.request_id() == self.request_id
            && telemetry.running
            && (!self.wait_for_model || telemetry.model_load == ModelLoadState::Ready)
    }
}

fn should_handle_sfx_finish(telemetry: &EngineTelemetry, handled_sfx_finish_id: u64) -> bool {
    telemetry.sfx_finished
        && telemetry.sfx_playback_id != 0
        && telemetry.sfx_playback_id != handled_sfx_finish_id
}

fn has_unhandled_error(telemetry: &EngineTelemetry, handled_error_seq: u64) -> bool {
    telemetry.error_seq != handled_error_seq
}

fn can_hide_vbcable_now(
    pending_stop_id: u64,
    enabled: bool,
    has_pending_start: bool,
    telemetry: &EngineTelemetry,
    child_alive: bool,
) -> bool {
    !enabled
        && !has_pending_start
        && !telemetry.running
        && (!child_alive || telemetry.stop_ack_request_id() >= pending_stop_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_waits_for_the_current_model_or_soundpad_stream() {
        let mut telemetry = EngineTelemetry::default();
        let mut pending = PendingAudioStart {
            request_id: telemetry.request_id(),
            cable_capture_id: Some("virtual".into()),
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

    #[test]
    fn fast_sfx_failed_between_two_snapshots_is_not_dropped() {
        // Tick 1: first snapshot before sfx_failed arrives
        let mut snap1 = EngineTelemetry::default();
        snap1.running = true;
        snap1.sfx_playback_id = 4;
        snap1.sfx_finished = false;
        snap1.error_seq = 0;

        let mut handled_sfx_finish_id = 0u64;
        let mut handled_error_seq = 0u64;
        assert!(!should_handle_sfx_finish(&snap1, handled_sfx_finish_id));
        assert!(!has_unhandled_error(&snap1, handled_error_seq));

        // Still in Tick 1: a fast sfx_failed lands before the second snapshot overwrites `self.telemetry`
        let mut snap2 = snap1.clone();
        snap2.sfx_finished = true;
        snap2.last_error = Some("Audio file corrupt".into());
        snap2.error_seq = 1;
        let stored_telemetry = snap2.clone();

        // Tick 2: even though `stored_telemetry` already has `sfx_finished = true` and `last_error = Some(...)`,
        // `handled_sfx_finish_id` and `handled_error_seq` still detect both events cleanly!
        assert!(should_handle_sfx_finish(&stored_telemetry, handled_sfx_finish_id));
        assert!(has_unhandled_error(&stored_telemetry, handled_error_seq));

        // Once handled, they do not re-trigger for the same playback/error sequence
        handled_sfx_finish_id = stored_telemetry.sfx_playback_id;
        handled_error_seq = stored_telemetry.error_seq;
        assert!(!should_handle_sfx_finish(&stored_telemetry, handled_sfx_finish_id));
        assert!(!has_unhandled_error(&stored_telemetry, handled_error_seq));

        // A subsequent identical error message still bumps error_seq and is detected
        let mut snap3 = stored_telemetry;
        snap3.sfx_playback_id = 5;
        snap3.sfx_finished = true;
        snap3.error_seq = 2;
        assert!(should_handle_sfx_finish(&snap3, handled_sfx_finish_id));
        assert!(has_unhandled_error(&snap3, handled_error_seq));
    }

    #[test]
    fn delayed_vbcable_hide_waits_for_matching_stop_ack_or_child_exit() {
        let mut telemetry = EngineTelemetry::default();
        telemetry.connected = false;
        telemetry.running = false;
        // Cold-start child still alive (connected == false before `ready`): must NOT hide without ACK
        assert!(!can_hide_vbcable_now(3, false, false, &telemetry, true));
        // Connected without matching stop ACK: must wait
        telemetry.connected = true;
        assert!(!can_hide_vbcable_now(3, false, false, &telemetry, true));
        // Running: must wait even if child_alive is false
        telemetry.running = true;
        assert!(!can_hide_vbcable_now(3, false, false, &telemetry, false));
        // Child confirmed exited and not running: safe to hide
        telemetry.running = false;
        assert!(can_hide_vbcable_now(3, false, false, &telemetry, false));
        // Enabled or pending start: must NOT hide
        assert!(!can_hide_vbcable_now(3, true, false, &telemetry, false));
        assert!(!can_hide_vbcable_now(3, false, true, &telemetry, false));
    }
}

pub struct EasyRvcApp {
    pub config: AppConfig,
    pub active_tab: ActiveTab,
    pub models: Vec<VoiceModel>,
    pub sounds: Vec<SoundClip>,
    pub soundpad_apps: Option<Vec<AudioApp>>,
    pub soundpad_app: Option<AudioApp>,
    pub soundpad_output: SoundpadOutput,
    pub soundpad_app_output: Option<SoundpadOutput>,
    standalone_soundpad_mic: bool,
    next_app_output_check: Instant,
    direct_app_check_in_flight: bool,
    app_audio_generation: u64,
    handled_sfx_finish_id: u64,
    handled_error_seq: u64,
    pending_hide_vbcable_stop_id: Option<u64>,
    pub audio_env: AudioEnvironment,
    pub engine: Arc<EngineBridge>,
    pub telemetry: EngineTelemetry,
    pub gpu_monitor: GpuMonitor,
    pub gpu_stats: GpuStats,
    pub gpu_plan: DetectedGpuPlan,
    pub selected_runtime_backend: RuntimeBackend,
    pub runtime_manager: RuntimeManager,
    pub runtime_setup: RuntimeSetupSnapshot,
    pub runtime_ready: bool,
    pub runtime_root: PathBuf,
    pub runtime_free_gib: Option<u64>,
    pub runtime_probe_pending: bool,
    pub runtime_probe_error: Option<String>,
    pub vbcable_installing: bool,
    pub vbcable_install_notice: Option<(String, bool)>,
    pub show_setup_wizard: bool,
    pub tray: TrayController,
    pub hotkeys: GlobalHotkeyListener,

    pub enabled: bool,
    pub mic_route_active: bool,
    pending_audio_start: Option<PendingAudioStart>,
    pending_soundpad_cleanup: Option<Instant>,
    folder_picker_open: bool,
    pub hwnd_raw: isize,
    pub minimized_to_tray: bool,
    pub show_close_dialog: bool,
    pub close_dialog_remember: bool,
    close_dialog_focus: FocusHandle,
    close_return_focus: Option<FocusHandle>,
    pub allow_real_close: bool,
    pub banner_notice: Option<(String, bool)>,

    // Interactive component & layout states
    pub model_search_input: Entity<InputState>,
    pub model_search_query: String,
    pub selected_model_category: Option<String>,
    pub model_grid_view: bool,
    pub sidebar_collapsed: Option<bool>,
    pub pitch_slider: Entity<SliderState>,
    pub gate_slider: Entity<SliderState>,
    pub sfx_vol_slider: Entity<SliderState>,
    pub index_rate_slider: Entity<SliderState>,
    pub pitch_focus: FocusHandle,
    pub gate_focus: FocusHandle,
    pub sfx_vol_focus: FocusHandle,
    pub index_rate_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EasyRvcApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut config = AppConfig::load();
        let app_recovery = config.restore_app_output().err();
        let recovery_error = config.restore_recording_route().err().or(app_recovery);
        let models = scan_models(Path::new(&config.models_dir));
        let sounds = scan_sounds(Path::new(&config.soundpad_dir));
        let mut config_dirty = config.sync_soundpad_hotkeys(&sounds);

        let valid_selected = config
            .selected_model_path
            .as_deref()
            .map(|p| models.iter().any(|m| m.pth_path.to_string_lossy() == p))
            .unwrap_or(false);
        if !valid_selected {
            config.selected_model_path = models
                .first()
                .map(|m| m.pth_path.to_string_lossy().to_string());
            config_dirty = true;
        }
        if config_dirty {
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
        let gpu_plan = detect_gpu_plan();
        let selected_runtime_backend = gpu_plan.recommended;
        let runtime_manager = RuntimeManager::new();
        let runtime_root = preferred_runtime_root();
        let runtime_free_gib = available_gib(&runtime_root);
        let show_setup_wizard = !audio_env.has_vbcable();
        Self::probe_runtime(cx);
        let tray = TrayController::new();
        let hotkeys = GlobalHotkeyListener::start();
        let hwnd_raw = Self::extract_hwnd(window);

        let initial_strings = Strings::new(config.language.resolve());
        let initial_soundpad_output = config.soundpad_output;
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
        window.on_window_should_close(cx, move |window, cx| {
            view_entity.update(cx, |this, cx| this.handle_window_close_request(window, cx))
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
            soundpad_output: initial_soundpad_output,
            soundpad_app_output: None,
            standalone_soundpad_mic: false,
            next_app_output_check: Instant::now(),
            direct_app_check_in_flight: false,
            app_audio_generation: 0,
            handled_sfx_finish_id: 0,
            handled_error_seq: 0,
            pending_hide_vbcable_stop_id: None,
            audio_env,
            engine,
            telemetry: EngineTelemetry::default(),
            gpu_monitor,
            gpu_stats,
            gpu_plan,
            selected_runtime_backend,
            runtime_manager,
            runtime_setup: RuntimeSetupSnapshot::default(),
            runtime_ready: false,
            runtime_root,
            runtime_free_gib,
            runtime_probe_pending: true,
            runtime_probe_error: None,
            vbcable_installing: false,
            vbcable_install_notice: None,
            show_setup_wizard,
            tray,
            hotkeys,
            enabled: false,
            mic_route_active: false,
            pending_audio_start: None,
            pending_soundpad_cleanup: None,
            folder_picker_open: false,
            hwnd_raw,
            minimized_to_tray: false,
            show_close_dialog: false,
            close_dialog_remember: false,
            close_dialog_focus: cx.focus_handle(),
            close_return_focus: None,
            allow_real_close: false,
            banner_notice: recovery_error.map(|error| (error, true)),
            model_search_input,
            model_search_query: String::new(),
            selected_model_category: None,
            model_grid_view: true,
            sidebar_collapsed: None,
            pitch_slider,
            gate_slider,
            sfx_vol_slider,
            index_rate_slider,
            pitch_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            gate_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            sfx_vol_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            index_rate_focus: cx.focus_handle().tab_index(0).tab_stop(true),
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

    fn bump_app_audio_generation(&mut self) {
        self.app_audio_generation = self.app_audio_generation.wrapping_add(1);
    }

    fn record_tick_error(&mut self, error: String, has_tick_error: &mut bool) {
        if *has_tick_error {
            if let Some((existing, true)) = &mut self.banner_notice {
                if !existing.contains(&error) {
                    existing.push('。');
                    existing.push_str(&error);
                }
                return;
            }
        }
        self.banner_notice = Some((error, true));
        *has_tick_error = true;
    }

    fn finish_hide_vbcable_after_stop(&mut self, stop_req_id: u64, outcome: StopOutcome) {
        match outcome {
            StopOutcome::Confirmed | StopOutcome::ProcessExited | StopOutcome::NoProcess => {
                let _ = set_vbcable_render_visible(false);
                self.pending_hide_vbcable_stop_id = None;
            }
            StopOutcome::TimedOut | StopOutcome::WriteFailed => {
                self.pending_hide_vbcable_stop_id = Some(stop_req_id);
            }
        }
    }

    fn maybe_finish_pending_hide_vbcable(&mut self, telemetry: &EngineTelemetry) {
        if let Some(stop_id) = self.pending_hide_vbcable_stop_id {
            if can_hide_vbcable_now(
                stop_id,
                self.enabled,
                self.pending_audio_start.is_some(),
                telemetry,
                self.engine.is_child_alive(),
            ) {
                let _ = set_vbcable_render_visible(false);
                self.pending_hide_vbcable_stop_id = None;
            }
        }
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
                    if let Some(path) = self
                        .config
                        .soundpad_hotkeys
                        .get(idx)
                        .and_then(|slot| slot.clone())
                    {
                        self.play_soundpad_clip(&path, cx);
                    }
                }
            }
        }

        self.check_direct_app_output(cx);
        let snap = self.engine.snapshot();
        let mut has_tick_error = false;
        let model_changed = snap.model_load != self.telemetry.model_load
            || snap.model_error != self.telemetry.model_error
            || snap.model_stage_detail != self.telemetry.model_stage_detail;
        if model_changed {
            let s = self.strings();
            let label = model_load_label(snap.model_load, s);
            self.tray.set_model_status(label);
            if snap.model_load == ModelLoadState::Failed {
                let file = self.selected_model().and_then(|model| model.pth_path.file_name());
                let target = file.map(|name| format!(" {}", name.to_string_lossy())).unwrap_or_default();
                let mut message = if s.is_zh() {
                    format!("无法加载模型{target}。请重新下载该文件，或选择其他模型。")
                } else {
                    format!("Could not load model{target}. Download it again or choose another model.")
                };
                if let Some(detail) = snap.model_error.as_deref() {
                    message.push(' ');
                    message.push_str(detail);
                }
                self.record_tick_error(message, &mut has_tick_error);
            } else if snap.model_load == ModelLoadState::Ready && self.active_tab != ActiveTab::Home
            {
                self.banner_notice = Some((label.into(), false));
            }
        }
        if has_unhandled_error(&snap, self.handled_error_seq) {
            self.handled_error_seq = snap.error_seq;
            if let Some(error) = &snap.last_error {
                self.record_tick_error(error.clone(), &mut has_tick_error);
            }
        }
        let audio_route_changed = self.update_audio_route(&snap, &mut has_tick_error);
        let snap = if audio_route_changed {
            let updated = self.engine.snapshot();
            if updated.model_load != snap.model_load {
                self.tray
                    .set_model_status(model_load_label(updated.model_load, self.strings()));
            }
            if has_unhandled_error(&updated, self.handled_error_seq) {
                self.handled_error_seq = updated.error_seq;
                if let Some(error) = &updated.last_error {
                    self.record_tick_error(error.clone(), &mut has_tick_error);
                }
            }
            updated
        } else {
            snap
        };
        self.maybe_finish_pending_hide_vbcable(&snap);
        if !self.minimized_to_tray {
            let g_snap = self.gpu_monitor.snapshot();

            let engine_changed = (snap.rms_db - self.telemetry.rms_db).abs() > 0.3
                || snap.gated != self.telemetry.gated
                || snap.running != self.telemetry.running
                || snap.input_device != self.telemetry.input_device
                || snap.monitor_device != self.telemetry.monitor_device
                || model_changed
                || snap.model_load.is_loading()
                || audio_route_changed
                || snap.sfx_playing != self.telemetry.sfx_playing
                || snap.status_message != self.telemetry.status_message
                || snap.last_error != self.telemetry.last_error
                || snap.error_seq != self.telemetry.error_seq
                || (snap.latency_ms - self.telemetry.latency_ms).abs() > 0.5
                || (snap.model_vram_mb - self.telemetry.model_vram_mb).abs() > 1.0;

            let gpu_changed = (g_snap.gpu_util_pct - self.gpu_stats.gpu_util_pct).abs() > 0.5
                || (g_snap.vram_pct - self.gpu_stats.vram_pct).abs() > 0.1
                || g_snap.gpu_name != self.gpu_stats.gpu_name;

            let rt_snap = self.runtime_manager.snapshot();
            let rt_changed = rt_snap.phase != self.runtime_setup.phase
                || rt_snap.elapsed_secs != self.runtime_setup.elapsed_secs
                || rt_snap.last_log != self.runtime_setup.last_log
                || rt_snap.error != self.runtime_setup.error;

            if rt_changed {
                if rt_snap.phase == SetupPhase::Done && self.runtime_setup.phase != SetupPhase::Done
                {
                    if let Some(runtime) = rt_snap.verified_runtime.clone() {
                        // The soundboard can start the old engine while installation runs.
                        if self.enabled || self.mic_route_active || self.telemetry.running {
                            if let Err(error) = self.cleanup_audio_and_restore_mic() {
                                self.banner_notice = Some((error, true));
                            }
                            self.enabled = false;
                        }
                        self.stop_soundpad(cx);
                        self.engine.shutdown();
                        if self.pending_hide_vbcable_stop_id.take().is_some() {
                            let _ = set_vbcable_render_visible(false);
                        }
                        self.engine.set_runtime(runtime);
                        self.runtime_ready = true;
                        self.runtime_probe_error = None;
                        self.runtime_free_gib = available_gib(&self.runtime_root);
                    }
                    self.audio_env = inspect_audio_environment();
                    let s = self.strings();
                    if !self
                        .banner_notice
                        .as_ref()
                        .is_some_and(|(_, is_error)| *is_error)
                    {
                        self.banner_notice = Some((
                            s.t(
                                "推理环境已通过检查。",
                                "The inference runtime passed verification.",
                            )
                            .into(),
                            false,
                        ));
                    }
                }
                self.runtime_setup = rt_snap;
            }

            self.gpu_stats = g_snap;

            if engine_changed || gpu_changed || rt_changed {
                cx.notify();
            }
        }
        self.telemetry = snap;
    }

    fn update_audio_route(
        &mut self,
        telemetry: &EngineTelemetry,
        has_tick_error: &mut bool,
    ) -> bool {
        let start_failed = self.pending_audio_start.as_ref().is_some_and(|start| {
            start.request_id == telemetry.request_id()
                && !telemetry.running
                && telemetry.last_error.is_some()
        });
        let model_failed = self.enabled && telemetry.model_load == ModelLoadState::Failed;
        let disconnected = self.telemetry.running && !telemetry.connected && !telemetry.running;
        if start_failed || model_failed || disconnected {
            self.enabled = false;
            self.mic_route_active = false;
            self.pending_audio_start = None;
            self.pending_soundpad_cleanup = None;
            let had_app = self.soundpad_app.take().is_some();
            self.soundpad_app_output = None;
            if had_app {
                self.bump_app_audio_generation();
            }
            let stop_result = if disconnected {
                None
            } else if model_failed {
                Some(
                    self.engine
                        .stop_failed_stream_and_wait(Duration::from_millis(350)),
                )
            } else {
                Some(self.engine.stop_stream_and_wait(Duration::from_millis(350)))
            };
            if let Err(error) = self.config.restore_app_output() {
                self.record_tick_error(error, has_tick_error);
            }
            if let Err(error) = self.config.restore_recording_route() {
                self.record_tick_error(error, has_tick_error);
            }
            if let Some((stop_req_id, outcome)) = stop_result {
                self.finish_hide_vbcable_after_stop(stop_req_id, outcome);
            } else {
                let _ = set_vbcable_render_visible(false);
                self.pending_hide_vbcable_stop_id = None;
            }
            return true;
        }

        let sound_finished = should_handle_sfx_finish(telemetry, self.handled_sfx_finish_id);
        if sound_finished && self.pending_audio_start.is_none() {
            self.handled_sfx_finish_id = telemetry.sfx_playback_id;
            let had_app = self.soundpad_app.take().is_some();
            self.soundpad_app_output = None;
            if had_app {
                self.bump_app_audio_generation();
            }
            if let Err(error) = self.config.restore_app_output() {
                self.record_tick_error(error, has_tick_error);
            }
            if self.enabled {
                if had_app {
                    self.engine.stop_sfx();
                }
            } else {
                self.pending_soundpad_cleanup = Some(Instant::now() + Duration::from_millis(160));
            }
            return true;
        }

        if let Some(deadline) = self.pending_soundpad_cleanup {
            if Instant::now() >= deadline {
                self.pending_soundpad_cleanup = None;
                if !self.enabled && self.pending_audio_start.is_none() {
                    if let Err(error) = self.cleanup_audio_and_restore_mic() {
                        self.record_tick_error(error, has_tick_error);
                    }
                }
                return true;
            }
        }

        if self
            .pending_audio_start
            .as_ref()
            .is_some_and(|start| start.can_route(telemetry))
        {
            let start = self.pending_audio_start.take().expect("pending audio start");
            if let Some(cable) = start.cable_capture_id {
                if (start.wait_for_model || start.soundpad_source.is_some())
                    && !self.mic_route_active
                {
                    if let Err(error) = self.route_microphone(cable) {
                        let cleanup_err = self.cleanup_audio_and_restore_mic().err();
                        if start.wait_for_model {
                            self.enabled = false;
                        }
                        self.record_tick_error(error, has_tick_error);
                        if let Some(restore_error) = cleanup_err {
                            self.record_tick_error(restore_error, has_tick_error);
                        }
                        return true;
                    }
                }
            }
            if let Some(source) = start.soundpad_source {
                if !self.send_soundpad_source(source) && !self.enabled {
                    if self
                        .banner_notice
                        .as_ref()
                        .is_some_and(|(_, is_err)| *is_err)
                    {
                        *has_tick_error = true;
                    }
                    if let Err(error) = self.cleanup_audio_and_restore_mic() {
                        self.record_tick_error(error, has_tick_error);
                    }
                }
            }
            return true;
        }

        false
    }

    fn route_microphone(&mut self, cable_capture_id: String) -> Result<(), String> {
        self.config.restore_recording_route()?;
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
        self.mic_route_active = true;
        Ok(())
    }

    fn handle_window_close_request(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.allow_real_close {
            return true;
        }

        match self.config.close_action {
            CloseAction::Ask => {
                if !self.show_close_dialog {
                    self.show_close_dialog = true;
                    self.close_return_focus = window.focused(cx);
                    self.close_dialog_focus.focus(window, cx);
                    cx.notify();
                }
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

    fn cancel_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_close_dialog = false;
        self.close_dialog_remember = false;
        if let Some(focus) = self.close_return_focus.take() {
            focus.focus(window, cx);
        } else {
            window.blur(cx);
        }
        cx.notify();
    }

    pub fn minimize_to_tray(&mut self, cx: &mut Context<Self>) {
        self.show_close_dialog = false;
        self.close_return_focus = None;
        self.minimized_to_tray = true;
        hide_window(self.hwnd_raw);
        cx.notify();
    }

    pub fn perform_clean_exit(&mut self, cx: &mut Context<Self>) {
        self.show_close_dialog = false;
        self.allow_real_close = true;
        self.runtime_manager.cancel();
        self.config.flush_selected_model_sidecar();
        self.config.save();
        let _ = self.cleanup_audio_and_restore_mic();
        if self.pending_hide_vbcable_stop_id.take().is_some() {
            self.engine.shutdown();
            let _ = set_vbcable_render_visible(false);
        }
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
        let restart = self.enabled;
        let preserved_app_playback = restart
            .then(|| {
                self.soundpad_app
                    .clone()
                    .zip(self.soundpad_app_output)
                    .or_else(|| {
                        self.pending_audio_start.as_ref().and_then(|start| {
                            start.soundpad_source.as_ref().and_then(|pb| match &pb.source {
                                SoundpadSource::App(app) => Some((app.clone(), pb.output)),
                                SoundpadSource::File(_) => None,
                            })
                        })
                    })
            })
            .flatten();
        let keep_mic_app_route = preserved_app_playback
            .as_ref()
            .is_some_and(|(_, output)| *output == SoundpadOutput::Mic)
            && self.mic_route_active
            && self.config.mic_route_backup.is_some();
        if restart {
            self.enabled = false;
            self.pending_audio_start = None;
            self.pending_soundpad_cleanup = None;
            self.engine.stop_stream();
            let restored = if keep_mic_app_route {
                Ok(())
            } else {
                self.mic_route_active = false;
                let app_restore = self.config.restore_app_output();
                let mic_restore = self.config.restore_recording_route();
                match (app_restore, mic_restore) {
                    (Ok(()), Ok(())) => Ok(()),
                    (Err(e), Ok(())) | (Ok(()), Err(e)) => Err(e),
                    (Err(e1), Err(e2)) => Err(format!("{e1}。{e2}")),
                }
            };
            self.telemetry = self.engine.snapshot();
            self.tray.set_model_status(model_load_label(self.telemetry.model_load, self.strings()));
            if let Err(error) = restored {
                if !keep_mic_app_route {
                    if self.soundpad_app.take().is_some() {
                        self.bump_app_audio_generation();
                    }
                    self.soundpad_app_output = None;
                }
                self.banner_notice = Some((error, true));
                cx.notify();
                return;
            }
        }
        self.config.flush_selected_model_sidecar();
        self.config.selected_model_path = Some(pth_path);
        self.config.save();
        if self.telemetry.model_load == ModelLoadState::Failed {
            self.engine.clear_model_failure();
            self.telemetry = self.engine.snapshot();
            self.tray.set_model_status(model_load_label(self.telemetry.model_load, self.strings()));
            self.banner_notice = None;
        }
        let pitch = self.current_pitch() as f32;
        self.pitch_slider.update(cx, |slider, cx| {
            slider.set_value(pitch, window, cx);
        });
        if restart {
            if let Some((app, output)) = preserved_app_playback {
                self.soundpad_app = Some(app);
                self.soundpad_app_output = Some(output);
                self.bump_app_audio_generation();
            }
            if !self.start_voice_pipeline(true, cx) {
                let existing_err = self
                    .banner_notice
                    .as_ref()
                    .filter(|(_, is_err)| *is_err)
                    .map(|(msg, _)| msg.clone());
                if let Err(restore_error) = self.cleanup_audio_and_restore_mic() {
                    let merged = match existing_err {
                        Some(err) if !err.contains(&restore_error) => {
                            format!("{err}。{restore_error}")
                        }
                        _ => restore_error,
                    };
                    self.banner_notice = Some((merged, true));
                }
            }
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
        let threshold = self.config.threshold_db;
        self.gate_slider.update(cx, |slider, cx| {
            slider.set_value(threshold, window, cx);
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
        if self.enabled || self.telemetry.running {
            self.engine.update_live(json!({ "sfx_volume": clamped }));
        }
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
        let previous = self.config.selected_model_path.clone();
        self.models = scan_models(Path::new(&self.config.models_dir));
        let selection_removed = previous.is_some() && self.selected_model().is_none();
        if selection_removed {
            self.config.selected_model_path = None;
            self.selected_model_category = None;
            let was_enabled = self.enabled;
            let restore_error = if was_enabled {
                let result = self.cleanup_audio_and_restore_mic();
                self.enabled = false;
                self.telemetry = self.engine.snapshot();
                self.tray.set_model_status(model_load_label(self.telemetry.model_load, s));
                result.err()
            } else {
                self.engine.clear_model_failure();
                self.telemetry = self.engine.snapshot();
                self.tray.set_model_status(model_load_label(self.telemetry.model_load, s));
                None
            };
            self.config.save();
            self.pitch_slider.update(cx, |slider, cx| {
                slider.set_value(0.0, window, cx);
            });
            self.banner_notice = Some((
                restore_error.unwrap_or_else(|| {
                    if was_enabled {
                        s.t(
                            "找不到当前模型文件，已停止变声。请重新选择音色。",
                            "Voice changing stopped because the active model file is missing. Select another voice to continue.",
                        )
                    } else {
                        s.t(
                            "当前目录中找不到上次选择的音色，请重新选择模型。",
                            "The previously selected voice is missing. Select a model to continue.",
                        )
                    }.into()
                }),
                true,
            ));
            cx.notify();
            return;
        }
        if previous.is_none() && self.models.len() == 1 {
            let path = self.models[0].pth_path.to_string_lossy().into_owned();
            self.select_model(path, window, cx);
        }
        self.banner_notice = Some(if self.models.is_empty() {
            (s.t(
                "这个文件夹里没有找到 .pth 模型，请选择存放模型的文件夹。",
                "No .pth models were found in this folder. Choose the folder containing your models.",
            ).into(), true)
        } else {
            let message = if s.is_zh() {
                format!("已扫描到 {} 个声音模型", self.models.len())
            } else {
                format!("Found {} voice model(s)", self.models.len())
            };
            (message, false)
        });
        cx.notify();
    }

    pub fn rescan_sounds(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        self.sounds = scan_sounds(Path::new(&self.config.soundpad_dir));
        if self.config.sync_soundpad_hotkeys(&self.sounds) {
            self.config.save();
        }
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
        if self.folder_picker_open {
            return;
        }
        self.folder_picker_open = true;
        let title = self
            .strings()
            .t("选择声音模型目录", "Select Voice Models Folder")
            .to_string();
        let initial_dir = self.config.models_dir.clone();

        cx.spawn_in(window, async move |weak_view, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    std::thread::spawn(move || {
                        let mut dialog = rfd::FileDialog::new().set_title(title);
                        let p = Path::new(&initial_dir);
                        if p.is_dir() {
                            dialog = dialog.set_directory(p);
                        }
                        dialog.pick_folder()
                    })
                    .join()
                    .ok()
                    .flatten()
                })
                .await;

            let _ = weak_view.update_in(cx, |this, window, cx| {
                this.folder_picker_open = false;
                if let Some(dir) = picked {
                    this.config.models_dir = dir.to_string_lossy().to_string();
                    this.config.save();
                    this.rescan_models(window, cx);
                }
            });
        })
        .detach();
    }

    pub fn pick_soundpad_folder(&mut self, cx: &mut Context<Self>) {
        if self.folder_picker_open {
            return;
        }
        self.folder_picker_open = true;
        let title = self
            .strings()
            .t("选择音效文件目录", "Select Soundpad Folder")
            .to_string();
        let initial_dir = self.config.soundpad_dir.clone();

        cx.spawn(async move |weak_view, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    std::thread::spawn(move || {
                        let mut dialog = rfd::FileDialog::new().set_title(title);
                        let p = Path::new(&initial_dir);
                        if p.is_dir() {
                            dialog = dialog.set_directory(p);
                        }
                        dialog.pick_folder()
                    })
                    .join()
                    .ok()
                    .flatten()
                })
                .await;

            let _ = weak_view.update(cx, |this, cx| {
                this.folder_picker_open = false;
                if let Some(dir) = picked {
                    this.config.soundpad_dir = dir.to_string_lossy().to_string();
                    this.config.save();
                    this.rescan_sounds(cx);
                }
            });
        })
        .detach();
    }

    fn probe_runtime(cx: &mut Context<Self>) {
        cx.spawn(async move |weak_view, cx| {
            let result = cx
                .background_executor()
                .spawn(async { EngineBridge::probe_runtime() })
                .await;
            let _ = weak_view.update(cx, |this, cx| {
                this.runtime_probe_pending = false;
                match result {
                    Ok(Some(runtime)) => {
                        if let Some(backend) = runtime
                            .backend
                            .filter(|backend| this.gpu_plan.backend_choices().contains(backend))
                        {
                            this.selected_runtime_backend = backend;
                        }
                        this.engine.set_runtime(runtime);
                        this.runtime_ready = true;
                        this.runtime_probe_error = None;
                    }
                    Ok(None) => {}
                    Err(error) => this.runtime_probe_error = Some(error),
                }
                if !this.runtime_ready && this.audio_env.has_vbcable() {
                    this.show_setup_wizard = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_runtime_folder(&mut self, cx: &mut Context<Self>) {
        if self.folder_picker_open || self.runtime_setup.phase.is_busy() {
            return;
        }
        self.folder_picker_open = true;
        let initial = self.runtime_root.clone();
        let title = self.strings().t(
            "选择推理环境的存储位置",
            "Choose where to store the runtime",
        );
        cx.spawn(async move |weak_view, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    std::thread::spawn(move || {
                        let mut dialog = rfd::FileDialog::new().set_title(title);
                        if let Some(path) = initial.ancestors().find(|p| p.is_dir()) {
                            dialog = dialog.set_directory(path);
                        }
                        dialog.pick_folder().map(|path| {
                            if path == initial {
                                path
                            } else {
                                path.join("EasyRVC-runtime")
                            }
                        })
                    })
                    .join()
                    .ok()
                    .flatten()
                })
                .await;
            let _ = weak_view.update(cx, |this, cx| {
                this.folder_picker_open = false;
                if let Some(path) = picked.filter(|_| !this.runtime_setup.phase.is_busy()) {
                    this.runtime_free_gib = available_gib(&path);
                    this.runtime_root = path;
                    this.runtime_setup = RuntimeSetupSnapshot::default();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_vbcable_install(&mut self, cx: &mut Context<Self>) {
        if self.vbcable_installing {
            return;
        }
        self.vbcable_installing = true;
        self.vbcable_install_notice = None;
        cx.notify();
        cx.spawn(async move |weak_view, cx| {
            let result = cx.background_executor().spawn(async { launch_vbcable_installer() }).await;
            let _ = weak_view.update(cx, |this, cx| {
                this.vbcable_installing = false;
                this.audio_env = inspect_audio_environment();
                let s = this.strings();
                let notice = match result {
                    Ok(()) if this.audio_env.has_vbcable() => (s.t(
                        "已检测到 VB-CABLE。若驱动安装程序提示重启，请先重启 Windows。",
                        "VB-CABLE detected. Restart Windows if the driver installer requested it.",
                    ).into(), false),
                    Ok(()) => (s.t(
                        "请按驱动安装程序提示重启 Windows，重新打开 Easy-RVC 会自动检测。",
                        "Follow the driver installer's restart prompt. Easy-RVC checks again on launch.",
                    ).into(), false),
                    Err(error) => (format!("{} {error}", s.t("VB-CABLE 安装未完成。", "VB-CABLE setup did not finish.")), true),
                };
                this.vbcable_install_notice = Some(notice.clone());
                this.banner_notice = Some(notice);
                cx.notify();
            });
        }).detach();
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

    pub fn start_runtime_install(&mut self, cx: &mut Context<Self>) {
        if self.runtime_setup.phase.is_busy() || self.runtime_probe_pending {
            return;
        }
        self.runtime_probe_error = None;
        self.runtime_manager.start_install(
            self.selected_runtime_backend,
            self.gpu_plan.rocm_gfx,
            self.runtime_root.clone(),
            EngineBridge::resolve_server_script(),
        );
        self.runtime_setup = self.runtime_manager.snapshot();
        cx.notify();
    }

    pub fn cancel_runtime_install(&mut self, cx: &mut Context<Self>) {
        self.runtime_manager.cancel();
        cx.notify();
    }

    pub fn recheck_vbcable(&mut self, cx: &mut Context<Self>) {
        self.audio_env = inspect_audio_environment();
        if self.audio_env.has_vbcable() {
            self.vbcable_install_notice = None;
        }
        cx.notify();
    }

    pub(super) fn render_runtime_location(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let needed = self.selected_runtime_backend.required_gib();
        let available = self.runtime_free_gib;
        let space = match (s.is_zh(), available) {
            (true, Some(free)) => format!("可用 {free} GiB · 建议预留 {needed} GiB"),
            (false, Some(free)) => format!("{free} GiB free · {needed} GiB recommended"),
            (true, None) => format!("建议预留 {needed} GiB"),
            (false, None) => format!("{needed} GiB recommended"),
        };
        v_flex()
            .gap(px(4.0))
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_secondary)
                            .child(s.t("推理环境存储位置", "Runtime storage")),
                    )
                    .children((!self.runtime_setup.phase.is_busy()).then(|| {
                        action_button(
                            "runtime-choose-folder",
                            sp,
                            ActionTone::Soft,
                            None,
                            s.t("更改", "Change"),
                            false,
                            cx.listener(|this, _, _, cx| this.pick_runtime_folder(cx)),
                        )
                    })),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_secondary)
                    .child(self.runtime_root.display().to_string()),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(sp.text_muted)
                    .child(space),
            )
    }

    pub(super) fn render_runtime_activity(&self, s: Strings, sp: Spectrum) -> impl IntoElement {
        let snapshot = &self.runtime_setup;
        let mut status = snapshot.phase.label(s.is_zh()).to_owned();
        if self.runtime_probe_pending {
            status = s
                .t(
                    "正在检查已有的推理环境…",
                    "Checking for an existing runtime…",
                )
                .into();
        } else if snapshot.phase.is_busy() {
            let elapsed = snapshot.elapsed_secs;
            status.push_str(&format!(" · {}:{:02}", elapsed / 60, elapsed % 60));
        }
        let error = snapshot
            .error
            .as_ref()
            .or(self.runtime_probe_error.as_ref());
        v_flex()
            .gap(px(4.0))
            .children((!status.is_empty()).then(|| {
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_primary)
                    .child(status)
            }))
            .children(
                (snapshot.phase.is_busy() && !snapshot.last_log.is_empty()).then(|| {
                    div()
                        .text_size(px(11.0))
                        .text_color(sp.text_muted)
                        .child(snapshot.last_log.clone())
                }),
            )
            .children(error.map(|error| {
                let detail = error
                    .lines()
                    .filter(|line| !line.trim().is_empty())
                    .rev()
                    .take(4)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join(" · ");
                div()
                    .text_size(px(12.0))
                    .text_color(sp.negative)
                    .child(detail)
            }))
            .children(self.engine.verified_runtime().map(|runtime| {
                div()
                    .text_size(px(12.0))
                    .text_color(sp.positive)
                    .child(runtime.summary)
            }))
    }

    pub fn toggle_master_switch(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        if self.enabled {
            self.config.flush_selected_model_sidecar();
            if self.soundpad_app.is_some()
                && self.soundpad_app_output.is_some_and(|o| o.sends_to_mic())
            {
                if !self.start_voice_pipeline(false, cx) {
                    let existing_err = self
                        .banner_notice
                        .as_ref()
                        .filter(|(_, is_err)| *is_err)
                        .map(|(msg, _)| msg.clone());
                    let restore = self.cleanup_audio_and_restore_mic();
                    self.enabled = false;
                    if let Err(restore_error) = restore {
                        let merged = match existing_err {
                            Some(err) if !err.contains(&restore_error) => {
                                format!("{err}。{restore_error}")
                            }
                            _ => restore_error,
                        };
                        self.banner_notice = Some((merged, true));
                    }
                    cx.notify();
                }
                return;
            }
            let preserved_speakers_app = (self.soundpad_app_output == Some(SoundpadOutput::Speakers))
                .then(|| self.soundpad_app.clone())
                .flatten();
            let restore = self.cleanup_audio_and_restore_mic();
            if let Some(app) = preserved_speakers_app {
                self.soundpad_app = Some(app);
                self.soundpad_app_output = Some(SoundpadOutput::Speakers);
                self.bump_app_audio_generation();
            }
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

    fn start_voice_pipeline(&mut self, enable_rvc: bool, cx: &mut Context<Self>) -> bool {
        let playback = self.pending_audio_start.as_ref()
            .and_then(|start| start.soundpad_source.clone())
            .or_else(|| self.soundpad_app.clone().zip(self.soundpad_app_output)
                .map(|(app, output)| SoundpadPlayback { source: SoundpadSource::App(app), output }));
        self.start_audio_pipeline(enable_rvc, playback, cx)
    }

    fn start_audio_pipeline(
        &mut self, enable_rvc: bool, playback: Option<SoundpadPlayback>, cx: &mut Context<Self>,
    ) -> bool {
        let s = self.strings();
        if enable_rvc && self.selected_model().is_none() {
            self.banner_notice = Some((
                s.t(
                    "当前没有可用的声音模型，请先导入或选择一个模型再开启实时变声。",
                    "No voice model selected. Add and select a model before starting the voice changer.",
                )
                .into(),
                true,
            ));
            cx.notify();
            return false;
        }
        self.audio_env = inspect_audio_environment();

        let use_virtual_output = enable_rvc || playback.as_ref().is_some_and(|playback| playback.output.sends_to_mic());
        let vb_render = self.audio_env.vbcable_render.clone().filter(|_| use_virtual_output);
        let vb_capture = self.audio_env.vbcable_capture.clone().filter(|_| use_virtual_output);
        if use_virtual_output && vb_render.is_none() {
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
            return false;
        };
        if use_virtual_output && vb_capture.is_none() {
            self.banner_notice = Some((
                s.t(
                    "未检测到虚拟麦克风 (CABLE Output)，请检查系统声音设置。",
                    "CABLE Output not found. Check Windows Sound settings.",
                )
                .into(),
                true,
            ));
            cx.notify();
            return false;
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
            return false;
        }
        let preserve_mic_route = use_virtual_output
            && self.mic_route_active
            && self.config.mic_route_backup.is_some()
            && playback.as_ref().is_some_and(|pb| {
                matches!(pb.source, SoundpadSource::App(_)) && pb.output == SoundpadOutput::Mic
            });
        if !preserve_mic_route {
            self.mic_route_active = false;
            if let Err(error) = self.config.restore_recording_route() {
                self.banner_notice = Some((error, true));
                cx.notify();
                return false;
            }
        }
        if use_virtual_output {
            self.pending_hide_vbcable_stop_id = None;
        }
        let mut enabled_vbcable_here = false;
        if vb_render.as_ref().is_some_and(|cable| {
            !self.audio_env.render_devices.iter().any(|endpoint| endpoint.id == cable.id)
        }) {
            if let Err(error) = set_vbcable_render_visible(true) {
                self.banner_notice = Some((error, true));
                cx.notify();
                return false;
            }
            enabled_vbcable_here = true;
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
            output_device: vb_render.map(|device| device.name),
            virtual_output: use_virtual_output,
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
            let mut msg = started.err().unwrap_or_default();
            if enabled_vbcable_here {
                if let Err(hide_err) = set_vbcable_render_visible(false) {
                    if !msg.is_empty() {
                        msg.push('。');
                    }
                    msg.push_str(&hide_err);
                }
            }
            if !msg.is_empty() {
                self.banner_notice = Some((msg, true));
            }
            cx.notify();
            return false;
        };

        self.pending_soundpad_cleanup = None;
        if use_virtual_output {
            self.pending_hide_vbcable_stop_id = None;
        }
        self.banner_notice = self.telemetry.model_error.clone().map(|error| (error, true));
        self.pending_audio_start = Some(PendingAudioStart {
            request_id,
            cable_capture_id: vb_capture.map(|device| device.id),
            wait_for_model,
            soundpad_source: playback,
        });
        self.standalone_soundpad_mic = use_virtual_output;
        self.enabled = enable_rvc;
        self.bump_app_audio_generation();
        cx.notify();
        true
    }

    pub fn play_soundpad_clip(&mut self, path: &str, cx: &mut Context<Self>) {
        self.play_soundpad_clip_to(path, self.soundpad_output, cx);
    }

    pub fn play_soundpad_clip_to(&mut self, path: &str, output: SoundpadOutput, cx: &mut Context<Self>) {
        let source = SoundpadSource::File(path.to_owned());
        self.play_soundpad_source(SoundpadPlayback { source, output }, cx);
    }

    pub fn refresh_soundpad_apps(&mut self, cx: &mut Context<Self>) {
        if self.soundpad_app.is_none() {
            if let Err(error) = self.config.restore_app_output() {
                self.banner_notice = Some((error, true));
            }
        }
        match app_audio::audio_apps(self.engine.snapshot().audio_process_id()) {
            Ok(apps) => self.soundpad_apps = Some(apps),
            Err(error) => self.banner_notice = Some((error, true)),
        }
        cx.notify();
    }

    pub fn play_soundpad_app(&mut self, app: AudioApp, cx: &mut Context<Self>) {
        self.play_soundpad_app_to(app, self.soundpad_output, cx);
    }

    pub fn play_soundpad_app_to(&mut self, app: AudioApp, output: SoundpadOutput, cx: &mut Context<Self>) {
        self.soundpad_apps = None;
        self.play_soundpad_source(SoundpadPlayback { source: SoundpadSource::App(app), output }, cx);
    }

    pub fn set_soundpad_output(&mut self, output: SoundpadOutput, cx: &mut Context<Self>) {
        if self.soundpad_output != output {
            self.stop_soundpad(cx);
            self.soundpad_output = output;
            self.config.soundpad_output = output;
            self.config.save();
            cx.notify();
        }
    }

    fn play_soundpad_source(&mut self, playback: SoundpadPlayback, cx: &mut Context<Self>) {
        if matches!(&playback.source, SoundpadSource::App(_)) && playback.output == SoundpadOutput::Speakers {
            self.stop_soundpad(cx);
            if self.send_soundpad_source(playback) {
                self.pending_soundpad_cleanup = None;
            }
            cx.notify();
            return;
        }

        let needs_mic = playback.output.sends_to_mic();
        let running = self.engine.snapshot().running;
        if !self.enabled && ((!running && self.pending_audio_start.is_none())
            || self.standalone_soundpad_mic != needs_mic)
        {
            self.stop_soundpad(cx);
            let _ = self.start_audio_pipeline(false, Some(playback), cx);
            return;
        }
        if let Some(start) = &mut self.pending_audio_start {
            self.pending_soundpad_cleanup = None;
            start.soundpad_source = Some(playback);
            cx.notify();
            return;
        }
        if !running {
            return;
        }
        if needs_mic && !self.enabled && !self.mic_route_active {
            let route_result = match self.audio_env.vbcable_capture.as_ref().map(|c| c.id.clone()) {
                Some(cable) => self.route_microphone(cable),
                None => Err(self
                    .strings()
                    .t(
                        "未检测到虚拟麦克风 (CABLE Output)，请检查系统声音设置。",
                        "CABLE Output not found. Check Windows Sound settings.",
                    )
                    .into()),
            };
            if let Err(error) = route_result {
                let merged = match self.cleanup_audio_and_restore_mic() {
                    Ok(()) => error,
                    Err(restore_error) if !error.contains(&restore_error) => {
                        format!("{error}。{restore_error}")
                    }
                    Err(_) => error,
                };
                self.banner_notice = Some((merged, true));
                cx.notify();
                return;
            }
        }
        if self.send_soundpad_source(playback) {
            self.pending_soundpad_cleanup = None;
        } else if !self.enabled {
            let existing_err = self
                .banner_notice
                .as_ref()
                .filter(|(_, is_err)| *is_err)
                .map(|(msg, _)| msg.clone());
            if let Err(restore_error) = self.cleanup_audio_and_restore_mic() {
                let merged = match existing_err {
                    Some(err) if !err.contains(&restore_error) => {
                        format!("{err}。{restore_error}")
                    }
                    _ => restore_error,
                };
                self.banner_notice = Some((merged, true));
            }
        }
        cx.notify();
    }

    fn send_soundpad_source(&mut self, playback: SoundpadPlayback) -> bool {
        let keep_existing_mic_route = match (&playback.source, playback.output) {
            (SoundpadSource::App(app), SoundpadOutput::Mic) => self
                .audio_env
                .vbcable_render
                .as_ref()
                .is_some_and(|cable| {
                    self.config
                        .has_app_output_backup_for_process(app.pid, &cable.id)
                }),
            _ => false,
        };
        let was_active = self.soundpad_app.take().is_some();
        self.soundpad_app_output = None;
        if was_active {
            self.bump_app_audio_generation();
        }
        if !keep_existing_mic_route {
            if let Err(error) = self.config.restore_app_output() {
                if was_active && self.config.has_app_output_backup() {
                    self.banner_notice = Some((error, true));
                    return false;
                }
            }
        }
        let output = playback.output;
        let result = match playback.source {
            SoundpadSource::File(path) => self.engine.play_sfx(&path, !output.sends_to_mic(), output.plays_locally()),
            SoundpadSource::App(app) => self.connect_soundpad_app(app, output),
        };
        if let Err(error) = result {
            let error = match self.config.restore_app_output() {
                Ok(()) => error,
                Err(restore_error) => format!("{error}。{restore_error}"),
            };
            self.banner_notice = Some((error, true));
            return false;
        }
        true
    }

    fn check_direct_app_output(&mut self, cx: &mut Context<Self>) {
        if self.direct_app_check_in_flight || Instant::now() < self.next_app_output_check {
            return;
        }
        let Some((app, mode)) = self.soundpad_app.as_ref().zip(self.soundpad_app_output) else {
            if self.config.has_app_output_backup() {
                self.next_app_output_check = Instant::now() + Duration::from_secs(5);
                let _ = self.config.restore_app_output();
            }
            return;
        };
        if mode == SoundpadOutput::SpeakersAndMic {
            return;
        }
        self.next_app_output_check = Instant::now() + Duration::from_secs(1);
        self.direct_app_check_in_flight = true;
        let generation = self.app_audio_generation;
        let pid = app.pid;
        let engine_pid = self.engine.snapshot().audio_process_id();
        let cable_id = (mode == SoundpadOutput::Mic)
            .then(|| self.audio_env.vbcable_render.as_ref().map(|c| c.id.clone()))
            .flatten();

        cx.spawn(async move |weak_view, cx| {
            let (alive, still_audible) = cx
                .background_executor()
                .spawn(async move {
                    let alive = app_audio::is_process_alive(pid);
                    if !alive {
                        return (false, false);
                    }
                    let still_audible = if let Some(cable_id) = cable_id {
                        app_audio::audio_apps(engine_pid)
                            .ok()
                            .and_then(|apps| apps.into_iter().find(|a| a.pid == pid))
                            .is_some_and(|a| a.audible_output_ids.iter().any(|id| id != &cable_id))
                    } else {
                        false
                    };
                    (true, still_audible)
                })
                .await;

            let _ = weak_view.update(cx, |this, cx| {
                this.direct_app_check_in_flight = false;
                let still_same = this.app_audio_generation == generation
                    && this.soundpad_app.as_ref().map(|a| a.pid) == Some(pid)
                    && this.soundpad_app_output == Some(mode);
                if !still_same {
                    return;
                }
                if !alive {
                    this.stop_soundpad(cx);
                } else if still_audible {
                    this.stop_soundpad(cx);
                    let s = this.strings();
                    this.banner_notice = Some((
                        s.t(
                            "应用仍在扬声器上播放。请在应用内重新选择输出设备后再试。",
                            "The app kept playing on its speakers. Re-select its output device in the app and try again.",
                        )
                        .into(),
                        true,
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn connect_soundpad_app(&mut self, app: AudioApp, output: SoundpadOutput) -> Result<(), String> {
        if output == SoundpadOutput::Mic {
            self.engine.stop_sfx();
            let cable_id = self
                .audio_env
                .vbcable_render
                .as_ref()
                .ok_or("找不到虚拟声卡的播放设备。")?
                .id
                .clone();
            let has_backup = self
                .config
                .has_app_output_backup_for_process(app.pid, &cable_id);
            let routed_to_cable = match app_audio::is_routed_to(app.pid, &cable_id) {
                Ok(routed) => routed,
                Err(_) => app_audio::audio_apps(self.engine.snapshot().audio_process_id())?
                    .into_iter()
                    .find(|current| current.pid == app.pid)
                    .is_some_and(|current| {
                        !current.output_ids.is_empty()
                            && current.output_ids.iter().all(|id| id == &cable_id)
                    }),
            };
            if routed_to_cable {
                // Even if Windows per-role policy already points to VB-CABLE, an app can
                // override output internally and still emit audible sound to speakers.
                let audible_on_other = app_audio::audio_apps(self.engine.snapshot().audio_process_id())
                    .ok()
                    .and_then(|apps| apps.into_iter().find(|current| current.pid == app.pid))
                    .is_some_and(|current| {
                        current.audible_output_ids.iter().any(|id| id != &cable_id)
                    });
                if audible_on_other {
                    return Err(
                        "应用仍在扬声器上播放。请在应用内重新选择输出设备后再试。".into()
                    );
                }
                if !has_backup {
                    self.config.redirect_app_output(app.pid, &cable_id)?;
                }
            } else if has_backup {
                self.config.reapply_app_output()?;
            } else {
                self.config.redirect_app_output(app.pid, &cable_id)?;
            }
        } else {
            // An application already assigned to our cable needs a physical output
            // before its original audio can be heard, or before we capture a copy.
            let mut rescued_cable_id: Option<String> = None;
            if let Some(cable) = self.audio_env.vbcable_render.as_ref() {
                let on_cable = match app_audio::is_routed_to(app.pid, &cable.id) {
                    Ok(true) => true,
                    _ => {
                        if app.output_ids.contains(&cable.id) {
                            app_audio::audio_apps(self.engine.snapshot().audio_process_id())?
                                .into_iter()
                                .find(|current| current.pid == app.pid)
                                .is_some_and(|current| current.output_ids.contains(&cable.id))
                        } else {
                            false
                        }
                    }
                };
                if on_cable {
                    rescued_cable_id = Some(cable.id.clone());
                }
            }
            if let Some(cable_id) = rescued_cable_id {
                let speaker = self
                    .audio_env
                    .default_physical_speaker()
                    .ok_or("找不到本机扬声器。")?;
                self.config.switch_app_output_without_backup(
                    app.pid,
                    &speaker.id,
                    Some(&cable_id),
                )?;
            }
            if output == SoundpadOutput::SpeakersAndMic {
                self.engine.play_app_audio(&app)?;
            }
        }
        self.soundpad_app = Some(app);
        self.soundpad_app_output = Some(output);
        self.bump_app_audio_generation();
        self.next_app_output_check = Instant::now() + Duration::from_secs(2);
        Ok(())
    }

    pub fn stop_soundpad(&mut self, cx: &mut Context<Self>) {
        let had_pending_cleanup = self.pending_soundpad_cleanup.take().is_some();
        let had_app = self.soundpad_app.take().is_some();
        self.soundpad_app_output = None;
        if had_app {
            self.bump_app_audio_generation();
        }
        if self.enabled {
            if let Some(start) = &mut self.pending_audio_start {
                start.soundpad_source = None;
            }
            self.engine.stop_sfx();
            if let Err(error) = self.config.restore_app_output() {
                self.banner_notice = Some((error, true));
            }
        } else if had_app || had_pending_cleanup || self.pending_audio_start.is_some()
            || self.engine.snapshot().running
            || self.config.mic_route_backup.is_some()
            || self.config.has_app_output_backup()
        {
            if let Err(error) = self.cleanup_audio_and_restore_mic() {
                self.banner_notice = Some((error, true));
            }
        }
        cx.notify();
    }

    pub fn cleanup_audio_and_restore_mic(&mut self) -> Result<(), String> {
        self.pending_audio_start = None;
        self.pending_soundpad_cleanup = None;
        let had_app = self.soundpad_app.take().is_some();
        self.soundpad_app_output = None;
        if had_app {
            self.bump_app_audio_generation();
        }
        let (stop_req_id, outcome) = self.engine.stop_stream_and_wait(Duration::from_millis(350));
        self.mic_route_active = false;
        let app_restore = self.config.restore_app_output();
        let mic_restore = self.config.restore_recording_route();
        self.finish_hide_vbcable_after_stop(stop_req_id, outcome);
        match (app_restore, mic_restore) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(e), Ok(())) | (Ok(()), Err(e)) => Err(e),
            (Err(e1), Err(e2)) => Err(format!("{e1}。{e2}")),
        }
    }

    pub fn open_tab(&mut self, tab: ActiveTab, cx: &mut Context<Self>) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.banner_notice = None;
            cx.notify();
        }
    }

    fn render_sidebar(
        &self,
        s: Strings,
        sp: Spectrum,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let vb_ok = self.audio_env.has_vbcable();
        let is_dark = sp.is_dark;
        let voice_ready = self.telemetry.model_load == ModelLoadState::Ready;
        let voice_loading = self.telemetry.model_load.is_loading();

        let nav_items: [(ActiveTab, IconName, &str, bool); 3] = [
            (
                ActiveTab::Home,
                IconName::Mic,
                s.t("实时变声", "Voice Changer"),
                voice_ready || voice_loading,
            ),
            (
                ActiveTab::Soundpad,
                IconName::Music,
                s.t("音效板", "Soundpad"),
                self.telemetry.sfx_playing || self.soundpad_app.is_some(),
            ),
            (
                ActiveTab::Settings,
                IconName::Settings,
                s.t("设置", "Settings"),
                false,
            ),
        ];

        let brand_badge = div()
            .size(px(32.0))
            .rounded(px(9.0))
            .bg(sp.accent)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .child(
                Icon::new(IconName::AudioWaveform)
                    .size(px(16.0))
                    .text_color(sp.on_accent),
            );

        let header = if collapsed {
            v_flex()
                .w_full()
                .items_center()
                .gap(px(10.0))
                .pt(px(14.0))
                .pb(px(10.0))
                .child(brand_badge)
                .child(icon_button(
                    "sidebar-collapse-toggle",
                    sp,
                    s.t("展开侧栏", "Expand Sidebar"),
                    false,
                    true,
                    30.0,
                    Icon::new(IconName::PanelLeft)
                        .size(px(14.0))
                        .text_color(sp.text_muted),
                    cx.listener(|this, _, _, cx| {
                        this.sidebar_collapsed = Some(false);
                        cx.notify();
                    }),
                ))
        } else {
            v_flex()
                .w_full()
                .px(px(14.0))
                .pt(px(14.0))
                .pb(px(12.0))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(10.0))
                                .min_w_0()
                                .child(brand_badge)
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(sp.text_primary)
                                        .child("Easy-RVC"),
                                ),
                        )
                        .child(icon_button(
                            "sidebar-collapse-toggle",
                            sp,
                            s.t("收起侧栏", "Collapse Sidebar"),
                            false,
                            true,
                            28.0,
                            Icon::new(IconName::PanelLeft)
                                .size(px(14.0))
                                .text_color(sp.text_muted),
                            cx.listener(|this, _, _, cx| {
                                this.sidebar_collapsed = Some(true);
                                cx.notify();
                            }),
                        )),
                )
        };

        let mut nav = v_flex()
            .flex_1()
            .w_full()
            .px(px(if collapsed { 10.0 } else { 10.0 }))
            .py(px(6.0))
            .gap(px(4.0));

        for (idx, (tab, icon, label, active_dot)) in nav_items.into_iter().enumerate() {
            let is_active = self.active_tab == tab;
            let item = if collapsed {
                let bg = if is_active {
                    sp.inverse_bg
                } else {
                    gpui_kit::transparent_black()
                };
                let fg = if is_active {
                    sp.inverse_fg
                } else {
                    sp.text_secondary
                };
                let hover_bg = if is_active {
                    sp.inverse_hover
                } else {
                    sp.control_bg
                };

                div()
                    .id(("nav-rail", idx))
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_toggled(if is_active { Toggled::True } else { Toggled::False })
                    .tab_index(0)
                    .focus_visible(move |style| style.border(px(0.5)).border_color(sp.accent_text))
                    .relative()
                    .w_full()
                    .h(px(40.0))
                    .rounded(px(10.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(bg)
                    .cursor_pointer()
                    .hover(move |st| st.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_tab(tab, cx);
                    }))
                    .child(Icon::new(icon).size(px(17.0)).text_color(fg))
                    .children(active_dot.then(|| {
                        div()
                            .absolute()
                            .top(px(7.0))
                            .right(px(9.0))
                            .size(px(7.0))
                            .rounded_full()
                            .bg(sp.positive)
                    }))
            } else {
                let bg = if is_active {
                    sp.layer_2
                } else {
                    gpui_kit::transparent_black()
                };
                let hover_bg = if is_active {
                    sp.layer_2
                } else {
                    sp.control_bg
                };
                let icon_color = if is_active {
                    sp.accent
                } else {
                    sp.text_muted
                };
                let text_color = if is_active {
                    sp.text_primary
                } else {
                    sp.text_secondary
                };

                let row = h_flex()
                    .id(("nav-item", idx))
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_toggled(if is_active { Toggled::True } else { Toggled::False })
                    .tab_index(0)
                    .focus_visible(move |style| style.border(px(0.5)).border_color(sp.accent_text))
                    .w_full()
                    .h(px(38.0))
                    .px(px(11.0))
                    .rounded(px(9.0))
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .bg(bg)
                    .cursor_pointer()
                    .hover(move |st| st.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_tab(tab, cx);
                    }));

                row.child(
                    h_flex()
                        .items_center()
                        .gap(px(10.0))
                        .min_w_0()
                        .child(Icon::new(icon).size(px(16.0)).text_color(icon_color))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(if is_active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(text_color)
                                .child(label),
                        ),
                )
                .children(active_dot.then(|| {
                    div()
                        .size(px(7.0))
                        .rounded_full()
                        .bg(if voice_loading && tab == ActiveTab::Home {
                            sp.accent
                        } else {
                            sp.positive
                        })
                }))
            };
            nav = nav.child(item);
        }

        let footer = if collapsed {
            v_flex()
                .w_full()
                .items_center()
                .px(px(10.0))
                .py(px(12.0))
                .gap(px(8.0))
                .border_t(px(0.5))
                .border_color(sp.border_subtle)
                .child(icon_button(
                    "sidebar-theme-toggle",
                    sp,
                    if is_dark { s.t("切换到浅色", "Switch to Light") } else { s.t("切换到深色", "Switch to Dark") },
                    false,
                    false,
                    36.0,
                    Icon::new(if is_dark { IconName::Moon } else { IconName::Sun })
                        .size(px(15.0))
                        .text_color(sp.text_primary),
                    cx.listener(|this, _, window, cx| {
                        this.toggle_quick_theme(window, cx);
                    }),
                ))
                .child(
                    div()
                        .id("sidebar-vb-dot")
                        .size(px(28.0))
                        .rounded_full()
                        .bg(if vb_ok {
                            sp.positive_soft
                        } else {
                            sp.notice_soft
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_tab = ActiveTab::Settings;
                            cx.notify();
                        }))
                        .child(div().size(px(8.0)).rounded_full().bg(if vb_ok {
                            sp.positive
                        } else {
                            sp.notice
                        })),
                )
        } else {
            v_flex()
                .w_full()
                .px(px(12.0))
                .py(px(12.0))
                .gap(px(8.0))
                .border_t(px(0.5))
                .border_color(sp.border_subtle)
                .child(
                    action_button(
                        "sidebar-theme-toggle",
                        sp,
                        ActionTone::Soft,
                        Some(if is_dark { IconName::Moon } else { IconName::Sun }),
                        if is_dark {
                            s.t("切换到浅色", "Switch to Light")
                        } else {
                            s.t("切换到深色", "Switch to Dark")
                        },
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.toggle_quick_theme(window, cx);
                        }),
                    )
                    .w_full(),
                )
                .child(
                    div()
                        .id("sidebar-vb-status")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_tab = ActiveTab::Settings;
                            cx.notify();
                        }))
                        .child(
                            status_badge(
                                sp,
                                if vb_ok {
                                    StatusTone::Positive
                                } else {
                                    StatusTone::Notice
                                },
                                true,
                                if vb_ok {
                                    s.t("虚拟麦已就绪", "Virtual Mic Ready")
                                } else {
                                    s.t("需安装 VB-CABLE", "Install VB-CABLE")
                                },
                            )
                            .w_full()
                            .justify_center()
                            .h(px(26.0)),
                        ),
                )
        };

        v_flex()
            .w(px(if collapsed { 64.0 } else { 204.0 }))
            .h_full()
            .flex_shrink_0()
            .bg(sp.layer_0)
            .border_r(px(0.5))
            .border_color(sp.border_subtle)
            .child(header)
            .child(nav)
            .child(footer)
    }

    fn render_telemetry_bar(
        &self,
        s: Strings,
        sp: Spectrum,
        content_w: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let _ = cx;
        let model_or_gpu = self
            .selected_model()
            .map(|m| m.short_name().to_string())
            .or_else(|| self.gpu_stats.gpu_name.clone())
            .unwrap_or_else(|| s.t("未选模型", "No Model").into());

        let latency_tag = match self.config.latency_mode {
            LatencyMode::Fast => "160ms",
            LatencyMode::Balanced => "280ms",
            LatencyMode::Quality => "440ms",
        };
        let engine_spec = format!("{} / {}", self.config.f0_method.short_label(), latency_tag);

        let model_vram_text = if self.telemetry.model_load.is_loading() {
            s.t("显存加载中", "VRAM ...").into()
        } else if self.telemetry.model_vram_mb >= 1024.0 {
            let gb = self.telemetry.model_vram_mb / 1024.0;
            if s.is_zh() {
                format!("模型 {:.2}G", gb)
            } else {
                format!("Model {:.2}G", gb)
            }
        } else if self.telemetry.model_vram_mb > 0.5 {
            if s.is_zh() {
                format!("模型 {:.0}M", self.telemetry.model_vram_mb)
            } else {
                format!("Model {:.0}M", self.telemetry.model_vram_mb)
            }
        } else {
            s.t("模型 0M", "Model 0M").into()
        };

        let total_vram_text = if self.gpu_stats.vram_total_gb > 0.1 {
            if s.is_zh() {
                format!(
                    "显存 {:.0}% ({:.1}/{:.0}G)",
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
            s.t("显存 --", "VRAM --").into()
        };

        let infer_text = match self.telemetry.model_load {
            ModelLoadState::Ready if self.telemetry.latency_ms > 0.0 => {
                format!("{:.1} ms", self.telemetry.latency_ms)
            }
            ModelLoadState::Preparing => s.t("启动中", "Starting").into(),
            ModelLoadState::Loading => s.t("加载中", "Loading").into(),
            ModelLoadState::WarmingUp => s.t("预热中", "Warming").into(),
            ModelLoadState::Ready => s.t("就绪", "Ready").into(),
            ModelLoadState::Failed => s.t("失败", "Failed").into(),
            ModelLoadState::Idle => s.t("待机", "Idle").into(),
        };

        let gpu_text = format!("GPU {:.0}%", self.gpu_stats.gpu_util_pct);
        let status_dot_color = match self.telemetry.model_load {
            ModelLoadState::Ready => sp.positive,
            ModelLoadState::Failed => sp.negative,
            _ if self.enabled => sp.accent,
            _ => sp.text_muted,
        };

        let metric = |icon: IconName, color: gpui_kit::Hsla, text: String| {
            h_flex()
                .items_center()
                .gap(px(5.0))
                .child(Icon::new(icon).size(px(11.5)).text_color(color))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(sp.text_secondary)
                        .child(text),
                )
        };
        let sep = || div().w(px(0.5)).h(px(12.0)).bg(sp.border_subtle);

        let show_total_vram = content_w >= 760.0;

        h_flex()
            .w_full()
            .h(px(32.0))
            .flex_shrink_0()
            .px(px(16.0))
            .bg(sp.layer_0)
            .border_t(px(0.5))
            .border_color(sp.border_subtle)
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .overflow_hidden()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().size(px(7.0)).rounded_full().flex_shrink_0().bg(status_dot_color))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(sp.text_primary)
                            .child(model_or_gpu),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(sp.control_bg)
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .flex_shrink_0()
                            .child(engine_spec),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .child(metric(
                        IconName::Cpu,
                        if self.telemetry.model_vram_mb > 0.5 {
                            sp.accent
                        } else {
                            sp.text_muted
                        },
                        model_vram_text,
                    ))
                    .children(show_total_vram.then(|| sep()))
                    .children(
                        show_total_vram
                            .then(|| metric(IconName::Gauge, sp.text_muted, total_vram_text)),
                    )
                    .child(sep())
                    .child(metric(
                        IconName::Clock,
                        if self.telemetry.model_load == ModelLoadState::Failed {
                            sp.negative
                        } else if self.telemetry.model_load == ModelLoadState::Ready {
                            sp.positive
                        } else {
                            sp.notice
                        },
                        infer_text,
                    ))
                    .child(sep())
                    .child(metric(IconName::Zap, sp.positive, gpu_text)),
            )
    }

    fn render_close_dialog(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let remember = self.close_dialog_remember;
        let backdrop = if sp.is_dark {
            rgba(0x000000b3)
        } else {
            rgba(0x00000066)
        };

        div()
            .id("close-dialog-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .bg(backdrop)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_up(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(|_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                v_flex()
                    .id("close-dialog-card")
                    .role(Role::Dialog)
                    .aria_label(s.t("关闭窗口", "Close Window"))
                    .on_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            this.cancel_close(window, cx);
                        }
                    }))
                    .w(px(430.0))
                    .p(px(24.0))
                    .rounded(px(14.0))
                    .bg(sp.layer_2)
                    .border(px(0.5))
                    .border_color(sp.border_subtle)
                    .shadow_lg()
                    .gap(px(14.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_up(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(s.t("关闭窗口", "Close Window")),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(sp.text_secondary)
                            .child(s.t(
                                "要收进右下角托盘继续在后台变声，还是直接退出并恢复原麦克风？",
                                "Minimize to system tray to keep running, or exit and restore your microphone?",
                            )),
                    )
                    .child(spectrum_checkbox(
                        "close-remember-checkbox",
                        sp,
                        remember,
                        s.t("记住我的选择，下次不再提示", "Remember my choice"),
                        cx.listener(|this, checked: &bool, _, cx| {
                            cx.stop_propagation();
                            this.close_dialog_remember = *checked;
                            cx.notify();
                        }),
                    ))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_end()
                            .gap(px(8.0))
                            .mt(px(6.0))
                            .child(action_button(
                                "btn-close-cancel",
                                sp,
                                ActionTone::Quiet,
                                None,
                                s.t("取消", "Cancel"),
                                false,
                                cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.cancel_close(window, cx);
                                }),
                            ))
                            .child(pill_button(
                                "btn-close-exit",
                                sp,
                                PillTone::Negative,
                                None,
                                s.t("直接退出", "Exit"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.confirm_close_exit(cx);
                                }),
                            ))
                            .child(pill_button(
                                "btn-close-tray",
                                sp,
                                PillTone::Accent,
                                None,
                                s.t("最小化到后台", "Minimize to Tray"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.confirm_close_minimize(cx);
                                }),
                            )),
                    )
                    .focus_trap("close-dialog-focus", &self.close_dialog_focus),
            )
    }
}

impl Render for EasyRvcApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let sp = Spectrum::of(cx.theme().is_dark());
        let viewport = window.viewport_size();
        let vw: f32 = viewport.width.into();
        let vh: f32 = viewport.height.into();

        let sidebar_collapsed = self.sidebar_collapsed.unwrap_or(vw < 1040.0);
        let sidebar_w = if sidebar_collapsed { 64.0 } else { 204.0 };
        let content_w = (vw - sidebar_w).max(320.0);
        let content_h = (vh - 32.0).max(320.0);

        let mut right_pane = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(sp.layer_1);

        if let Some((msg, is_warn)) = &self.banner_notice {
            let (bg, fg, icon) = if *is_warn {
                (sp.negative_soft, sp.negative, IconName::CircleAlert)
            } else {
                (sp.positive_soft, sp.positive, IconName::CircleCheck)
            };
            right_pane = right_pane.child(
                h_flex()
                    .id("app-notice")
                    .role(if *is_warn { Role::Alert } else { Role::Status })
                    .aria_label(msg.clone())
                    .w_full()
                    .flex_shrink_0()
                    .px(px(16.0))
                    .py(px(8.0))
                    .bg(bg)
                    .border_b(px(0.5))
                    .border_color(sp.border_subtle)
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.0))
                            .child(Icon::new(icon).size(px(14.0)).text_color(fg))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(sp.text_primary)
                                    .child(msg.clone()),
                            ),
                    )
                    .child(icon_button(
                        "banner-close-btn",
                        sp,
                        s.t("关闭提示", "Dismiss Notice"),
                        false,
                        true,
                        24.0,
                        Icon::new(IconName::X)
                            .size(px(13.0))
                            .text_color(sp.text_secondary),
                        cx.listener(|this, _, _, cx| {
                            this.banner_notice = None;
                            cx.notify();
                        }),
                    )),
            );
        }

        let body = match self.active_tab {
            ActiveTab::Home => self
                .render_home_tab(s, sp, content_w, content_h, cx)
                .into_any_element(),
            ActiveTab::Soundpad => div()
                .id("soundpad-scroll-body")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .w_full()
                        .px(px(24.0))
                        .py(px(20.0))
                        .child(self.render_soundpad_tab(s, sp, content_w - 48.0, cx)),
                )
                .into_any_element(),
            ActiveTab::Settings => div()
                .id("settings-scroll-body")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .w_full()
                        .px(px(24.0))
                        .py(px(20.0))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w_full()
                                .max_w(px(920.0))
                                .child(self.render_settings_tab(s, sp, content_w - 48.0, cx)),
                        ),
                )
                .into_any_element(),
        };

        right_pane = right_pane
            .child(body)
            .child(self.render_telemetry_bar(s, sp, content_w, cx));

        let mut root = h_flex()
            .relative()
            .size_full()
            .font_family(cx.theme().font_family.clone())
            .bg(sp.layer_1)
            .text_color(sp.text_primary)
            .child(self.render_sidebar(s, sp, sidebar_collapsed, cx))
            .child(right_pane);

        if self.show_close_dialog {
            root = root.child(self.render_close_dialog(s, sp, cx));
        } else if self.show_setup_wizard {
            root = root.child(self.render_setup_wizard_dialog(s, sp, cx));
        }

        root
    }
}

impl EasyRvcApp {
    fn render_setup_wizard_dialog(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let vb_ok = self.audio_env.has_vbcable();
        let rt_ok = self.runtime_ready;
        let busy = self.runtime_setup.phase.is_busy();
        let all_ready = vb_ok && rt_ok;
        let backdrop = if sp.is_dark {
            rgba(0x000000B8)
        } else {
            rgba(0x0000005E)
        };

        let mut backend_row = div().flex().flex_wrap().gap(px(6.0));
        for (i, backend) in self.gpu_plan.backend_choices().iter().copied().enumerate() {
            let active = self.selected_runtime_backend == backend;
            let label = if s.is_zh() {
                backend.short_label()
            } else {
                backend.short_label_en()
            };
            backend_row = backend_row.child(action_button(
                ("wizard-backend", i),
                sp,
                if active {
                    ActionTone::Selected
                } else {
                    ActionTone::Soft
                },
                None,
                label,
                true,
                cx.listener(move |this, _, _, cx| {
                    if !this.runtime_setup.phase.is_busy() {
                        this.selected_runtime_backend = backend;
                        cx.notify();
                    }
                }),
            ));
        }

        let gpu_hint = if let Some(gfx) = self.gpu_plan.rocm_gfx {
            if s.is_zh() {
                format!(
                    "已识别显卡：{}（推荐原生 ROCm 7 · {gfx}）",
                    self.gpu_plan.primary_gpu
                )
            } else {
                format!(
                    "Detected GPU: {} (Recommended: Native ROCm 7 · {gfx})",
                    self.gpu_plan.primary_gpu
                )
            }
        } else if self.gpu_plan.is_legacy_amd {
            if s.is_zh() {
                format!(
                    "已识别老款 A 卡：{}（自动配置支持 CPU 模式）",
                    self.gpu_plan.primary_gpu
                )
            } else {
                format!(
                    "Detected legacy AMD GPU: {} (automatic setup supports CPU mode)",
                    self.gpu_plan.primary_gpu
                )
            }
        } else if s.is_zh() {
            format!(
                "已识别显卡：{}（推荐 {}）",
                self.gpu_plan.primary_gpu,
                self.gpu_plan.recommended.short_label()
            )
        } else {
            format!(
                "Detected GPU: {} (Recommended: {})",
                self.gpu_plan.primary_gpu,
                self.gpu_plan.recommended.short_label_en()
            )
        };

        div()
            .absolute()
            .inset_0()
            .bg(backdrop)
            .flex()
            .items_center()
            .justify_center()
            .p(px(20.0))
            .child(
                v_flex()
                    .w(px(580.0))
                    .max_w_full()
                    .max_h_full()
                    .id("runtime-setup-scroll")
                    .overflow_y_scrollbar()
                    .p(px(24.0))
                    .rounded(px(14.0))
                    .bg(sp.layer_2)
                    .border(px(0.5))
                    .border_color(sp.border_subtle)
                    .shadow_lg()
                    .gap(px(16.0))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .size(px(36.0))
                                            .rounded(px(10.0))
                                            .bg(sp.accent)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::Sparkles)
                                                    .size(px(18.0))
                                                    .text_color(sp.on_accent),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(17.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(sp.text_primary)
                                                    .child(s.t(
                                                        "欢迎使用 Easy-RVC · 首次环境检测",
                                                        "Welcome to Easy-RVC · First-Run Setup",
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(sp.text_muted)
                                                    .child(s.t(
                                                        "自动检测虚拟声卡与显卡推理环境，无需手动安装 Python 或命令行操作",
                                                        "Auto-configures virtual audio driver and GPU runtime with zero CLI setup",
                                                    )),
                                            ),
                                    ),
                            )
                            .children((!busy).then(|| {
                                icon_button(
                                    "wizard-close-x",
                                    sp,
                                    s.t("关闭向导", "Close Setup"),
                                    false,
                                    true,
                                    28.0,
                                    Icon::new(IconName::X)
                                        .size(px(14.0))
                                        .text_color(sp.text_secondary),
                                    cx.listener(|this, _, _, cx| {
                                        this.show_setup_wizard = false;
                                        cx.notify();
                                    }),
                                )
                            })),
                    )
                    // Step 1: VB-CABLE Virtual Audio Driver
                    .child(
                        v_flex()
                            .w_full()
                            .p(px(14.0))
                            .rounded(px(10.0))
                            .bg(sp.layer_1)
                            .border(px(0.5))
                            .border_color(if vb_ok {
                                sp.positive
                            } else {
                                sp.border_subtle
                            })
                            .gap(px(10.0))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.0))
                                    .child(
                                        v_flex()
                                            .gap(px(4.0))
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(14.0))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(sp.text_primary)
                                                            .child(s.t(
                                                                "1. 虚拟麦克风驱动（VB-CABLE）",
                                                                "1. Virtual Microphone Driver (VB-CABLE)",
                                                            )),
                                                    )
                                                    .child(status_badge(
                                                        sp,
                                                        if vb_ok {
                                                            StatusTone::Positive
                                                        } else {
                                                            StatusTone::Notice
                                                        },
                                                        true,
                                                        if vb_ok {
                                                            s.t("已就绪", "Ready")
                                                        } else {
                                                            s.t("未安装", "Missing")
                                                        },
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(sp.text_muted)
                                                    .child(if vb_ok {
                                                        s.t(
                                                            "已检测到虚拟声卡，可一键接管系统麦克风",
                                                            "Virtual cable detected and ready for routing",
                                                        )
                                                    } else {
                                                        s.t(
                                                            "用于把变声后的声音发送给游戏、语音软件和直播工具",
                                                            "Routes transformed voice to games, Discord, and chat apps",
                                                        )
                                                    }),
                                            ),
                                    )
                                    .children((!vb_ok).then(|| {
                                        h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(action_button(
                                                "wizard-refresh-vb",
                                                sp,
                                                ActionTone::Soft,
                                                Some(IconName::RefreshCw),
                                                s.t("刷新", "Check"),
                                                true,
                                                cx.listener(|this, _, _, cx| {
                                                    this.recheck_vbcable(cx);
                                                }),
                                            ))
                                            .child(pill_button(
                                                "wizard-install-vb",
                                                sp,
                                                PillTone::Accent,
                                                Some(IconName::Download),
                                                if self.vbcable_installing { s.t("安装中…", "Installing…") } else { s.t("安装驱动", "Install Driver") },
                                                false,
                                                cx.listener(|this, _, _, cx| {
                                                    this.trigger_vbcable_install(cx);
                                                }),
                                            ))
                                    })),
                            ),
                    )
                    .children(self.vbcable_installing.then(|| {
                        div().text_size(px(12.0)).text_color(sp.text_secondary)
                            .child(s.t(
                                "正在下载官方驱动包，请留意 Windows 管理员权限提示。",
                                "Downloading the official driver. Watch for the Windows administrator prompt.",
                            ))
                    }))
                    .children(self.vbcable_install_notice.as_ref().map(|(message, is_error)| {
                        div().text_size(px(12.0))
                            .text_color(if *is_error { sp.negative } else { sp.text_secondary })
                            .child(message.clone())
                    }))
                    // Step 2: AI Inference Runtime
                    .child(
                        v_flex()
                            .w_full()
                            .p(px(14.0))
                            .rounded(px(10.0))
                            .bg(sp.layer_1)
                            .border(px(0.5))
                            .border_color(if rt_ok {
                                sp.positive
                            } else {
                                sp.border_subtle
                            })
                            .gap(px(10.0))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .text_size(px(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(sp.text_primary)
                                                    .child(s.t(
                                                        "2. AI 变声推理引擎",
                                                        "2. AI Voice Inference Runtime",
                                                    )),
                                            )
                                            .child(status_badge(
                                                sp,
                                                if rt_ok {
                                                    StatusTone::Positive
                                                } else if busy {
                                                    StatusTone::Accent
                                                } else {
                                                    StatusTone::Notice
                                                },
                                                true,
                                                if rt_ok {
                                                    s.t("已就绪", "Ready")
                                                } else if busy {
                                                    s.t("配置中", "Installing")
                                                } else {
                                                    s.t("待配置", "Not Installed")
                                                },
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_secondary)
                                    .child(gpu_hint),
                            )
                            .children((!rt_ok || busy).then(|| backend_row))
                            .children((!rt_ok || busy).then(|| self.render_runtime_location(s, sp, cx)))
                            .child(self.render_runtime_activity(s, sp))
                            .children((busy || (!rt_ok && !self.runtime_probe_pending)).then(|| {
                                h_flex().w_full().justify_end().gap(px(8.0)).child(if busy {
                                    action_button(
                                        "wizard-cancel-rt",
                                        sp,
                                        ActionTone::Soft,
                                        None,
                                        s.t("取消安装", "Cancel"),
                                        false,
                                        cx.listener(|this, _, _, cx| {
                                            this.cancel_runtime_install(cx);
                                        }),
                                    )
                                } else {
                                    pill_button(
                                        "wizard-install-rt",
                                        sp,
                                        PillTone::Accent,
                                        Some(IconName::Download),
                                        s.t("一键自动配置推理环境", "Install Inference Runtime"),
                                        false,
                                        cx.listener(|this, _, _, cx| {
                                            this.start_runtime_install(cx);
                                        }),
                                    )
                                })
                            })),
                    )
                    // Footer actions
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .pt(px(2.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(sp.text_muted)
                                    .child(s.t(
                                        "随时可在「设置 → 推理运行环境」中重新切换显卡后端",
                                        "You can switch GPU backends anytime in Settings",
                                    )),
                            )
                            .child(if all_ready {
                                pill_button(
                                    "wizard-done-enter",
                                    sp,
                                    PillTone::Accent,
                                    Some(IconName::Check),
                                    s.t("进入主界面", "Start Using Easy-RVC"),
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.show_setup_wizard = false;
                                        cx.notify();
                                    }),
                                )
                            } else {
                                action_button(
                                    "wizard-skip-later",
                                    sp,
                                    ActionTone::Soft,
                                    None,
                                    if busy {
                                        s.t("后台继续安装", "Run in Background")
                                    } else {
                                        s.t("稍后配置", "Skip for Now")
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.show_setup_wizard = false;
                                        cx.notify();
                                    }),
                                )
                            }),
                    ),
            )
    }
}
