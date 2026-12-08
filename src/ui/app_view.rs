use crate::app_audio::AudioApp;
pub use crate::config::SoundpadOutput;
use crate::config::{AppConfig, CloseAction};
use crate::engine_bridge::{EngineBridge, EngineTelemetry, ModelLoadState, StopOutcome};
use crate::gpu_monitor::{GpuMonitor, GpuStats};
use crate::i18n::Strings;
use crate::local_audio::{LocalMicTester, LocalSfxPlayer, LocalSfxSnapshot, MicTestSnapshot};
use crate::runtime_setup::{
    available_gib, detect_gpu_plan, preferred_runtime_root, DetectedGpuPlan, RuntimeBackend,
    RuntimeManager, RuntimeSetupSnapshot, SetupPhase,
};
use crate::scanner::{SoundClip, VoiceModel, scan_models, scan_sounds};
use crate::ui::hotkeys::{GlobalHotkeyListener, HotkeyAction};
use crate::ui::spectrum::{
    ActionTone, STATUS_BAR_HEIGHT, Spectrum, action_button, icon_button,
};
pub(super) use crate::ui::state::{
    PendingAudioStart, SoundpadSource, can_hide_vbcable_now, detect_active_settings_section,
    has_unhandled_error, model_load_label, should_handle_sfx_finish,
};
pub use crate::ui::state::{ActiveTab, BannerAction, BannerNotice, SettingsSection};
use crate::ui::theme;
use crate::ui::tray::{TrayAction, TrayController};
use crate::win_audio::{
    AudioEnvironment, apply_recording_route, capture_recording_route, inspect_audio_environment,
    set_vbcable_render_visible, show_window,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme, Icon, h_flex, v_flex};
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, ScrollHandle, StatefulInteractiveElement, Subscription, Styled,
    Window, div, px,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct EasyRvcApp {
    pub config: AppConfig,
    pub active_tab: ActiveTab,
    pub models: Vec<VoiceModel>,
    pub sounds: Vec<SoundClip>,
    pub soundpad_apps: Option<Vec<AudioApp>>,
    pub soundpad_app: Option<AudioApp>,
    pub soundpad_output: SoundpadOutput,
    pub soundpad_app_output: Option<SoundpadOutput>,
    pub(super) standalone_soundpad_mic: bool,
    pub(super) next_app_output_check: Instant,
    pub(super) direct_app_check_in_flight: bool,
    pub(super) app_audio_generation: u64,
    handled_sfx_finish_id: u64,
    handled_error_seq: u64,
    pub(super) pending_hide_vbcable_stop_id: Option<u64>,
    pub audio_env: AudioEnvironment,
    pub engine: Arc<EngineBridge>,
    pub telemetry: EngineTelemetry,
    pub local_sfx: LocalSfxPlayer,
    pub local_sfx_snap: LocalSfxSnapshot,
    handled_local_sfx_error_seq: u64,
    pub mic_tester: LocalMicTester,
    pub mic_test_snap: MicTestSnapshot,
    pub gpu_monitor: GpuMonitor,
    pub gpu_stats: GpuStats,
    pub gpu_plan: DetectedGpuPlan,
    pub selected_runtime_backend: Option<RuntimeBackend>,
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
    pub show_palette_popover: bool,
    pub show_driver_maintenance: bool,
    pub show_engine_logs_dialog: bool,
    pub active_settings_section: SettingsSection,
    pub settings_scroll: ScrollHandle,
    last_settings_scroll_y: f32,
    pub(super) settings_scroll_lock_until: Option<Instant>,
    pub tray: TrayController,
    pub hotkeys: GlobalHotkeyListener,

    pub enabled: bool,
    pub mic_route_active: bool,
    pub(super) pending_audio_start: Option<PendingAudioStart>,
    pub(super) pending_soundpad_cleanup: Option<Instant>,
    pub(super) folder_picker_open: bool,
    pub hwnd_raw: isize,
    pub minimized_to_tray: bool,
    pub show_close_dialog: bool,
    pub close_dialog_remember: bool,
    pub(super) close_dialog_focus: FocusHandle,
    pub(super) setup_wizard_focus: FocusHandle,
    pub(super) engine_logs_focus: FocusHandle,
    pub(super) palette_popover_focus: FocusHandle,
    pub(super) close_return_focus: Option<FocusHandle>,
    pub(super) overlay_return_focus: Option<FocusHandle>,
    pub allow_real_close: bool,
    pub banner_notice: Option<BannerNotice>,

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

        theme::apply_theme(config.theme_mode, config.color_scheme, Some(window), cx);

        let audio_env = inspect_audio_environment();
        if audio_env.has_vbcable() {
            let _ = set_vbcable_render_visible(false);
        }
        let engine = Arc::new(EngineBridge::new());
        let local_sfx = LocalSfxPlayer::new(config.sfx_volume);
        let mic_tester = LocalMicTester::new();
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
            local_sfx,
            local_sfx_snap: LocalSfxSnapshot::default(),
            handled_local_sfx_error_seq: 0,
            mic_tester,
            mic_test_snap: MicTestSnapshot::default(),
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
            show_palette_popover: false,
            show_driver_maintenance: false,
            show_engine_logs_dialog: false,
            active_settings_section: SettingsSection::Folders,
            settings_scroll: ScrollHandle::new(),
            last_settings_scroll_y: 0.0,
            settings_scroll_lock_until: None,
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
            setup_wizard_focus: {
                let handle = cx.focus_handle();
                if show_setup_wizard {
                    handle.focus(window, cx);
                }
                handle
            },
            engine_logs_focus: cx.focus_handle(),
            palette_popover_focus: cx.focus_handle(),
            close_return_focus: None,
            overlay_return_focus: None,
            allow_real_close: false,
            banner_notice: recovery_error.map(BannerNotice::error),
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

    pub(super) fn bump_app_audio_generation(&mut self) {
        self.app_audio_generation = self.app_audio_generation.wrapping_add(1);
    }

    fn record_tick_error(&mut self, error: String, has_tick_error: &mut bool) {
        if *has_tick_error {
            if let Some(existing) = &mut self.banner_notice {
                if existing.is_error {
                    if !existing.message.contains(&error) {
                        existing.message.push('。');
                        existing.message.push_str(&error);
                    }
                    return;
                }
            }
        }
        self.banner_notice = Some(BannerNotice::error(error));
        *has_tick_error = true;
    }

    pub(super) fn finish_hide_vbcable_after_stop(
        &mut self,
        stop_req_id: u64,
        outcome: StopOutcome,
    ) {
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
                self.banner_notice = Some(BannerNotice::info(label));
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
            let local_sfx_snap = self.local_sfx.snapshot();
            let mic_test_snap = self.mic_tester.snapshot();

            let local_sfx_changed = local_sfx_snap.playing != self.local_sfx_snap.playing
                || local_sfx_snap.path != self.local_sfx_snap.path
                || local_sfx_snap.error_seq != self.local_sfx_snap.error_seq;
            if local_sfx_snap.error_seq != self.handled_local_sfx_error_seq {
                self.handled_local_sfx_error_seq = local_sfx_snap.error_seq;
                if let Some(err) = &local_sfx_snap.last_error {
                    self.banner_notice = Some(BannerNotice::error(err.clone()));
                }
            }
            let mic_test_changed = mic_test_snap.active != self.mic_test_snap.active
                || (mic_test_snap.rms_db - self.mic_test_snap.rms_db).abs() > 0.3
                || mic_test_snap.error != self.mic_test_snap.error;

            let engine_changed = (snap.rms_db - self.telemetry.rms_db).abs() > 0.3
                || snap.gated != self.telemetry.gated
                || snap.running != self.telemetry.running
                || snap.input_device != self.telemetry.input_device
                || snap.monitor_device != self.telemetry.monitor_device
                || model_changed
                || snap.model_load.is_loading()
                || audio_route_changed
                || snap.sfx_playing != self.telemetry.sfx_playing
                || snap.status != self.telemetry.status
                || snap.engine_crashed != self.telemetry.engine_crashed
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
                                self.banner_notice = Some(BannerNotice::error(error));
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
                        .is_some_and(|notice| notice.is_error)
                    {
                        self.banner_notice = Some(BannerNotice::info(s.t(
                            "推理环境已通过检查，现在可以开启实时变声。",
                            "The inference runtime passed verification and is ready.",
                        )));
                    }
                }
                self.runtime_setup = rt_snap;
            }

            self.gpu_stats = g_snap;
            self.local_sfx_snap = local_sfx_snap;
            self.mic_test_snap = mic_test_snap;

            if engine_changed
                || gpu_changed
                || rt_changed
                || local_sfx_changed
                || mic_test_changed
            {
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
            if !*has_tick_error && (model_failed || disconnected || telemetry.engine_crashed) {
                let s = self.strings();
                let msg = telemetry
                    .model_error
                    .clone()
                    .or_else(|| telemetry.last_error.clone())
                    .unwrap_or_else(|| {
                        s.t("音频引擎意外退出，请查看日志定位原因。", "Audio engine exited unexpectedly.")
                            .to_string()
                    });
                self.banner_notice =
                    Some(BannerNotice::error_with_action(msg, BannerAction::ShowEngineLogs));
                *has_tick_error = true;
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
                        .is_some_and(|notice| notice.is_error)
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

    pub(super) fn route_microphone(&mut self, cable_capture_id: String) -> Result<(), String> {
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

    pub(super) fn cancel_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_close_dialog = false;
        self.close_dialog_remember = false;
        if let Some(focus) = self.close_return_focus.take() {
            focus.focus(window, cx);
        } else {
            window.blur(cx);
        }
        cx.notify();
    }

    /// Synchronizes `active_settings_section` with the current viewport scroll position.
    /// Returns `true` when the highlighted anchor changed.
    pub(super) fn update_settings_scroll_spy(&mut self, from_wheel: bool) -> bool {
        let scroll_y: f32 = self.settings_scroll.offset().y.into();
        if from_wheel {
            self.settings_scroll_lock_until = None;
        } else {
            if let Some(until) = self.settings_scroll_lock_until {
                if Instant::now() < until {
                    self.last_settings_scroll_y = scroll_y;
                    return false;
                }
                self.settings_scroll_lock_until = None;
            }
            if (scroll_y - self.last_settings_scroll_y).abs() < 1.0 {
                return false;
            }
        }
        self.last_settings_scroll_y = scroll_y;

        let viewport_bounds = self.settings_scroll.bounds();
        // `bounds_for_item()` returns unscrolled content-space coordinates, so shift the
        // viewport origin by `-scroll_y` (where `scroll_y <= 0` when scrolled downward).
        let content_viewport_top = f32::from(viewport_bounds.origin.y) - scroll_y;
        let viewport_height: f32 = viewport_bounds.size.height.into();
        let max_y: f32 = self.settings_scroll.max_offset().y.into();
        let at_top = scroll_y >= -2.0;
        let at_bottom = max_y > 8.0 && scroll_y <= -(max_y - 8.0);

        let mut tops = Vec::with_capacity(SettingsSection::ALL.len());
        for section in SettingsSection::ALL {
            let Some(bounds) = self.settings_scroll.bounds_for_item(section.index()) else {
                return false;
            };
            tops.push(f32::from(bounds.origin.y));
        }

        let detected = detect_active_settings_section(
            content_viewport_top,
            viewport_height,
            &tops,
            at_top,
            at_bottom,
        );
        if detected != self.active_settings_section {
            self.active_settings_section = detected;
            true
        } else {
            false
        }
    }
}

impl Render for EasyRvcApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let sp = Spectrum::of(cx.theme().is_dark(), self.config.color_scheme);
        let viewport = window.viewport_size();
        let vw: f32 = viewport.width.into();
        let vh: f32 = viewport.height.into();

        let sidebar_collapsed = self.sidebar_collapsed.unwrap_or(vw < 1040.0);
        let sidebar_w = if sidebar_collapsed { 64.0 } else { 204.0 };
        let content_w = (vw - sidebar_w).max(320.0);
        let content_h = (vh - STATUS_BAR_HEIGHT).max(320.0);

        let mut right_pane = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(sp.layer_1);

        if let Some(notice) = &self.banner_notice {
            let (bg, fg, icon) = if notice.is_error {
                (sp.negative_soft, sp.negative, IconName::CircleAlert)
            } else {
                (sp.positive_soft, sp.positive, IconName::CircleCheck)
            };
            let action_btn = notice.action.map(|action| {
                let label = match action {
                    BannerAction::OpenSettings(SettingsSection::Runtime) => {
                        s.t("配置运行环境", "Set Up Runtime")
                    }
                    BannerAction::OpenSettings(SettingsSection::Microphone) => {
                        s.t("检查虚拟声卡", "Check Audio Setup")
                    }
                    BannerAction::OpenSettings(SettingsSection::Folders) => {
                        s.t("前往目录设置", "Open Folder Settings")
                    }
                    BannerAction::OpenSettings(_) => s.t("前往设置", "Open Settings"),
                    BannerAction::ShowEngineLogs => s.t("查看日志", "View Logs"),
                };
                action_button(
                    "banner-action-btn",
                    sp,
                    ActionTone::Selected,
                    Some(IconName::ArrowRight),
                    label,
                    true,
                    cx.listener(move |this, _, window, cx| match action {
                        BannerAction::OpenSettings(section) => {
                            this.open_settings_section(section, cx);
                        }
                        BannerAction::ShowEngineLogs => {
                            this.open_engine_logs(window, cx);
                        }
                    }),
                )
            });

            right_pane = right_pane.child(
                h_flex()
                    .id("app-notice")
                    .role(if notice.is_error { Role::Alert } else { Role::Status })
                    .aria_label(notice.message.clone())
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
                                    .child(notice.message.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(6.0))
                            .children(action_btn)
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
                    ),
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
            ActiveTab::Settings => {
                // Synchronize active anchor on the same paint frame when dragging the scrollbar thumb.
                let _ = self.update_settings_scroll_spy(false);
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.render_settings_anchor_bar(s, sp, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(
                                v_flex()
                                    .id("settings-scroll-body")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.settings_scroll)
                                    .on_scroll(cx.listener(|this, _, window, cx| {
                                        if this.update_settings_scroll_spy(true) {
                                            cx.notify();
                                        }
                                        // Re-check on the next paint frame right after GPUI applies the wheel delta.
                                        let entity = cx.entity().downgrade();
                                        window.on_next_frame(move |_, cx| {
                                            let _ = entity.update(cx, |this, cx| {
                                                if this.update_settings_scroll_spy(true) {
                                                    cx.notify();
                                                }
                                            });
                                        });
                                    }))
                                    .px(px(24.0))
                                    .pt(px(16.0))
                                    .pb(px(24.0))
                                    .items_center()
                                    .children(
                                        self.render_settings_sections(s, sp, content_w - 48.0, cx)
                                            .into_iter()
                                            .map(|section| {
                                                div().w_full().max_w(px(920.0)).child(section)
                                            }),
                                    ),
                            )
                            .vertical_scrollbar(&self.settings_scroll),
                    )
                    .into_any_element()
            }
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

        if self.show_palette_popover
            && !self.show_close_dialog
            && !self.show_setup_wizard
            && !self.show_engine_logs_dialog
        {
            root = root.child(self.render_palette_popover(s, sp, sidebar_w, cx));
        }

        if self.show_close_dialog {
            root = root.child(self.render_close_dialog(s, sp, cx));
        } else if self.show_engine_logs_dialog {
            root = root.child(self.render_engine_logs_dialog(s, sp, cx));
        } else if self.show_setup_wizard {
            root = root.child(self.render_setup_wizard_dialog(s, sp, cx));
        }

        root
    }
}
