use crate::engine_bridge::ModelLoadState;
use crate::i18n::Strings;
use crate::ui::app_view::{ActiveTab, EasyRvcApp, model_load_label};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, relative,
};

impl EasyRvcApp {
    pub fn render_home_tab(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap(px(12.0))
            .child(self.render_master_switch_section(s, cx))
            .child(self.render_voice_and_pitch_section(s, cx))
            .child(self.render_noise_filter_section(s, cx))
    }

    fn render_master_switch_section(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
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

        let load_progress = match status {
            ModelLoadState::Preparing => Some(30.0f32),
            ModelLoadState::Loading => Some(65.0f32),
            ModelLoadState::WarmingUp => Some(90.0f32),
            _ => None,
        };

        let monitor_output = if self.telemetry.running {
            self.telemetry
                .monitor_device
                .as_deref()
                .map(|device| format!("{} · {device}", s.t("耳返输出", "Monitor")))
                .or_else(|| {
                    self.config
                        .monitor_enabled
                        .then(|| s.t("耳返输出不可用", "Monitor unavailable").into())
                })
        } else {
            None
        };

        let selected_name = self
            .selected_model()
            .map(|m| m.display_name.clone())
            .unwrap_or_default();

        let status_color = match status {
            ModelLoadState::Ready => cx.theme().success,
            ModelLoadState::Failed => cx.theme().danger,
            _ if on => cx.theme().primary,
            _ => cx.theme().foreground,
        };

        let mut power_btn = Button::new("master-power-switch")
            .icon(IconName::Power)
            .loading(on && status.is_loading())
            .label(if on && status.is_loading() {
                s.t("取消加载", "Cancel")
            } else if on {
                s.t("关闭变声", "Stop")
            } else {
                s.t("开启变声", "Start")
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_master_switch(cx);
            }));

        power_btn = if on {
            power_btn.danger()
        } else {
            power_btn.primary()
        };

