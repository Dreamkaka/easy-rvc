use crate::config::{CloseAction, F0Method, LatencyMode};
use crate::engine_bridge::{EngineBridge, ModelLoadState};
use crate::i18n::LanguageSetting;
use crate::runtime_setup::{
    LocalRuntimeProbe, RuntimeBackend, RuntimeSetupSnapshot, activate_runtime, available_gib,
    inspect_local_python,
};
use crate::scanner::{VoiceModel, scan_models, scan_sounds};
use crate::ui::app_view::{
    ActiveTab, EasyRvcApp, SettingsSection, SoundpadOutput, SoundpadSource, model_load_label,
};
use crate::ui::state::{BannerAction, BannerNotice};
use crate::ui::theme::{self, ColorScheme, ThemeMode};
use crate::win_audio::{
    AudioEndpoint, hide_window, inspect_audio_environment, launch_vbcable_installer,
    launch_vbcable_organizer, open_folder, open_url, set_vbcable_render_visible,
};
use gpui_kit::{Context, Window};
use serde_json::json;
use std::path::Path;

impl EasyRvcApp {
    fn restore_overlay_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = self.overlay_return_focus.take() {
            focus.focus(window, cx);
        } else {
            window.blur(cx);
        }
    }

    pub(super) fn open_setup_wizard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_palette_popover = false;
        if !self.show_setup_wizard {
            self.overlay_return_focus = window.focused(cx);
            self.show_setup_wizard = true;
        }
        self.setup_wizard_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss_setup_wizard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_setup_wizard = false;
        self.restore_overlay_focus(window, cx);
        cx.notify();
    }

    pub(super) fn open_engine_logs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_palette_popover = false;
        if !self.show_engine_logs_dialog {
            self.overlay_return_focus = window.focused(cx);
            self.show_engine_logs_dialog = true;
        }
        self.engine_logs_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss_engine_logs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_engine_logs_dialog = false;
        self.restore_overlay_focus(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_palette_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_palette_popover {
            self.dismiss_palette_popover(window, cx);
        } else {
            self.overlay_return_focus = window.focused(cx);
            self.show_palette_popover = true;
            self.palette_popover_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub(super) fn dismiss_palette_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_palette_popover = false;
        self.restore_overlay_focus(window, cx);
        cx.notify();
    }

    pub fn minimize_to_tray(&mut self, cx: &mut Context<Self>) {
        self.show_close_dialog = false;
        self.close_return_focus = None;
        self.mic_tester.stop();
        self.mic_test_snap = self.mic_tester.snapshot();
        self.minimized_to_tray = true;
        hide_window(self.hwnd_raw);
        cx.notify();
    }

    pub fn perform_clean_exit(&mut self, cx: &mut Context<Self>) {
        self.show_close_dialog = false;
        self.allow_real_close = true;
        self.local_sfx.stop();
        self.mic_tester.stop();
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
        theme::apply_theme(
            self.config.theme_mode,
            self.config.color_scheme,
            Some(window),
            cx,
        );
        cx.notify();
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode, window: &mut Window, cx: &mut Context<Self>) {
        self.config.theme_mode = mode;
        self.config.save();
        theme::apply_theme(mode, self.config.color_scheme, Some(window), cx);
        cx.notify();
    }

    pub fn set_color_scheme(
        &mut self,
        scheme: ColorScheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.config.color_scheme == scheme {
            return;
        }
        self.config.color_scheme = scheme;
        self.config.save();
        theme::apply_theme(self.config.theme_mode, scheme, Some(window), cx);
        cx.notify();
    }

    pub fn effective_input_mic(&self) -> Option<&AudioEndpoint> {
        self.config
            .preferred_input_device
            .as_deref()
            .and_then(|name| {
                self.audio_env
                    .capture_devices
                    .iter()
                    .find(|d| d.name == name && !d.is_virtual_cable)
            })
            .or_else(|| self.audio_env.default_physical_mic())
    }

    pub fn select_input_microphone(&mut self, device: Option<String>, cx: &mut Context<Self>) {
        let s = self.strings();
        self.config.preferred_input_device = device;
        self.config.save();
        if self.enabled {
            self.banner_notice = Some(BannerNotice::info(s.t(
                "麦克风将在下次开启变声时切换。",
                "The new microphone will be used the next time you start voice changing.",
            )));
        } else {
            // Immediately sample the selected microphone so the user gets instant level feedback.
            self.mic_tester.stop();
            self.start_mic_test_inner(cx);
        }
        cx.notify();
    }

    pub fn toggle_mic_test(&mut self, cx: &mut Context<Self>) {
        if self.mic_tester.is_active() {
            self.mic_tester.stop();
            self.mic_test_snap = self.mic_tester.snapshot();
            cx.notify();
            return;
        }
        self.start_mic_test_inner(cx);
        cx.notify();
    }

    fn start_mic_test_inner(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        if self.enabled {
            self.banner_notice = Some(BannerNotice::info(s.t(
                "实时变声运行中，请先停止变声再进行本机麦克风测试。",
                "Stop voice changing before running the local microphone test.",
            )));
            cx.notify();
            return;
        }
        self.audio_env = inspect_audio_environment();
        let Some(mic) = self.effective_input_mic().cloned() else {
            self.banner_notice = Some(BannerNotice::error(s.t(
                "未检测到可用的物理麦克风，请检查设备连接。",
                "No physical microphone detected. Check your device connection.",
            )));
            return;
        };
        let speaker_id = self
            .audio_env
            .default_physical_speaker()
            .map(|d| d.id.clone());
        self.mic_tester.start(mic.id, speaker_id, true);
        self.mic_test_snap = self.mic_tester.snapshot();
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

    pub(super) fn set_pitch_internal(&mut self, pitch: i32, persist: bool, cx: &mut Context<Self>) {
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
                            start
                                .soundpad_source
                                .as_ref()
                                .and_then(|pb| match &pb.source {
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
            self.tray
                .set_model_status(model_load_label(self.telemetry.model_load, self.strings()));
            if let Err(error) = restored {
                if !keep_mic_app_route {
                    if self.soundpad_app.take().is_some() {
                        self.bump_app_audio_generation();
                    }
                    self.soundpad_app_output = None;
                }
                self.banner_notice = Some(BannerNotice::error(error));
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
            self.tray
                .set_model_status(model_load_label(self.telemetry.model_load, self.strings()));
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
                    .filter(|n| n.is_error)
                    .map(|n| n.message.clone());
                if let Err(restore_error) = self.cleanup_audio_and_restore_mic() {
                    let merged = match existing_err {
                        Some(err) if !err.contains(&restore_error) => {
                            format!("{err}。{restore_error}")
                        }
                        _ => restore_error,
                    };
                    self.banner_notice = Some(BannerNotice::error(merged));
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

    pub(super) fn set_index_rate_internal(
        &mut self,
        rate: f32,
        persist: bool,
        cx: &mut Context<Self>,
    ) {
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
        self.banner_notice = Some(BannerNotice::info(
            s.t("已恢复默认配置。", "Restored default settings."),
        ));
        cx.notify();
    }

    pub(super) fn set_threshold_db_internal(
        &mut self,
        db: f32,
        persist: bool,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn set_sfx_volume_internal(
        &mut self,
        vol: f32,
        persist: bool,
        cx: &mut Context<Self>,
    ) {
        let clamped = vol.clamp(0.0, 1.0);
        self.config.sfx_volume = clamped;
        self.local_sfx.set_volume(clamped);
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
        self.banner_notice = Some(if self.audio_env.has_vbcable() {
            BannerNotice::info(s.t(
                "虚拟声卡已就绪，回到首页点击开启即可使用。",
                "VB-CABLE is ready. Go to Voice Changer and click Start.",
            ))
        } else {
            BannerNotice::error_with_action(
                s.t(
                    "尚未检测到虚拟声卡，请先安装 VB-CABLE 驱动。",
                    "VB-CABLE not detected. Install the virtual audio driver first.",
                ),
                BannerAction::OpenSettings(SettingsSection::Microphone),
            )
        });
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
                self.tray
                    .set_model_status(model_load_label(self.telemetry.model_load, s));
                result.err()
            } else {
                self.engine.clear_model_failure();
                self.telemetry = self.engine.snapshot();
                self.tray
                    .set_model_status(model_load_label(self.telemetry.model_load, s));
                None
            };
            self.config.save();
            self.pitch_slider.update(cx, |slider, cx| {
                slider.set_value(0.0, window, cx);
            });
            self.banner_notice = Some(BannerNotice::error(restore_error.unwrap_or_else(|| {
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
                }
                .into()
            })));
            cx.notify();
            return;
        }
        if previous.is_none() && !self.models.is_empty() {
            let path = self.models[0].pth_path.to_string_lossy().into_owned();
            self.select_model(path, window, cx);
        }
        self.banner_notice = Some(if self.models.is_empty() {
            BannerNotice::error_with_action(
                s.t(
                    "这个文件夹里没有找到 .pth 模型，请选择存放模型的文件夹。",
                    "No .pth models were found in this folder. Choose the folder containing your models.",
                ),
                BannerAction::OpenSettings(SettingsSection::Folders),
            )
        } else {
            let message = if s.is_zh() {
                format!("已扫描到 {} 个声音模型", self.models.len())
            } else {
                format!("Found {} voice model(s)", self.models.len())
            };
            BannerNotice::info(message)
        });
        cx.notify();
    }

    pub(super) fn silent_rescan_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.strings();
        let previous = self.config.selected_model_path.clone();
        let scanned = scan_models(Path::new(&self.config.models_dir));
        let changed = scanned.len() != self.models.len()
            || scanned
                .iter()
                .zip(self.models.iter())
                .any(|(a, b)| a.pth_path != b.pth_path || a.index_path != b.index_path);
        if !changed {
            return;
        }
        self.models = scanned;
        let selection_removed = previous.is_some() && self.selected_model().is_none();
        if selection_removed {
            self.config.selected_model_path = None;
            self.selected_model_category = None;
            let was_enabled = self.enabled;
            let restore_error = if was_enabled {
                let result = self.cleanup_audio_and_restore_mic();
                self.enabled = false;
                self.telemetry = self.engine.snapshot();
                self.tray
                    .set_model_status(model_load_label(self.telemetry.model_load, s));
                result.err()
            } else {
                self.engine.clear_model_failure();
                self.telemetry = self.engine.snapshot();
                self.tray
                    .set_model_status(model_load_label(self.telemetry.model_load, s));
                None
            };
            self.config.save();
            self.pitch_slider.update(cx, |slider, cx| {
                slider.set_value(0.0, window, cx);
            });
            self.banner_notice = Some(BannerNotice::error(restore_error.unwrap_or_else(|| {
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
                }
                .into()
            })));
            cx.notify();
            return;
        }
        if previous.is_none() && !self.models.is_empty() {
            let path = self.models[0].pth_path.to_string_lossy().to_string();
            self.select_model(path, window, cx);
        }
        cx.notify();
    }

    pub(super) fn silent_rescan_sounds(&mut self, cx: &mut Context<Self>) {
        let scanned = scan_sounds(Path::new(&self.config.soundpad_dir));
        let changed = scanned.len() != self.sounds.len()
            || scanned
                .iter()
                .zip(self.sounds.iter())
                .any(|(a, b)| a.path != b.path);
        if !changed {
            return;
        }
        self.sounds = scanned;
        if self.config.sync_soundpad_hotkeys(&self.sounds) {
            self.config.save();
        }
        cx.notify();
    }

    pub fn rescan_sounds(&mut self, cx: &mut Context<Self>) {
        let s = self.strings();
        self.sounds = scan_sounds(Path::new(&self.config.soundpad_dir));
        if self.config.sync_soundpad_hotkeys(&self.sounds) {
            self.config.save();
        }
        self.banner_notice = Some(BannerNotice::info(if s.is_zh() {
            format!("已扫描到 {} 个本地音效", self.sounds.len())
        } else {
            format!("Found {} sound clip(s)", self.sounds.len())
        }));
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

    fn collect_runtime_probe_roots(&self) -> Vec<std::path::PathBuf> {
        let mut roots = vec![self.runtime_root.clone()];
        if let Some(parent) = Path::new(&self.config.models_dir).parent() {
            roots.push(parent.to_path_buf());
        }
        if let Some(parent) = Path::new(&self.config.soundpad_dir).parent() {
            roots.push(parent.to_path_buf());
        }
        roots
    }

    pub(super) fn probe_runtime(
        expected_backend: Option<RuntimeBackend>,
        extra_roots: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |weak_view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { EngineBridge::probe_runtime(expected_backend, &extra_roots) })
                .await;
            let _ = weak_view.update(cx, |this, cx| {
                this.runtime_probe_pending = false;
                match result {
                    Ok(LocalRuntimeProbe::Ready(runtime)) => {
                        if let Some(backend) = runtime
                            .backend
                            .filter(|backend| this.gpu_plan.backend_choices().contains(backend))
                        {
                            this.selected_runtime_backend = Some(backend);
                        }
                        this.engine.set_runtime(runtime);
                        this.runtime_ready = true;
                        this.reusable_local_torch = None;
                        this.runtime_probe_error = None;
                    }
                    Ok(LocalRuntimeProbe::ReusableTorch(candidate)) => {
                        if this.gpu_plan.backend_choices().contains(&candidate.backend) {
                            this.selected_runtime_backend = Some(candidate.backend);
                        }
                        this.reusable_local_torch = Some(candidate);
                        this.runtime_probe_error = None;
                    }
                    Ok(LocalRuntimeProbe::NotFound) => {
                        this.reusable_local_torch = None;
                    }
                    Err(error) => {
                        this.runtime_probe_error = Some(error);
                    }
                }
                if !this.runtime_ready && this.audio_env.has_vbcable() {
                    this.show_setup_wizard = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reprobe_runtime(&mut self, cx: &mut Context<Self>) {
        if self.runtime_probe_pending || self.runtime_setup.phase.is_busy() {
            return;
        }
        self.runtime_probe_pending = true;
        self.runtime_probe_error = None;
        cx.notify();
        let expected = self.selected_runtime_backend.or(self.gpu_plan.recommended);
        let roots = self.collect_runtime_probe_roots();
        Self::probe_runtime(expected, roots, cx);
    }

    pub fn pick_existing_python(&mut self, cx: &mut Context<Self>) {
        if self.folder_picker_open || self.runtime_setup.phase.is_busy() {
            return;
        }
        self.folder_picker_open = true;
        let title = self
            .strings()
            .t(
                "选择本机已有 Python (python.exe)",
                "Select Existing Local Python (python.exe)",
            )
            .to_string();
        let expected_backend = self.selected_runtime_backend.or(self.gpu_plan.recommended);
        let server = EngineBridge::resolve_server_script();
        cx.spawn(async move |weak_view, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    std::thread::spawn(move || {
                        rfd::FileDialog::new()
                            .set_title(title)
                            .add_filter("Python", &["exe"])
                            .pick_file()
                    })
                    .join()
                    .ok()
                    .flatten()
                })
                .await;

            let Some(python_path) = picked else {
                let _ = weak_view.update(cx, |this, cx| {
                    this.folder_picker_open = false;
                    cx.notify();
                });
                return;
            };

            let _ = weak_view.update(cx, |this, cx| {
                this.folder_picker_open = false;
                this.runtime_probe_pending = true;
                this.runtime_probe_error = None;
                cx.notify();
            });

            let inspect_res = cx
                .background_executor()
                .spawn(async move { inspect_local_python(&python_path, &server, expected_backend) })
                .await;

            let _ = weak_view.update(cx, |this, cx| {
                this.runtime_probe_pending = false;
                let s = this.strings();
                match inspect_res {
                    Ok(LocalRuntimeProbe::Ready(runtime)) => {
                        let _ = activate_runtime(&runtime);
                        if let Some(backend) = runtime
                            .backend
                            .filter(|b| this.gpu_plan.backend_choices().contains(b))
                        {
                            this.selected_runtime_backend = Some(backend);
                        }
                        this.engine.set_runtime(runtime);
                        this.runtime_ready = true;
                        this.reusable_local_torch = None;
                        this.runtime_probe_error = None;
                        this.banner_notice = Some(BannerNotice::info(s.t(
                            "已直接复用本机 Python 推理环境，无需下载任何依赖！",
                            "Reused your existing local Python runtime directly with zero downloads.",
                        )));
                    }
                    Ok(LocalRuntimeProbe::ReusableTorch(candidate)) => {
                        if this.gpu_plan.backend_choices().contains(&candidate.backend) {
                            this.selected_runtime_backend = Some(candidate.backend);
                        }
                        this.reusable_local_torch = Some(candidate.clone());
                        this.runtime_probe_error = None;
                        this.runtime_manager.start_reuse_install(
                            candidate,
                            this.runtime_root.clone(),
                            EngineBridge::resolve_server_script(),
                        );
                        this.runtime_setup = this.runtime_manager.snapshot();
                    }
                    Ok(LocalRuntimeProbe::NotFound) => {
                        this.runtime_probe_error = Some(
                            s.t(
                                "所选 Python 未包含可用的 GPU 加速版 PyTorch。",
                                "The selected Python does not contain a working GPU-accelerated PyTorch.",
                            )
                            .into(),
                        );
                    }
                    Err(err) => {
                        this.runtime_probe_error = Some(err);
                    }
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
        let title = self
            .strings()
            .t("选择推理环境的存储位置", "Choose where to store the runtime");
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
            let result = cx
                .background_executor()
                .spawn(async { launch_vbcable_installer() })
                .await;
            let _ = weak_view.update(cx, |this, cx| {
                this.vbcable_installing = false;
                this.audio_env = inspect_audio_environment();
                let s = this.strings();
                let notice = match result {
                    Ok(()) if this.audio_env.has_vbcable() => (
                        s.t(
                            "已检测到 VB-CABLE。若驱动安装程序提示重启，请先重启 Windows。",
                            "VB-CABLE detected. Restart Windows if the driver installer requested it.",
                        )
                        .into(),
                        false,
                    ),
                    Ok(()) => (
                        s.t(
                            "请按驱动安装程序提示重启 Windows，重新打开 Easy-RVC 会自动检测。",
                            "Follow the driver installer's restart prompt. Easy-RVC checks again on launch.",
                        )
                        .into(),
                        false,
                    ),
                    Err(error) => (
                        format!(
                            "{} {error}",
                            s.t("VB-CABLE 安装未完成。", "VB-CABLE setup did not finish.")
                        ),
                        true,
                    ),
                };
                this.vbcable_install_notice = Some(notice.clone());
                this.banner_notice = Some(if notice.1 {
                    BannerNotice::error(notice.0)
                } else {
                    BannerNotice::info(notice.0)
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_vbcable_organize(&mut self, cx: &mut Context<Self>) {
        match launch_vbcable_organizer() {
            Ok(msg) => {
                self.audio_env = inspect_audio_environment();
                self.banner_notice = Some(BannerNotice::info(msg));
            }
            Err(err) => self.banner_notice = Some(BannerNotice::error(err)),
        }
        cx.notify();
    }

    pub fn start_runtime_install(&mut self, cx: &mut Context<Self>) {
        if self.runtime_setup.phase.is_busy() || self.runtime_probe_pending {
            return;
        }
        // Prefer reusing an already-installed local NVIDIA CUDA / AMD ROCm PyTorch environment
        // instead of forcing a fresh 10-14 GiB GPU wheel download.
        if let Some(candidate) = self.reusable_local_torch.clone() {
            if self.selected_runtime_backend.is_none()
                || self.selected_runtime_backend == Some(candidate.backend)
            {
                self.runtime_probe_error = None;
                self.runtime_manager.start_reuse_install(
                    candidate,
                    self.runtime_root.clone(),
                    EngineBridge::resolve_server_script(),
                );
                self.runtime_setup = self.runtime_manager.snapshot();
                cx.notify();
                return;
            }
        }
        self.start_fresh_runtime_install(cx);
    }

    pub fn start_fresh_runtime_install(&mut self, cx: &mut Context<Self>) {
        if self.runtime_setup.phase.is_busy() || self.runtime_probe_pending {
            return;
        }
        let Some(backend) = self.selected_runtime_backend else {
            let s = self.strings();
            self.banner_notice = Some(BannerNotice::error(s.t(
                "未检测到受支持的 NVIDIA / AMD 独立显卡，无法安装 GPU 推理环境。",
                "No supported NVIDIA or AMD discrete GPU detected for GPU runtime installation.",
            )));
            cx.notify();
            return;
        };
        self.runtime_probe_error = None;
        self.runtime_manager.start_install(
            backend,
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

    pub fn open_tab(&mut self, tab: ActiveTab, window: &mut Window, cx: &mut Context<Self>) {
        self.show_palette_popover = false;
        let switched = self.active_tab != tab;
        if switched {
            self.active_tab = tab;
            self.banner_notice = None;
        }
        match tab {
            ActiveTab::Home => self.silent_rescan_models(window, cx),
            ActiveTab::Soundpad => self.silent_rescan_sounds(cx),
            ActiveTab::Settings => {
                self.audio_env = inspect_audio_environment();
            }
        }
        if switched || tab == ActiveTab::Settings {
            cx.notify();
        }
    }

    pub fn open_settings_section(&mut self, section: SettingsSection, cx: &mut Context<Self>) {
        self.show_palette_popover = false;
        self.active_tab = ActiveTab::Settings;
        self.active_settings_section = section;
        self.audio_env = inspect_audio_environment();
        self.banner_notice = None;
        cx.notify();
    }

    pub fn select_settings_section(&mut self, section: SettingsSection, cx: &mut Context<Self>) {
        if self.active_settings_section != section {
            self.active_settings_section = section;
            if section == SettingsSection::Microphone {
                self.audio_env = inspect_audio_environment();
            }
            cx.notify();
        }
    }
}
