use crate::engine_bridge::ModelLoadState;
use crate::i18n::Strings;
use crate::runtime_setup::SetupPhase;
use crate::ui::app_view::{EasyRvcApp, SettingsSection, model_load_label};
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, StatusTone, action_button, hairline, icon_button, kbd_chip,
    pill_button, spectrum_slider, spectrum_switch, status_badge, studio_vu_meter,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, relative,
};

impl EasyRvcApp {
    pub(super) fn render_inspector_pane(
        &self,
        s: Strings,
        sp: Spectrum,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("home-inspector-scroll")
            .w(px(width))
            .flex_shrink_0()
            .h_full()
            .bg(sp.layer_2)
            .border_l(px(0.5))
            .border_color(sp.border_subtle)
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .p(px(18.0))
                    .gap(px(14.0))
                    .child(self.render_master_block(s, sp, cx))
                    .child(hairline(sp))
                    .child(self.render_pitch_block(s, sp, cx))
                    .child(hairline(sp))
                    .child(self.render_noise_block(s, sp, cx)),
            )
    }

    pub(super) fn render_master_block(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on = self.enabled;
        let status = self.telemetry.model_load;
        let phase = self.runtime_setup.phase;
        let runtime_probing = phase.is_probing();
        let runtime_installing = phase.is_installing();
        let needs_runtime = !runtime_probing && !self.runtime_ready;
        let needs_vbcable = self.runtime_ready && !self.audio_env.has_vbcable();
        let missing_mic =
            self.runtime_ready && self.audio_env.has_vbcable() && self.effective_input_mic().is_none();

        let title = if on && self.preview_only && status == ModelLoadState::Ready {
            s.t("本机试听中", "Local Preview")
        } else if status != ModelLoadState::Idle {
            model_load_label(status, s)
        } else if on && self.telemetry.running {
            s.t("原声直通", "Mic Passthrough")
        } else if on && self.telemetry.last_error.is_some() {
            s.t("音频启动失败", "Audio Startup Failed")
        } else if on {
            s.t("正在启动音频", "Starting Audio")
        } else if phase == SetupPhase::ScanningDisks {
            s.t("正在全盘扫描环境", "Scanning Disks")
        } else if runtime_probing {
            s.t("正在检测本地环境", "Checking Local Runtime")
        } else if runtime_installing {
            s.t("正在安装依赖", "Installing Dependencies")
        } else if needs_runtime {
            s.t("需安装推理依赖", "Dependencies Needed")
        } else if needs_vbcable {
            if self.audio_env.vbcable_installed_but_unavailable() {
                s.t("VB-CABLE 未启用", "VB-CABLE Inactive")
            } else {
                s.t("需安装 VB-CABLE", "VB-CABLE Required")
            }
        } else if missing_mic {
            s.t("未检测到麦克风", "No Microphone")
        } else {
            s.t("实时变声", "Voice Changer")
        };

        let status_tone = match status {
            ModelLoadState::Ready => StatusTone::Positive,
            ModelLoadState::Failed => StatusTone::Negative,
            _ if on || runtime_probing || runtime_installing => StatusTone::Accent,
            _ if needs_runtime || needs_vbcable || missing_mic => StatusTone::Notice,
            _ => StatusTone::Neutral,
        };

        let load_progress = match status {
            ModelLoadState::Preparing => Some(0.30f32),
            ModelLoadState::Loading => Some(0.65f32),
            ModelLoadState::WarmingUp => Some(0.90f32),
            _ => None,
        };

        let selected_model = self.selected_model();
        let has_model = selected_model.is_some();
        let selected_name = selected_model
            .map(|m| m.short_name().to_string())
            .unwrap_or_else(|| s.t("未选择声音模型", "No model selected").to_string());

        let load_detail = if status.is_loading() {
            let elapsed = self
                .telemetry
                .model_load_started_at
                .map(|t| t.elapsed().as_secs());
            let detail = self
                .telemetry
                .model_stage_detail
                .clone()
                .or_else(|| self.engine.last_log())
                .unwrap_or_else(|| model_load_label(status, s).to_string());
            Some(match elapsed {
                Some(sec) => format!("{detail} ({sec}s)"),
                None => detail,
            })
        } else {
            None
        };

        let monitor_output = if on && self.telemetry.running && self.config.monitor_enabled {
            self.telemetry
                .monitor_device
                .as_deref()
                .map(|device| format!("{}{device}", s.t("本地监听设备：", "Monitor device: ")))
                .or_else(|| Some(s.t("本地监听设备不可用", "Monitor device unavailable").into()))
        } else {
            None
        };

        let (cta_label, cta_icon, cta_tone) = if on && status.is_loading() {
            (s.t("取消加载", "Cancel Loading"), IconName::Power, PillTone::Negative)
        } else if on && self.preview_only {
            (s.t("停止本机试听", "Stop Local Preview"), IconName::Power, PillTone::Negative)
        } else if on {
            (s.t("停止实时变声", "Stop Voice Changer"), IconName::Power, PillTone::Negative)
        } else if phase == SetupPhase::ScanningDisks {
            (s.t("全盘扫描中（查看进度）", "Scanning Disks…"), IconName::Search, PillTone::Secondary)
        } else if runtime_probing {
            (s.t("检测本地环境中…", "Checking Runtime…"), IconName::Search, PillTone::Secondary)
        } else if runtime_installing {
            (s.t("查看依赖安装进度", "View Install Progress"), IconName::Download, PillTone::Accent)
        } else if needs_runtime && self.gpu_plan.recommended.is_some() {
            (s.t("前往安装依赖", "Set Up Dependencies"), IconName::Download, PillTone::Accent)
        } else if needs_runtime {
            (s.t("查看运行环境", "View Runtime"), IconName::Settings, PillTone::Accent)
        } else if needs_vbcable {
            if self.audio_env.vbcable_installed_but_unavailable() {
                (s.t("前往检查 VB-CABLE", "Check VB-CABLE"), IconName::Settings, PillTone::Accent)
            } else {
                (s.t("前往安装 VB-CABLE", "Set Up VB-CABLE"), IconName::Download, PillTone::Accent)
            }
        } else if missing_mic {
            (s.t("前往检查麦克风", "Check Microphone"), IconName::Mic, PillTone::Accent)
        } else if !has_model {
            (s.t("请先选择音色", "Select a Voice First"), IconName::Power, PillTone::Secondary)
        } else {
            (s.t("开启实时变声", "Start Voice Changer"), IconName::Power, PillTone::Accent)
        };

        let precheck_note =
            if !on && needs_runtime && !runtime_installing && self.gpu_plan.recommended.is_none() {
                Some(s.t(
                    "未检测到受支持的 NVIDIA / AMD 独立显卡，点击下方查看硬件要求。",
                    "No supported NVIDIA/AMD GPU detected. Click below for requirements.",
                ))
            } else {
                None
            };

        v_flex()
            .w_full()
            .gap(px(10.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .flex_wrap()
                    .child(status_badge(sp, status_tone, true, title))
                    .children((!self.config.hotkeys.toggle_voice.trim().is_empty()).then(|| {
                        let hk = self.config.hotkeys.toggle_voice.clone();
                        if self.hotkeys.voice_available {
                            kbd_chip(sp, hk).into_any_element()
                        } else {
                            let label = if s.is_zh() {
                                format!("{hk} 被占用")
                            } else if s.is_ja() {
                                format!("{hk} 競合")
                            } else {
                                format!("{hk} In Use")
                            };
                            let tip: String = s
                                .t(
                                    "该快捷键已被其他程序占用，点击前往快捷键设置修改",
                                    "Shortcut is in use by another app. Click to change in Settings.",
                                )
                                .into();
                            action_button(
                                "voice-hotkey-conflict-badge",
                                sp,
                                ActionTone::Soft,
                                None,
                                label,
                                true,
                                cx.listener(|this, _, _, cx| {
                                    this.open_settings_section(SettingsSection::Hotkeys, cx);
                                }),
                            )
                            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                            .into_any_element()
                        }
                    })),
            )
            // Current voice preview strip
            .child(
                v_flex()
                    .w_full()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(9.0))
                    .bg(sp.layer_1)
                    .border(px(0.5))
                    .border_color(sp.border_subtle)
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(s.t("当前已选音色", "Active Voice")),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(selected_name),
                    )
                    .children(selected_model.and_then(|model| model.folder_path()).map(|folder| {
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(folder.to_owned())
                    }))
                    .children((on && status == ModelLoadState::Ready).then(|| {
                        let input = self
                            .telemetry
                            .input_device
                            .as_deref()
                            .unwrap_or(s.t("未知设备", "Unknown device"));
                        let cable = self
                            .audio_env
                            .vbcable_capture
                            .as_ref()
                            .map(|device| device.name.as_str())
                            .unwrap_or(s.t("虚拟麦克风", "Virtual microphone"));
                        let output = if self.preview_only {
                            s.t(
                                "仅耳机本机试听（未接管系统麦克风）",
                                "Headphones preview only (system mic untouched)",
                            )
                            .to_string()
                        } else if self.mic_route_active {
                            if s.is_zh() {
                                format!("已设为 Windows 默认麦克风：{cable}")
                            } else if s.is_ja() {
                                format!("Windows 既定のマイクに設定済み：{cable}")
                            } else {
                                format!("Windows default microphone: {cable}")
                            }
                        } else if s.is_zh() {
                            format!("请在聊天软件中选择「{cable}」")
                        } else if s.is_ja() {
                            format!("通話アプリで「{cable}」を選択してください")
                        } else {
                            format!("Select {cable} in your chat app")
                        };
                        v_flex()
                            .w_full()
                            .gap(px(3.0))
                            .text_size(px(12.0))
                            .text_color(sp.text_secondary)
                            .child(div().w_full().child(format!(
                                "{}{input}",
                                s.t("输入：", "Input: ")
                            )))
                            .child(div().w_full().child(output))
                    }))
                    .children(monitor_output.map(|info| {
                        div()
                            .w_full()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(info)
                    })),
            )
            // Loading progress track + live step detail
            .children(load_progress.map(|ratio| {
                v_flex()
                    .w_full()
                    .gap(px(5.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(sp.track_bg)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(ratio)).rounded_full().bg(sp.accent)),
                    )
                    .children(load_detail.map(|detail| {
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(detail)
                    }))
            }))
            // Structured crash / model-failure recovery card
            .children((status == ModelLoadState::Failed || self.telemetry.engine_crashed).then(|| {
                let reason = self
                    .telemetry
                    .model_error
                    .clone()
                    .or_else(|| self.engine.last_log())
                    .unwrap_or_else(|| {
                        s.t(
                            "音频引擎意外退出，可查看日志定位原因。",
                            "Audio engine exited unexpectedly.",
                        )
                        .to_string()
                    });
                v_flex()
                    .w_full()
                    .p(px(10.0))
                    .rounded(px(9.0))
                    .bg(sp.negative_soft)
                    .border(px(0.5))
                    .border_color(sp.negative)
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(sp.negative)
                            .child(s.t("引擎异常停止", "Engine Stopped Unexpectedly")),
                    )
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .text_color(sp.text_primary)
                            .child(reason),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap(px(6.0))
                            .child(action_button(
                                "home-view-engine-logs",
                                sp,
                                ActionTone::Soft,
                                None,
                                s.t("查看日志", "View Logs"),
                                true,
                                cx.listener(|this, _, window, cx| {
                                    this.open_engine_logs(window, cx);
                                }),
                            ))
                            .child(action_button(
                                "home-retry-engine",
                                sp,
                                ActionTone::Selected,
                                Some(IconName::RefreshCw),
                                s.t("重新加载", "Reload"),
                                true,
                                cx.listener(|this, _, _, cx| {
                                    this.retry_voice_start(cx);
                                }),
                            )),
                    )
            }))
            // Primary Pill CTA (redirects to setup when runtime or driver is missing)
            .children(precheck_note.map(|note| {
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_secondary)
                    .child(note)
            }))
            .child(
                pill_button(
                    "master-power-switch",
                    sp,
                    cta_tone,
                    Some(cta_icon),
                    cta_label,
                    true,
                    cx.listener(move |this, _, _, cx| {
                        if this.enabled {
                            this.toggle_master_switch(cx);
                        } else if !this.runtime_ready {
                            this.open_settings_section(SettingsSection::Runtime, cx);
                        } else if !this.audio_env.has_vbcable() || this.effective_input_mic().is_none() {
                            this.open_settings_section(SettingsSection::Microphone, cx);
                        } else {
                            this.toggle_master_switch(cx);
                        }
                    }),
                )
                .w_full(),
            )
            // Driverless local voice preview button when GPU runtime is ready but VB-CABLE isn't installed yet
            .children(
                (!on && self.runtime_ready
                    && needs_vbcable
                    && has_model
                    && self.effective_input_mic().is_some())
                .then(|| {
                    action_button(
                        "btn-driverless-local-preview",
                        sp,
                        ActionTone::Soft,
                        Some(IconName::Headphones),
                        s.t(
                            "本机试听变声（免装驱动）",
                            "Preview Voice Locally (No Driver)",
                        ),
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.start_local_voice_preview(cx);
                        }),
                    )
                    .w_full()
                }),
            )
            // Grouped monitoring & local mic-test sub-surface for calm visual rhythm
            .child(
                v_flex()
                    .w_full()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(9.0))
                    .bg(sp.layer_1)
                    .border(px(0.5))
                    .border_color(sp.border_subtle)
                    .gap(px(8.0))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                Icon::new(IconName::Headphones)
                                    .size(px(15.0))
                                    .text_color(sp.text_secondary),
                            )
                            .child(
                                spectrum_switch(
                                    "toggle-monitor",
                                    sp,
                                    self.config.monitor_enabled,
                                    if on {
                                        s.t("监听我的变声", "Monitor My Voice")
                                    } else {
                                        s.t("启动后监听变声", "Monitor When Active")
                                    },
                                    cx.listener(|this, checked: &bool, _, cx| {
                                        this.set_monitor_enabled(*checked, cx);
                                    }),
                                )
                                .flex_1()
                                .justify_between(),
                            ),
                    )
                    .children((on && !self.config.monitor_enabled).then(|| {
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(s.t(
                                "当前仅输出到虚拟麦克风；想自己试听变声效果请打开上方监听（建议戴耳机防啸叫）",
                                "Currently sent to virtual mic only. Turn on Monitor above to hear yourself (use headphones).",
                            ))
                    }))
                    .children((!on).then(|| {
                        v_flex()
                            .w_full()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_muted)
                                    .child(if self.config.monitor_enabled {
                                        s.t(
                                            "开启变声后从耳机同步监听",
                                            "Active once voice changer starts",
                                        )
                                    } else {
                                        s.t(
                                            "待机不发声，可点击下方先试麦",
                                            "Silent while idle; test your mic below",
                                        )
                                    }),
                            )
                            .child(
                                action_button(
                                    "home-quick-mic-test",
                                    sp,
                                    if self.mic_test_snap.active {
                                        ActionTone::Selected
                                    } else {
                                        ActionTone::Soft
                                    },
                                    Some(IconName::Mic),
                                    if self.mic_test_snap.active {
                                        s.t("停止试麦", "Stop Mic Test")
                                    } else {
                                        s.t("本机试麦（回放原声）", "Test Mic (Raw Voice)")
                                    },
                                    true,
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_mic_test(cx);
                                    }),
                                )
                                .w_full()
                                .justify_center(),
                            )
                    })),
            )
    }

    pub(super) fn render_pitch_block(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pitch = self.current_pitch();
        let presets: [(i32, &str); 5] = [(-12, "-12"), (-6, "-6"), (0, "0"), (6, "+6"), (12, "+12")];
        let pitch_display = if pitch > 0 {
            format!("+{pitch}")
        } else {
            format!("{pitch}")
        };
        let pitch_guide_tip: String = s
            .t(
                "参考：同性别 0，男变女 +6/+12，女变男 -6/-12",
                "Guide: Same gender 0, M→F +6/+12, F→M -6/-12",
            )
            .into();

        let mut preset_row = h_flex().w_full().gap(px(6.0));
        for (idx, (val, label)) in presets.into_iter().enumerate() {
            let active = pitch == val;
            preset_row = preset_row.child(
                div().flex_1().min_w_0().child(
                    action_button(
                        ("pitch-preset-chip", idx),
                        sp,
                        if active {
                            ActionTone::Selected
                        } else {
                            ActionTone::Soft
                        },
                        None,
                        label,
                        true,
                        cx.listener(move |this, _, window, cx| {
                            this.set_pitch(val, window, cx);
                        }),
                    )
                    .w_full()
                    .justify_center(),
                ),
            );
        }

        v_flex()
            .w_full()
            .gap(px(8.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        v_flex()
                            .gap(px(1.0))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(sp.text_primary)
                                            .child(s.t("音调调节", "Voice Pitch")),
                                    )
                                    .child(
                                        div()
                                            .id("pitch-guide-tip")
                                            .size(px(16.0))
                                            .rounded_full()
                                            .bg(sp.control_bg)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(sp.text_muted)
                                            .tooltip(move |window, cx| {
                                                Tooltip::new(pitch_guide_tip.clone())
                                                    .build(window, cx)
                                            })
                                            .child("?"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_muted)
                                    .child(s.t("按模型独立记忆", "Saved per model")),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon_button(
                                "pitch-dec",
                                sp,
                                s.t("降低音调", "Lower Pitch"),
                                false,
                                false,
                                26.0,
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("−"),
                                cx.listener(|this, _, window, cx| {
                                    let v = this.current_pitch();
                                    this.set_pitch(v - 1, window, cx);
                                }),
                            ))
                            .child(
                                div()
                                    .min_w(px(38.0))
                                    .h(px(26.0))
                                    .px(px(6.0))
                                    .rounded(px(7.0))
                                    .bg(sp.accent_soft)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(sp.accent_text)
                                    .child(pitch_display),
                            )
                            .child(icon_button(
                                "pitch-inc",
                                sp,
                                s.t("升高音调", "Raise Pitch"),
                                false,
                                false,
                                26.0,
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("+"),
                                cx.listener(|this, _, window, cx| {
                                    let v = this.current_pitch();
                                    this.set_pitch(v + 1, window, cx);
                                }),
                            )),
                    ),
            )
            .child(spectrum_slider(
                &self.pitch_slider,
                &self.pitch_focus,
                s.t("音调", "Voice Pitch"),
                sp,
                true,
                cx,
            ))
            .child(preset_row)
    }

    pub(super) fn render_noise_block(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let meter_active = self.telemetry.running || self.mic_test_snap.active;
        let live_rms = if self.telemetry.running {
            self.telemetry.rms_db
        } else if self.mic_test_snap.active {
            self.mic_test_snap.rms_db
        } else {
            self.telemetry.rms_db
        };
        let is_gated = if self.telemetry.running {
            self.telemetry.gated
        } else if self.mic_test_snap.active {
            live_rms < self.config.threshold_db
        } else {
            true
        };

        v_flex()
            .w_full()
            .gap(px(8.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(s.t("降噪与门限", "Noise Gate & VAD")),
                    )
                    .child(spectrum_switch(
                        "toggle-vad",
                        sp,
                        self.config.vad_enabled,
                        s.t("只传人声", "Voice Only"),
                        cx.listener(|this, checked: &bool, _, cx| {
                            this.set_vad_enabled(*checked, cx);
                        }),
                    )),
            )
            // Studio VU meter + gate threshold tick
            .child(
                v_flex()
                    .w_full()
                    .gap(px(6.0))
                    .child(studio_vu_meter(
                        sp,
                        live_rms,
                        Some(self.config.threshold_db),
                        meter_active,
                        is_gated,
                    ))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .text_size(px(12.0))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .size(px(6.0))
                                            .rounded_full()
                                            .bg(if !meter_active {
                                                sp.text_muted
                                            } else if is_gated {
                                                sp.notice
                                            } else {
                                                sp.positive
                                            }),
                                    )
                                    .child(
                                        div()
                                            .font_weight(if meter_active {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if meter_active {
                                                sp.text_primary
                                            } else {
                                                sp.text_muted
                                            })
                                            .child(if !meter_active {
                                                s.t("当前 -- dB", "Input -- dB").into()
                                            } else if s.is_zh() {
                                                format!("当前 {:.0} dB", live_rms)
                                            } else if s.is_ja() {
                                                format!("入力 {:.0} dB", live_rms)
                                            } else {
                                                format!("Input {:.0} dB", live_rms)
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(sp.text_primary)
                                    .child(if s.is_zh() {
                                        format!("门限 {:.0} dB", self.config.threshold_db)
                                    } else if s.is_ja() {
                                        format!("しきい値 {:.0} dB", self.config.threshold_db)
                                    } else {
                                        format!("Gate {:.0} dB", self.config.threshold_db)
                                    }),
                            ),
                    ),
            )
            .child(spectrum_slider(
                &self.gate_slider,
                &self.gate_focus,
                s.t("麦克风音量门限", "Microphone Noise Gate"),
                sp,
                false,
                cx,
            ))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(s.t(
                                "红线移到杂音右侧一点即可静音",
                                "Place red line just right of idle noise",
                            )),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(4.0))
                            .child(action_button(
                                "gate-dec",
                                sp,
                                ActionTone::Soft,
                                None,
                                "-2dB",
                                true,
                                cx.listener(|this, _, window, cx| {
                                    let v = this.config.threshold_db - 2.0;
                                    this.set_threshold_db(v, window, cx);
                                }),
                            ))
                            .child(action_button(
                                "gate-inc",
                                sp,
                                ActionTone::Soft,
                                None,
                                "+2dB",
                                true,
                                cx.listener(|this, _, window, cx| {
                                    let v = this.config.threshold_db + 2.0;
                                    this.set_threshold_db(v, window, cx);
                                }),
                            )),
                    ),
            )
    }
}