        GroupBox::new().outline().child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.0))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Icon::new(if on {
                                        IconName::Mic
                                    } else {
                                        IconName::MicOff
                                    })
                                    .size(px(17.0))
                                    .text_color(status_color),
                                )
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(status_color)
                                        .child(title),
                                )
                                .child(Kbd::label("Ctrl+Alt+M").outline()),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(cx.theme().muted_foreground)
                                .children((!selected_name.is_empty()).then(|| {
                                    div().child(if s.is_zh() {
                                        format!("当前模型：{selected_name}")
                                    } else {
                                        format!("Model: {selected_name}")
                                    })
                                }))
                                .children(monitor_output.map(|d| div().child(d))),
                        )
                        .children(load_progress.map(|val| {
                            div().w(px(220.0)).pt(px(2.0)).child(
                                Progress::new("model-load-progress")
                                    .value(val)
                                    .loading(true),
                            )
                        })),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(14.0))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    Icon::new(IconName::Headphones)
                                        .size(px(14.0))
                                        .text_color(if self.config.monitor_enabled {
                                            cx.theme().success
                                        } else {
                                            cx.theme().muted_foreground
                                        }),
                                )
                                .child(
                                    Switch::new("toggle-monitor")
                                        .checked(self.config.monitor_enabled)
                                        .small()
                                        .label(s.t("耳返", "Monitor"))
                                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                            this.set_monitor_enabled(*checked, cx);
                                        })),
                                ),
                        )
                        .child(power_btn),
                ),
        )
    }

    fn render_voice_and_pitch_section(
        &self,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected_path = self.config.selected_model_path.clone().unwrap_or_default();
        let pitch = self.current_pitch();
        let presets: [(i32, &str); 5] = [
            (-12, s.t("女变男 -12", "-12")),
            (-6, s.t("低沉 -6", "-6")),
            (0, s.t("原声 0", "0")),
            (6, s.t("偏高 +6", "+6")),
            (12, s.t("男变女 +12", "+12")),
        ];
        let preset_idx = presets.iter().position(|(v, _)| *v == pitch);

        let query = self.model_search_query.trim().to_lowercase();
        let filtered_models: Vec<(usize, &crate::scanner::VoiceModel)> = self
            .models
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                query.is_empty() || m.display_name.to_lowercase().contains(&query)
            })
            .collect();

        let model_list = if self.models.is_empty() {
            h_flex()
                .py(px(16.0))
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(cx.theme().muted_foreground)
                        .child(s.t(
                            "还没有放入声音模型，请去「设置」打开模型目录或从推荐网站下载",
                            "No voice models yet. Open the models folder or download one in Settings.",
                        )),
                )
                .child(
                    Button::new("goto-settings-models")
                        .primary()
                        .small()
                        .icon(IconName::Download)
                        .label(s.t("去获取模型", "Get Models"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_tab = ActiveTab::Settings;
                            cx.notify();
                        })),
                )
                .into_any_element()
        } else if filtered_models.is_empty() {
            div()
                .py(px(24.0))
                .flex()
                .justify_center()
                .text_size(px(13.0))
                .text_color(cx.theme().muted_foreground)
                .child(s.t("未找到匹配的声音模型", "No matching voice models"))
                .into_any_element()
        } else {
            let primary = cx.theme().primary;
            let primary_soft = cx.theme().primary.alpha(if cx.theme().is_dark() {
                0.18
            } else {
                0.10
            });
            let hover_bg = cx.theme().list_hover;
            let border_color = cx.theme().border;
            let fg_color = cx.theme().foreground;
            let muted_fg = cx.theme().muted_foreground;

            div()
                .w_full()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(border_color)
                .bg(cx.theme().background)
                .overflow_hidden()
                .child(
                    div()
                        .id("model-list-scroll")
                        .h(px(148.0))
                        .w_full()
                        .overflow_y_scrollbar()
                        .child(
                            v_flex()
                                .p(px(5.0))
                                .gap(px(2.0))
                                .children(filtered_models.into_iter().map(|(idx, m)| {
                                    let pth_str = m.pth_path.to_string_lossy().to_string();
                                    let is_selected = pth_str == selected_path;
                                    let saved_pitch = self.config.pitch_for_model(Some(&pth_str));

                                    h_flex()
                                        .id(("model-item", idx))
                                        .w_full()
                                        .px(px(10.0))
                                        .py(px(6.0))
                                        .rounded(px(6.0))
                                        .cursor_pointer()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .bg(if is_selected {
                                            primary_soft
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .border_1()
                                        .border_color(if is_selected {
                                            primary
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .hover(move |st| if is_selected { st } else { st.bg(hover_bg) })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.select_model(pth_str.clone(), window, cx);
                                        }))
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div().w(px(16.0)).flex().justify_center().children(
                                                        is_selected.then(|| {
                                                            Icon::new(IconName::Check)
                                                                .size(px(13.0))
                                                                .text_color(primary)
                                                        }),
                                                    ),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(13.0))
                                                        .font_weight(if is_selected {
                                                            FontWeight::MEDIUM
                                                        } else {
                                                            FontWeight::NORMAL
                                                        })
                                                        .text_color(if is_selected {
                                                            primary
                                                        } else {
                                                            fg_color
                                                        })
                                                        .child(m.display_name.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(muted_fg)
                                                .child(if saved_pitch > 0 {
                                                    format!("+{saved_pitch}")
                                                } else {
                                                    format!("{saved_pitch}")
                                                }),
                                        )
                                })),
                        ),
                )
                .into_any_element()
        };

        let mut pitch_tabs = TabBar::new("pitch-presets")
            .segmented()
            .small()
            .children(presets.into_iter().map(|(_, label)| Tab::new().label(label)))
            .on_click(cx.listener(move |this, ix: &usize, window, cx| {
                let vals = [-12, -6, 0, 6, 12];
                if let Some(&val) = vals.get(*ix) {
                    this.set_pitch(val, window, cx);
                }
            }));
        if let Some(ix) = preset_idx {
            pitch_tabs = pitch_tabs.selected_index(ix);
        }

        GroupBox::new().outline().child(
            v_flex()
                .w_full()
                .gap(px(12.0))
                // Header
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
                                        .text_color(cx.theme().foreground)
                                        .child(s.t("选择声音模型", "Voice Model")),
                                )
                                .child(
                                    Tag::secondary().outline().xsmall().child(if s.is_zh() {
                                        format!("{} 个可用", self.models.len())
                                    } else {
                                        format!("{} available", self.models.len())
                                    }),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    Button::new("home-open-models-dir")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::FolderOpen)
                                        .label(s.t("打开目录", "Folder"))
                                        .on_click(cx.listener(|this, _, _, _| {
                                            this.open_models_folder();
                                        })),
                                )
                                .child(
                                    Button::new("home-rescan-models")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::RefreshCw)
                                        .label(s.t("刷新", "Refresh"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.rescan_models(window, cx);
                                        })),
                                ),
                        ),
                )
                // Live Search Input for 61+ models
                .children((!self.models.is_empty()).then(|| {
                    Input::new(&self.model_search_input)
                        .small()
                        .cleanable(true)
                        .prefix(
                            Icon::new(IconName::Search)
                                .size(px(14.0))
                                .text_color(cx.theme().muted_foreground),
                        )
                }))
                .child(model_list)
                .child(Separator::horizontal())
                // Pitch control section
                .child(
                    v_flex()
                        .gap(px(10.0))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(cx.theme().foreground)
                                                .child(s.t(
                                                    "声音高低（自动按模型记住）",
                                                    "Voice Pitch (saved per model)",
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(cx.theme().muted_foreground)
                                                .child(s.t(
                                                    "同性别选 0，男变女一般选 +6 或 +12，女变男选 -6 或 -12",
                                                    "0 for same gender, +6/+12 male→female, -6/-12 female→male",
                                                )),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            Button::new("pitch-dec")
                                                .outline()
                                                .xsmall()
                                                .compact()
                                                .label("−")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    let v = this.current_pitch();
                                                    this.set_pitch(v - 1, window, cx);
                                                })),
                                        )
                                        .child(
                                            Tag::primary().outline().small().child(if pitch > 0 {
                                                format!("+{pitch}")
                                            } else {
                                                format!("{pitch}")
                                            }),
                                        )
                                        .child(
                                            Button::new("pitch-inc")
                                                .outline()
                                                .xsmall()
                                                .compact()
                                                .label("+")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    let v = this.current_pitch();
                                                    this.set_pitch(v + 1, window, cx);
                                                })),
                                        ),
                                ),
                        )
                        .child(Slider::new(&self.pitch_slider))
                        .child(pitch_tabs),
                ),
        )
    }

    fn render_noise_filter_section(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        let level_ratio = ((self.telemetry.rms_db + 80.0) / 80.0).clamp(0.0, 1.0);
        let gate_ratio = ((self.config.threshold_db + 80.0) / 80.0).clamp(0.0, 1.0);

        GroupBox::new().outline().child(
            v_flex()
                .w_full()
                .gap(px(12.0))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(s.t("屏蔽呼吸与背景杂音", "Noise & Breath Filter")),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(s.t(
                                            "不说话时拖动下方门限滑块，把红线移到音量条右侧一点即可静音杂音",
                                            "Drag the gate slider just right of your idle noise level to mute breath & background sound",
                                        )),
                                ),
                        )
                        .child(
                            Switch::new("toggle-vad")
                                .checked(self.config.vad_enabled)
                                .small()
                                .label(s.t("只传人声", "Voice Only"))
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.set_vad_enabled(*checked, cx);
                                })),
                        ),
                )
                // Live audio meter with gate threshold marker
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(14.0))
                        .rounded_full()
                        .bg(cx.theme().muted)
                        .border_1()
                        .border_color(cx.theme().border)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(level_ratio))
                                .bg(if self.telemetry.gated {
                                    cx.theme().muted_foreground.alpha(0.5)
                                } else {
                                    cx.theme().success
                                }),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(relative(gate_ratio))
                                .w(px(3.0))
                                .bg(cx.theme().danger),
                        ),
                )
                // Draggable gpui-kit Slider for Noise Gate Threshold
                .child(Slider::new(&self.gate_slider))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .text_size(px(12.0))
                        .text_color(cx.theme().muted_foreground)
                        .child(if s.is_zh() {
                            format!(
                                "当前音量 {:.0} dB · 门限 {:.0} dB",
                                self.telemetry.rms_db, self.config.threshold_db
                            )
                        } else {
                            format!(
                                "Level {:.0} dB · Gate {:.0} dB",
                                self.telemetry.rms_db, self.config.threshold_db
                            )
                        })
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    Button::new("gate-dec")
                                        .ghost()
                                        .xsmall()
                                        .label(s.t("调松 -2dB", "Softer -2dB"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let v = this.config.threshold_db - 2.0;
                                            this.set_threshold_db(v, window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("gate-inc")
                                        .ghost()
                                        .xsmall()
                                        .label(s.t("调严 +2dB", "Stricter +2dB"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let v = this.config.threshold_db + 2.0;
                                            this.set_threshold_db(v, window, cx);
                                        })),
                                ),
                        ),
                ),
        )
    }
}
