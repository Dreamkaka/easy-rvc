use crate::engine_bridge::ModelLoadState;
use crate::i18n::Strings;
use crate::ui::app_view::{model_load_label, ActiveTab, EasyRvcApp};
use crate::ui::theme::Palette;
use gpui::{
    div, px, relative, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled,
};

impl EasyRvcApp {
    pub fn render_home_tab(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(self.render_master_switch_section(p, s, cx))
            .child(self.render_voice_and_pitch_section(p, s, cx))
            .child(self.render_noise_filter_section(p, s, cx))
    }

    fn render_master_switch_section(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on = self.enabled;
        let status = self.telemetry.model_load;
        let title = if status != ModelLoadState::Idle {
            model_load_label(status, s)
        } else if on && self.telemetry.running {
            s.t("原声直通", "Mic Passthrough")
        } else if on && self.telemetry.last_error.is_some() {
            s.t("音频启动失败", "Audio Startup Failed")
        } else if on {
            s.t("正在启动音频", "Starting Audio")
        } else {
            s.t("实时变声", "Voice Changer")
        };
        let hint = if status == ModelLoadState::Idle {
            s.t("热键 Ctrl+Alt+M", "Shortcut Ctrl+Alt+M").to_owned()
        } else {
            self.selected_model().map(|model| model.display_name.clone()).unwrap_or_default()
        };
        let stage = match status {
            ModelLoadState::Preparing => Some(0),
            ModelLoadState::Loading => Some(1),
            ModelLoadState::WarmingUp => Some(2),
            _ => None,
        };
        let monitor_output = if self.telemetry.running {
            self.telemetry.monitor_device.as_deref().map(|device| {
                format!("{} {device}", s.t("耳返输出", "Monitor output"))
            }).or_else(|| {
                self.config.monitor_enabled.then(|| s.t("耳返输出不可用", "Monitor output unavailable").into())
            })
        } else {
            None
        };

        div()
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_card)
            .border(px(0.5))
            .border_color(p.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(match status {
                                ModelLoadState::Ready => p.success_text,
                                ModelLoadState::Failed => p.danger_text,
                                _ => p.text_primary,
                            })
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child(hint),
                    )
                    .children(monitor_output.map(|device| {
                        div().text_size(px(12.0)).text_color(p.text_secondary).child(device)
                    }))
                    .children(stage.map(|active| {
                        div()
                            .w(px(112.0))
                            .h(px(4.0))
                            .mt(px(3.0))
                            .flex()
                            .gap(px(3.0))
                            .children((0..3).map(|index| {
                                let segment = div().flex_1().rounded(px(2.0));
                                if index < active {
                                    segment.bg(p.accent)
                                } else if index == active {
                                    segment.bg(p.accent_soft).border(px(0.5)).border_color(p.accent)
                                } else {
                                    segment.bg(p.bg_subtle)
                                }
                            }))
                    })),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .id("toggle-monitor")
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .text_size(px(13.0))
                            .bg(if self.config.monitor_enabled {
                                p.success_soft
                            } else {
                                p.bg_subtle
                            })
                            .text_color(if self.config.monitor_enabled {
                                p.success_text
                            } else {
                                p.text_secondary
                            })
                            .hover(|st| {
                                if self.config.monitor_enabled {
                                    st
                                } else {
                                    st.bg(p.bg_hover)
                                }
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_monitor(cx);
                            }))
                            .child(if self.config.monitor_enabled {
                                s.t("关闭耳返", "Mute Voice Monitor")
                            } else {
                                s.t("开启耳返", "Enable Voice Monitor")
                            }),
                    )
                    .child(
                        div()
                            .id("master-power-switch")
                            .px(px(20.0))
                            .py(px(9.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(if on { p.bg_subtle } else { p.accent })
                            .text_size(px(13.0))
                            .text_color(if on { p.text_primary } else { p.accent_fg })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_master_switch(cx);
                            }))
                            .child(if on && status.is_loading() {
                                s.t("取消加载", "Cancel Loading")
                            } else if on {
                                s.t("关闭变声", "Stop")
                            } else {
                                s.t("开启变声", "Start")
                            }),
                    ),
            )
    }

    fn render_voice_and_pitch_section(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected_path = self.config.selected_model_path.clone().unwrap_or_default();
        let pitch = self.current_pitch();
        let presets = [
            (-12, s.t("女变男 -12", "-12")),
            (-6, s.t("低沉 -6", "-6")),
            (0, s.t("原声 0", "0")),
            (6, s.t("偏高 +6", "+6")),
            (12, s.t("男变女 +12", "+12")),
        ];

        let model_list = if self.models.is_empty() {
            div()
                .py(px(16.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(p.text_secondary)
                        .child(s.t(
                            "还没有放入声音模型，请去「设置」打开模型目录或从推荐网站下载",
                            "No voice models yet. Open the models folder or download one in Settings.",
                        )),
                )
                .child(
                    div()
                        .id("goto-settings-models")
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(7.0))
                        .bg(p.accent)
                        .text_size(px(13.0))
                        .text_color(p.accent_fg)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_tab = ActiveTab::Settings;
                            cx.notify();
                        }))
                        .child(s.t("去获取模型", "Get Models")),
                )
                .into_any_element()
        } else {
            div()
                .id("model-list-scroll")
                .max_h(px(164.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(self.models.iter().enumerate().map(|(idx, m)| {
                    let pth_str = m.pth_path.to_string_lossy().to_string();
                    let is_selected = pth_str == selected_path;
                    let saved_pitch = self.config.pitch_for_model(Some(&pth_str));

                    div()
                        .id(("model-item", idx))
                        .px(px(12.0))
                        .py(px(9.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .bg(if is_selected { p.accent_soft } else { p.bg_card })
                        .border(px(0.5))
                        .border_color(if is_selected { p.accent } else { p.border })
                        .hover(|st| if is_selected { st } else { st.bg(p.bg_hover) })
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_model(pth_str.clone(), cx);
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .w(px(16.0))
                                        .flex()
                                        .justify_center()
                                        .text_size(px(12.0))
                                    .text_color(if is_selected { p.accent_text } else { p.text_muted })
                                        .child(if is_selected { "✓" } else { "○" }),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                    .text_color(if is_selected {
                                        p.accent_text
                                        } else {
                                            p.text_primary
                                        })
                                        .child(m.display_name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(p.text_muted)
                                .child(if s.is_zh() {
                                    if saved_pitch > 0 {
                                        format!("已存音调 +{}", saved_pitch)
                                    } else {
                                        format!("已存音调 {}", saved_pitch)
                                    }
                                } else if saved_pitch > 0 {
                                    format!("Pitch +{}", saved_pitch)
                                } else {
                                    format!("Pitch {}", saved_pitch)
                                }),
                        )
                }))
                .into_any_element()
        };

        div()
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_card)
            .border(px(0.5))
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(14.0))
            // Header row
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(15.0))
                            .text_color(p.text_primary)
                            .child(if s.is_zh() {
                                format!("选择声音（{} 个可用）", self.models.len())
                            } else {
                                format!("Choose Voice ({})", self.models.len())
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child(
                                div()
                                    .id("home-open-models-dir")
                                    .cursor_pointer()
                                    .hover(|st| st.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.open_models_folder();
                                    }))
                                    .child(s.t("打开文件夹", "Open Folder")),
                            )
                            .child(
                                div()
                                    .id("home-rescan-models")
                                    .cursor_pointer()
                                    .hover(|st| st.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.rescan_models(cx);
                                    }))
                                    .child(s.t("刷新列表", "Refresh")),
                            ),
                    ),
            )
            .child(model_list)
            // Hairline divider separating voice choice from pitch control (no nested card)
            .child(div().h(px(0.5)).w_full().bg(p.border))
            // Pitch control
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .text_color(p.text_primary)
                                            .child(s.t("声音高低（自动按模型记住）", "Voice Pitch (saved per model)")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(p.text_muted)
                                            .child(s.t(
                                                "同性别选 0，男变女一般选 +6 或 +12，女变男选 -6 或 -12",
                                                "0 for same gender, +6/+12 male→female, -6/-12 female→male",
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .id("pitch-dec")
                                            .w(px(28.0))
                                            .h(px(26.0))
                                            .rounded(px(6.0))
                                            .bg(p.bg_subtle)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|st| st.bg(p.bg_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let v = this.current_pitch();
                                                this.set_pitch(v - 1, cx);
                                            }))
                                            .child("−"),
                                    )
                                    .child(
                                        div()
                                            .w(px(44.0))
                                            .flex()
                                            .justify_center()
                                            .text_size(px(13.0))
                                            .text_color(p.text_primary)
                                            .child(if pitch > 0 {
                                                format!("+{}", pitch)
                                            } else {
                                                format!("{}", pitch)
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("pitch-inc")
                                            .w(px(28.0))
                                            .h(px(26.0))
                                            .rounded(px(6.0))
                                            .bg(p.bg_subtle)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|st| st.bg(p.bg_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let v = this.current_pitch();
                                                this.set_pitch(v + 1, cx);
                                            }))
                                            .child("+"),
                                    ),
                            ),
                    )
                    // Connected segmented control (clean, unified bar)
                    .child(
                        div()
                            .p(px(3.0))
                            .rounded(px(9.0))
                            .bg(p.bg_subtle)
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .children(presets.into_iter().map(|(val, label)| {
                                let active = pitch == val;
                                div()
                                    .id(("pitch-preset", (val + 32) as usize))
                                    .flex_1()
                                    .py(px(6.0))
                                    .rounded(px(7.0))
                                    .cursor_pointer()
                                    .flex()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .bg(if active { p.accent } else { p.bg_subtle })
                                    .text_color(if active {
                                        p.accent_fg
                                    } else {
                                        p.text_secondary
                                    })
                                    .hover(|st| if active { st } else { st.bg(p.bg_hover) })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_pitch(val, cx);
                                    }))
                                    .child(label)
                            })),
                    ),
            )
    }

    fn render_noise_filter_section(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let level_ratio = ((self.telemetry.rms_db + 80.0) / 80.0).clamp(0.0, 1.0);
        let gate_ratio = ((self.config.threshold_db + 80.0) / 80.0).clamp(0.0, 1.0);

        div()
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_card)
            .border(px(0.5))
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .text_color(p.text_primary)
                                    .child(s.t("屏蔽呼吸与背景杂音", "Noise & Breath Filter")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .child(s.t(
                                        "不说话时点击音量条，把红线移到跳动条右侧一点即可静音杂音",
                                        "Click the meter just right of your idle noise level to mute breath & background sound",
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("toggle-vad")
                            .flex_shrink_0()
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .bg(if self.config.vad_enabled {
                                p.success_soft
                            } else {
                                p.bg_subtle
                            })
                            .text_color(if self.config.vad_enabled {
                                p.success_text
                            } else {
                                p.text_secondary
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_vad(cx);
                            }))
                            .child(if self.config.vad_enabled {
                                s.t("只传人声：开", "Voice Only: ON")
                            } else {
                                s.t("只传人声：关", "Voice Only: OFF")
                            }),
                    ),
            )
            // Clickable visual meter
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(18.0))
                    .rounded(px(9.0))
                    .bg(p.bg_input)
                    .border(px(0.5))
                    .border_color(p.border)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(level_ratio))
                            .bg(if self.telemetry.gated {
                                p.text_muted
                            } else {
                                p.success
                            }),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(relative(gate_ratio))
                            .w(px(3.0))
                            .bg(p.danger),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .flex()
                            .children((0..20usize).map(|seg| {
                                let db_val = -75.0 + (seg as f32 + 0.5) * (65.0 / 20.0);
                                div()
                                    .id(("db-bar-seg", seg))
                                    .flex_1()
                                    .h_full()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_threshold_db(db_val.round(), cx);
                                    }))
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(12.0))
                    .text_color(p.text_muted)
                    .child(if s.is_zh() {
                        format!(
                            "当前音量 {:.0} dB / 门限 {:.0} dB",
                            self.telemetry.rms_db, self.config.threshold_db
                        )
                    } else {
                        format!(
                            "Level {:.0} dB / Gate {:.0} dB",
                            self.telemetry.rms_db, self.config.threshold_db
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("gate-dec")
                                    .cursor_pointer()
                                    .hover(|st| st.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let v = this.config.threshold_db - 2.0;
                                        this.set_threshold_db(v, cx);
                                    }))
                                    .child(s.t("调松 -2dB", "Softer -2dB")),
                            )
                            .child(
                                div()
                                    .id("gate-inc")
                                    .cursor_pointer()
                                    .hover(|st| st.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let v = this.config.threshold_db + 2.0;
                                        this.set_threshold_db(v, cx);
                                    }))
                                    .child(s.t("调严 +2dB", "Stricter +2dB")),
                            ),
                    ),
            )
    }
}
