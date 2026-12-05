use crate::config::{AppConfig, CloseAction, F0Method, LatencyMode};
use crate::engine_bridge::{EngineBridge, EngineTelemetry, StartEngineParams};
use crate::gpu_monitor::{GpuMonitor, GpuStats};
use crate::i18n::{LanguageSetting, Strings};
use crate::scanner::{scan_models, scan_sounds, SoundClip, VoiceModel};
use crate::ui::hotkeys::{GlobalHotkeyListener, HotkeyAction};
use crate::ui::theme::{Palette, ThemeMode};
use crate::ui::tray::{TrayAction, TrayController};
use crate::win_audio::{
    AudioEnvironment, hide_window, inspect_audio_environment, launch_vbcable_installer,
    launch_vbcable_organizer, open_folder, open_url, set_default_audio_endpoint,
    set_vbcable_render_visible, show_window,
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

pub struct EasyRvcApp {
    pub config: AppConfig,
    pub active_tab: ActiveTab,
    pub models: Vec<VoiceModel>,
    pub sounds: Vec<SoundClip>,
    pub audio_env: AudioEnvironment,
    pub engine: Arc<EngineBridge>,
    pub telemetry: EngineTelemetry,
    pub gpu_monitor: GpuMonitor,
    pub gpu_stats: GpuStats,
    pub tray: TrayController,
    pub hotkeys: GlobalHotkeyListener,

    pub enabled: bool,
    pub hijacked_original_mic_id: Option<String>,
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
            audio_env,
            engine,
            telemetry: EngineTelemetry::default(),
            gpu_monitor,
            gpu_stats,
            tray,
            hotkeys,
            enabled: false,
            hijacked_original_mic_id: None,
            hwnd_raw,
            minimized_to_tray: false,
            show_close_dialog: false,
            close_dialog_remember: true,
            allow_real_close: false,
            banner_notice: None,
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

        if !self.minimized_to_tray {
            let snap = self.engine.snapshot();
            let g_snap = self.gpu_monitor.snapshot();

            let engine_changed = (snap.rms_db - self.telemetry.rms_db).abs() > 0.3
                || snap.gated != self.telemetry.gated
                || snap.running != self.telemetry.running
                || snap.rvc_ready != self.telemetry.rvc_ready
                || snap.sfx_playing != self.telemetry.sfx_playing
                || snap.status_message != self.telemetry.status_message
                || snap.last_error != self.telemetry.last_error
                || (snap.latency_ms - self.telemetry.latency_ms).abs() > 0.5
                || (snap.model_vram_mb - self.telemetry.model_vram_mb).abs() > 1.0;

            let gpu_changed = (g_snap.gpu_util_pct - self.gpu_stats.gpu_util_pct).abs() > 0.5
                || (g_snap.vram_pct - self.gpu_stats.vram_pct).abs() > 0.1
                || g_snap.gpu_name != self.gpu_stats.gpu_name;

            // Surface engine runtime errors & model-ready transition into the top banner
            if snap.last_error.is_some() && snap.last_error != self.telemetry.last_error {
                if let Some(err) = snap.last_error.clone() {
                    self.banner_notice = Some((err, true));
                }
            } else if snap.rvc_ready && !self.telemetry.rvc_ready && self.enabled {
                let s = self.strings();
                self.banner_notice = Some((
                    s.t(
                        "变声模型已加载就绪，现在说话即可生效！",
                        "Voice model ready! Start speaking now.",
                    )
                    .into(),
                    false,
                ));
            }

            self.telemetry = snap;
            self.gpu_stats = g_snap;

            if engine_changed || gpu_changed {
                cx.notify();
            }
        }
    }

    fn handle_window_close_request(&mut self, cx: &mut Context<Self>) -> bool {
        if self.allow_real_close {
            self.cleanup_audio_and_restore_mic();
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
        self.cleanup_audio_and_restore_mic();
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
                "已恢复推荐默认配置（FCPE · 均衡延迟 · 50% 相似度）。",
                "Restored recommended defaults (FCPE · Balanced · 50% similarity).",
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
            self.cleanup_audio_and_restore_mic();
            self.enabled = false;
            self.banner_notice = Some((
                s.t(
                    "已关闭变声，麦克风已恢复原状。",
                    "Stopped. Your original microphone is restored.",
                )
                .into(),
                false,
            ));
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
        // Wake up the hidden internal VB-CABLE output channel right before opening the WASAPI stream.
        let _ = set_vbcable_render_visible(true);
        self.audio_env = inspect_audio_environment();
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

        let Some(physical_mic) = chosen_mic else {
            self.banner_notice = Some((
                s.t("未找到可用的麦克风，请检查设备连接。", "No microphone found.").into(),
                true,
            ));
            cx.notify();
            return;
        };

        let monitor_dev = self
            .audio_env
            .default_physical_speaker()
            .map(|d| d.name.clone());

        if self.hijacked_original_mic_id.is_none() {
            self.hijacked_original_mic_id = Some(physical_mic.id.clone());
            self.config.saved_original_mic_id = Some(physical_mic.id.clone());
            self.config.save();
        }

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

        let params = StartEngineParams {
            model_path,
            index_path,
            input_device: Some(physical_mic.name.clone()),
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

        if let Err(err) = self.engine.start_stream(params) {
            self.banner_notice = Some((err, true));
            self.restore_default_mic();
            cx.notify();
            return;
        }

        if let Err(err) = set_default_audio_endpoint(&vb_capture.id) {
            self.banner_notice = Some((
                if s.is_zh() {
                    format!("变声已开启，但自动切默认麦失败: {err}")
                } else {
                    format!("Audio started, but switching default mic failed: {err}")
                },
                true,
            ));
        } else {
            self.banner_notice = Some((
                if enable_rvc && self.selected_model().is_some() {
                    if s.is_zh() {
                        format!(
                            "已接管麦克风（{}），正在加载 GPU 变声模型（首次约 15 秒，请稍候）...",
                            physical_mic.name
                        )
                    } else {
                        format!(
                            "Mic captured ({}). Loading GPU voice model (~15s first time)...",
                            physical_mic.name
                        )
                    }
                } else if s.is_zh() {
                    format!("音频通道已就绪：{} → 虚拟麦", physical_mic.name)
                } else {
                    format!("Audio live: {} → Virtual Mic", physical_mic.name)
                },
                false,
            ));
        }

        self.enabled = enable_rvc;
        cx.notify();
    }

    pub fn play_soundpad_clip(&mut self, path: &str, cx: &mut Context<Self>) {
        let s = self.strings();
        if !self.telemetry.running && !self.enabled {
            self.start_voice_pipeline(false, cx);
        }
        if let Err(err) = self.engine.play_sfx(path) {
            self.banner_notice = Some((
                if s.is_zh() {
                    format!("播放失败: {err}")
                } else {
                    format!("Playback error: {err}")
                },
                true,
            ));
        }
        cx.notify();
    }

    pub fn stop_soundpad(&mut self, cx: &mut Context<Self>) {
        self.engine.stop_sfx();
        cx.notify();
    }

    fn restore_default_mic(&mut self) {
        if let Some(orig_id) = self.hijacked_original_mic_id.take() {
            let _ = set_default_audio_endpoint(&orig_id);
        }
        if self.config.saved_original_mic_id.is_some() {
            self.config.saved_original_mic_id = None;
            self.config.save();
        }
    }

    pub fn cleanup_audio_and_restore_mic(&mut self) {
        self.engine.stop_stream();
        std::thread::sleep(std::time::Duration::from_millis(120));
        self.restore_default_mic();
        let _ = set_vbcable_render_visible(false);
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
            .border_r_1()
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
                    // Strong wordmark masthead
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
                                    .bg(if self.enabled { p.success } else { p.accent })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(13.0))
                                    .text_color(p.accent_fg)
                                    .child("R"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .text_color(p.text_primary)
                                            .child("Easy-RVC"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(if self.enabled {
                                                p.success
                                            } else {
                                                p.text_muted
                                            })
                                            .child(if self.enabled {
                                                s.t("变声中", "Active")
                                            } else {
                                                s.t("未开启", "Standby")
                                            }),
                                    ),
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
                                    .border_1()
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
                                            } else if tab == ActiveTab::Home && self.enabled {
                                                p.success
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
                    .border_t_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .id("sidebar-theme-toggle")
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .bg(p.bg_card)
                            .border_1()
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

    /// Reference-inspired bottom hardware telemetry bar:
    /// `✦ Model / GPU  ·  FCPE · 280ms        (◎ 显存 14.2% · 2.3/16G)   ⏱ 16.0 ms   ⚡ GPU 22%`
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
        let engine_spec = format!("{} · {}", self.config.f0_method.short_label(), latency_tag);

        let model_vram_text = if self.enabled && !self.telemetry.rvc_ready {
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
                    "总显存 {:.0}% · {:.1}/{:.0}G",
                    self.gpu_stats.vram_pct,
                    self.gpu_stats.vram_used_gb,
                    self.gpu_stats.vram_total_gb
                )
            } else {
                format!(
                    "Total {:.0}% · {:.1}/{:.0}G",
                    self.gpu_stats.vram_pct,
                    self.gpu_stats.vram_used_gb,
                    self.gpu_stats.vram_total_gb
                )
            }
        } else {
            s.t("总显存 --", "Total --").into()
        };

        let infer_text = if self.enabled && !self.telemetry.rvc_ready {
            s.t("加载模型中...", "Loading...").into()
        } else if self.telemetry.running && self.telemetry.latency_ms > 0.0 {
            format!("{:.1} ms", self.telemetry.latency_ms)
        } else if self.enabled && self.telemetry.rvc_ready {
            s.t("就绪", "Ready").into()
        } else {
            s.t("待机", "Idle").into()
        };

        let gpu_text = format!("GPU {:.0}%", self.gpu_stats.gpu_util_pct);
        let model_vram_active = self.telemetry.model_vram_mb > 0.5;

        div()
            .px(px(16.0))
            .py(px(9.0))
            .bg(p.bg_card)
            .border_t_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .overflow_hidden()
            // Left: star glyph + active model + engine summary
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
                            .text_size(px(13.0))
                            .text_color(if self.enabled { p.success } else { p.accent })
                            .child("✦"),
                    )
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
                            .border_1()
                            .border_color(if model_vram_active { p.accent } else { p.border })
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(12.0))
                            .text_color(if model_vram_active {
                                if p.is_dark { p.text_primary } else { p.accent }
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
                            .text_color(p.amber)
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
                            .text_color(p.success)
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
                    .border_1()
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
                                    .border_1()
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
                                    .text_color(p.danger)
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
                    .border_b_1()
                    .border_color(if *is_warn { p.danger } else { p.success })
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(12.0))
                    .text_color(if p.is_dark {
                        p.text_primary
                    } else if *is_warn {
                        p.danger
                    } else {
                        p.success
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
