use crate::config::{CloseAction, F0Method, LatencyMode};
use crate::engine_bridge::EngineBridge;
use crate::i18n::{LanguageSetting, Strings};
use crate::runtime_setup::RuntimeBackend;
use crate::ui::app_view::EasyRvcApp;
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, StatusTone, action_button, button_semantics, hairline, pill_button,
    segmented_picker, spectrum_slider, status_badge, surface_card,
};
use crate::ui::theme::ThemeMode;
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Toggled, div, px,
};

const MODELSCOPE_URL: &str =
    "https://modelscope.cn/models/aihobbyist/RVC_Model_Collection/files";
const HUGGINGFACE_URL: &str =
    "https://huggingface.co/chaye741/RVC-Voice-Models/tree/main";

impl EasyRvcApp {
    pub fn render_settings_tab(
        &self,
        s: Strings,
        sp: Spectrum,
        inner_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let wide = inner_w >= 680.0;

        v_flex()
            .w_full()
            .gap(px(16.0))
            .pb(px(16.0))
            .child(
                v_flex()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(s.t("偏好设置", "Preferences")),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(s.t(
                                "管理模型与音效目录、推理引擎参数、虚拟声卡和界面外观",
                                "Manage folders, voice inference engine, virtual audio routing, and appearance",
                            )),
                    ),
            )
            .child(self.render_dir_and_links_card(s, sp, cx))
            .child(self.render_runtime_env_card(s, sp, cx))
            .child(self.render_engine_defaults_card(s, sp, wide, cx))
            .child(self.render_vbcable_and_mic_card(s, sp, wide, cx))
            .child(self.render_appearance_and_close_card(s, sp, wide, cx))
    }

    fn render_runtime_env_card(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let rt_ok = self.runtime_ready;
        let busy = self.runtime_setup.phase.is_busy();
        let current_py = EngineBridge::resolved_python_display();

        let all_backends = [
            RuntimeBackend::Cuda,
            RuntimeBackend::CudaLegacy,
            RuntimeBackend::Rocm,
            RuntimeBackend::Zluda,
            RuntimeBackend::Cpu,
        ];

        let mut backend_chips = div().flex().flex_wrap().gap(px(6.0));
        for (idx, backend) in all_backends.into_iter().enumerate() {
            let active = self.selected_runtime_backend == backend;
            let base_label = if s.is_zh() {
                backend.short_label()
            } else {
                backend.short_label_en()
            };
            let label = if backend == self.gpu_plan.recommended {
                if s.is_zh() {
                    format!("{base_label} · 推荐")
                } else {
                    format!("{base_label} · Recommended")
                }
            } else {
                base_label.to_string()
            };
            backend_chips = backend_chips.child(action_button(
                ("settings-rt-backend", idx),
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

        surface_card(sp)
            .gap(px(14.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(sp.text_primary)
                                    .child(s.t(
                                        "推理运行环境（显卡后端）",
                                        "AI Inference Runtime (GPU Backend)",
                                    )),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(8.0))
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
                                            s.t("推理环境已就绪", "Runtime Ready")
                                        } else if busy {
                                            s.t("正在自动配置...", "Installing...")
                                        } else {
                                            s.t("尚未配置推理环境", "Runtime Missing")
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(sp.text_muted)
                                            .child(self.gpu_plan.primary_gpu.clone()),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(8.0))
                            .child(action_button(
                                "settings-open-wizard",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::Sparkles),
                                s.t("初始化向导", "Setup Wizard"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.show_setup_wizard = true;
                                    cx.notify();
                                }),
                            ))
                            .child(if busy {
                                action_button(
                                    "settings-cancel-rt",
                                    sp,
                                    ActionTone::Soft,
                                    None,
                                    s.t("取消", "Cancel"),
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.cancel_runtime_install(cx);
                                    }),
                                )
                            } else {
                                pill_button(
                                    "settings-install-rt",
                                    sp,
                                    if rt_ok {
                                        PillTone::Secondary
                                    } else {
                                        PillTone::Accent
                                    },
                                    Some(IconName::Download),
                                    if rt_ok {
                                        s.t("切换 / 重装后端", "Switch / Reinstall")
                                    } else {
                                        s.t("一键自动配置", "Auto Install")
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.start_runtime_install(cx);
                                    }),
                                )
                            }),
                    ),
            )
            .child(backend_chips)
            .children(busy.then(|| {
                v_flex()
                    .w_full()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(sp.track_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui_kit::relative(
                                        self.runtime_setup.progress.clamp(0.05, 1.0),
                                    ))
                                    .rounded_full()
                                    .bg(sp.accent),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(sp.text_primary)
                            .child(self.runtime_setup.detail.clone()),
                    )
                    .children((!self.runtime_setup.last_log.is_empty()).then(|| {
                        div()
                            .w_full()
                            .overflow_hidden()
                            .text_size(px(11.0))
                            .text_color(sp.text_muted)
                            .child(self.runtime_setup.last_log.clone())
                    }))
            }))
            .children(self.runtime_setup.error.as_ref().map(|err| {
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(sp.negative_soft)
                    .text_size(px(12.0))
                    .text_color(sp.negative)
                    .child(err.clone())
            }))
            .children(current_py.map(|path| {
                div()
                    .w_full()
                    .overflow_hidden()
                    .text_size(px(11.0))
                    .text_color(sp.text_muted)
                    .child(if s.is_zh() {
                        format!("当前 Python 引擎：{path}")
                    } else {
                        format!("Active Python runtime: {path}")
                    })
            }))
    }

    fn render_dir_and_links_card(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        surface_card(sp)
            .gap(px(16.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(sp.text_primary)
                    .child(s.t("模型与音效目录", "Model & Sound Folders")),
            )
            // Models dir
            .child(
                v_flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(sp.text_secondary)
                            .child(if s.is_zh() {
                                format!(
                                    "声音模型目录（已发现 {} 个）",
                                    self.models.len()
                                )
                            } else {
                                format!(
                                    "Voice Models Folder ({} found)",
                                    self.models.len()
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .px(px(12.0))
                                    .h(px(34.0))
                                    .rounded(px(8.0))
                                    .bg(sp.layer_1)
                                    .border(px(0.5))
                                    .border_color(sp.border_subtle)
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_secondary)
                                    .child(self.config.models_dir.clone()),
                            )
                            .child(action_button(
                                "open-models-dir-settings",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::FolderOpen),
                                s.t("打开", "Open"),
                                false,
                                cx.listener(|this, _, _, _| {
                                    this.open_models_folder();
                                }),
                            ))
                            .child(pill_button(
                                "pick-models-dir",
                                sp,
                                PillTone::Accent,
                                None,
                                s.t("更换目录", "Browse"),
                                false,
                                cx.listener(|this, _, window, cx| {
                                    this.pick_models_folder(window, cx);
                                }),
                            )),
                    )
                    .child(
                        h_flex()
                            .pt(px(2.0))
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_muted)
                                    .child(s.t("推荐模型下载：", "Model Repositories:")),
                            )
                            .child(action_button(
                                "link-modelscope",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::ExternalLink),
                                s.t(
                                    "魔搭 ModelScope 模型库（国内直连）",
                                    "ModelScope RVC Collection",
                                ),
                                true,
                                cx.listener(|this, _, _, _| {
                                    this.open_external_link(MODELSCOPE_URL);
                                }),
                            ))
                            .child(action_button(
                                "link-huggingface",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::ExternalLink),
                                s.t("HuggingFace RVC 模型合集", "HuggingFace RVC Models"),
                                true,
                                cx.listener(|this, _, _, _| {
                                    this.open_external_link(HUGGINGFACE_URL);
                                }),
                            )),
                    ),
            )
            .child(hairline(sp))
            // Soundpad dir
            .child(
                v_flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(sp.text_secondary)
                            .child(if s.is_zh() {
                                format!("音效板目录（已扫描 {} 个音频文件）", self.sounds.len())
                            } else {
                                format!("Soundpad Audio Folder ({} clips)", self.sounds.len())
                            }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .px(px(12.0))
                                    .h(px(34.0))
                                    .rounded(px(8.0))
                                    .bg(sp.layer_1)
                                    .border(px(0.5))
                                    .border_color(sp.border_subtle)
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_secondary)
                                    .child(self.config.soundpad_dir.clone()),
                            )
                            .child(action_button(
                                "open-sounds-dir-settings",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::FolderOpen),
                                s.t("打开", "Open"),
                                false,
                                cx.listener(|this, _, _, _| {
                                    this.open_soundpad_folder();
                                }),
                            ))
                            .child(action_button(
                                "pick-sounds-dir",
                                sp,
                                ActionTone::Soft,
                                None,
                                s.t("更换目录", "Browse"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.pick_soundpad_folder(cx);
                                }),
                            )),
                    ),
            )
    }

    fn render_engine_defaults_card(
        &self,
        s: Strings,
        sp: Spectrum,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let algo_idx = match self.config.f0_method {
            F0Method::Fcpe => 0,
            F0Method::Rmvpe => 1,
        };
        let latency_idx = match self.config.latency_mode {
            LatencyMode::Fast => 0,
            LatencyMode::Balanced => 1,
            LatencyMode::Quality => 2,
        };
        let sim_pct = (self.config.index_rate * 100.0).round() as i32;

        let algo_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("音高提取算法", "Pitch Algorithm")),
            )
            .child(segmented_picker(
                "algo-segmented",
                sp,
                vec![
                    SharedString::from(s.t("FCPE（低延迟）", "FCPE (Fast)")),
                    SharedString::from(s.t("RMVPE（适合唱歌）", "RMVPE (Singing)")),
                ],
                Some(algo_idx),
                true,
                cx.listener(|this, ix: &usize, _, cx| {
                    let method = if *ix == 0 {
                        F0Method::Fcpe
                    } else {
                        F0Method::Rmvpe
                    };
                    this.set_f0_method(method, cx);
                }),
            ));

        let latency_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("音频处理间隔", "Audio Processing Interval")),
            )
            .child(segmented_picker(
                "latency-segmented",
                sp,
                vec![
                    SharedString::from(s.t("极速 160ms", "Fast 160ms")),
                    SharedString::from(s.t("均衡 280ms", "Balanced 280ms")),
                    SharedString::from(s.t("高质 440ms", "Quality 440ms")),
                ],
                Some(latency_idx),
                true,
                cx.listener(|this, ix: &usize, _, cx| {
                    let mode = match *ix {
                        0 => LatencyMode::Fast,
                        1 => LatencyMode::Balanced,
                        _ => LatencyMode::Quality,
                    };
                    this.set_latency_mode(mode, cx);
                }),
            ));

        let pickers = if wide {
            h_flex()
                .w_full()
                .gap(px(16.0))
                .child(algo_col)
                .child(latency_col)
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap(px(14.0))
                .child(algo_col)
                .child(latency_col)
                .into_any_element()
        };

        surface_card(sp)
            .gap(px(16.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(s.t("声音算法与延迟", "Voice Engine & Latency")),
                    )
                    .child(action_button(
                        "btn-reset-engine-defaults",
                        sp,
                        ActionTone::Soft,
                        Some(IconName::RotateCcw),
                        s.t("恢复推荐默认", "Reset Defaults"),
                        true,
                        cx.listener(|this, _, window, cx| {
                            this.reset_engine_defaults(window, cx);
                        }),
                    )),
            )
            .child(pickers)
            .child(hairline(sp))
            .child(
                v_flex()
                    .gap(px(8.0))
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
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(sp.text_secondary)
                                            .child(s.t(
                                                "音色相似度（Index 特征融合）",
                                                "Voice Similarity (Index Blend)",
                                            )),
                                    )
                                    .child(status_badge(
                                        sp,
                                        StatusTone::Accent,
                                        false,
                                        format!("{sim_pct}%"),
                                    )),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(action_button(
                                        "sim-0",
                                        sp,
                                        if sim_pct == 0 {
                                            ActionTone::Selected
                                        } else {
                                            ActionTone::Soft
                                        },
                                        None,
                                        s.t("自然 0%", "0%"),
                                        true,
                                        cx.listener(|this, _, window, cx| {
                                            this.set_index_rate(0.0, window, cx);
                                        }),
                                    ))
                                    .child(action_button(
                                        "sim-50",
                                        sp,
                                        if sim_pct == 50 {
                                            ActionTone::Selected
                                        } else {
                                            ActionTone::Soft
                                        },
                                        None,
                                        s.t("均衡 50%", "50%"),
                                        true,
                                        cx.listener(|this, _, window, cx| {
                                            this.set_index_rate(0.5, window, cx);
                                        }),
                                    ))
                                    .child(action_button(
                                        "sim-75",
                                        sp,
                                        if sim_pct == 75 {
                                            ActionTone::Selected
                                        } else {
                                            ActionTone::Soft
                                        },
                                        None,
                                        s.t("极像 75%", "75%"),
                                        true,
                                        cx.listener(|this, _, window, cx| {
                                            this.set_index_rate(0.75, window, cx);
                                        }),
                                    )),
                            ),
                    )
                    .child(spectrum_slider(&self.index_rate_slider, &self.index_rate_focus, s.t("音色相似度", "Voice Similarity"), sp, true, cx)),
            )
            .children(self.selected_model().filter(|model| model.index_path.is_none()).map(|_| {
                div().text_size(px(12.0)).text_color(sp.text_muted).child(s.t(
                    "当前音色没有索引文件，此设置只对有索引的音色生效。",
                    "This setting applies to voices with an index file.",
                ))
            }))
    }

    fn render_vbcable_and_mic_card(
        &self,
        s: Strings,
        sp: Spectrum,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let vb_ok = self.audio_env.has_vbcable();
        let mics = self.audio_env.physical_mics();
        let preferred = self.config.preferred_input_device.clone();

        // Build unified mic choices: Auto + detected physical mics
        let mut mic_choices: Vec<(Option<String>, String)> =
            vec![(None, s.t("自动跟随系统默认麦克风", "Auto-follow System Default").into())];
        for dev in mics {
            mic_choices.push((Some(dev.name.clone()), dev.name.clone()));
        }

        let mic_cols: usize = if wide && mic_choices.len() > 2 { 2 } else { 1 };
        let mut mic_grid = v_flex().w_full().gap(px(8.0));
        let indexed_mics: Vec<(usize, (Option<String>, String))> =
            mic_choices.into_iter().enumerate().collect();

        for chunk in indexed_mics.chunks(mic_cols) {
            let mut row = h_flex().w_full().gap(px(8.0));
            for (idx, (val, label)) in chunk {
                let is_active = preferred == *val;
                let val_clone = val.clone();
                let bg = if is_active {
                    sp.accent_soft
                } else {
                    sp.layer_1
                };
                let hover_bg = if is_active {
                    sp.accent_soft
                } else {
                    sp.control_bg
                };

                let mut item = h_flex()
                    .id(("mic-option", *idx))
                    .flex_1()
                    .min_w_0()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(px(9.0))
                    .bg(bg)
                    .hover(move |st| st.bg(hover_bg))
                    .cursor_pointer()
                    .items_center()
                    .gap(px(10.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.config.preferred_input_device = val_clone.clone();
                        this.config.save();
                        if this.enabled {
                            this.banner_notice = Some((s.t(
                                "麦克风将在下次开启变声时切换。",
                                "The new microphone will be used the next time you start voice changing.",
                            ).into(), false));
                        }
                        cx.notify();
                    }));

                item = if is_active {
                    item.border(px(0.5)).border_color(sp.accent)
                } else {
                    item.border(px(0.5)).border_color(sp.border_subtle)
                };

                let radio = div()
                    .size(px(15.0))
                    .rounded_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border(px(0.5))
                    .border_color(if is_active {
                        sp.accent
                    } else {
                        sp.border_strong
                    })
                    .children(is_active.then(|| {
                        div().size(px(7.0)).rounded_full().bg(sp.accent)
                    }));

                row = row.child(
                    button_semantics(item, sp, label.clone())
                        .aria_toggled(if is_active { Toggled::True } else { Toggled::False })
                        .child(radio).child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .font_weight(if is_active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if is_active {
                                sp.accent_text
                            } else {
                                sp.text_primary
                            })
                            .child(label.clone()),
                    ),
                );
            }
            for _ in chunk.len()..mic_cols {
                row = row.child(div().flex_1().min_w_0());
            }
            mic_grid = mic_grid.child(row);
        }

        surface_card(sp)
            .gap(px(16.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(sp.text_primary)
                                    .child(s.t("虚拟声卡与麦克风", "Virtual Audio & Microphone")),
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
                                    s.t("VB-CABLE 虚拟声卡已就绪", "VB-CABLE is ready")
                                } else {
                                    s.t("尚未安装 VB-CABLE", "VB-CABLE not installed")
                                },
                            )),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(8.0))
                            .child(action_button(
                                "btn-refresh-audio",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::RefreshCw),
                                s.t("刷新", "Refresh"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.refresh_devices(cx);
                                }),
                            ))
                            .when(vb_ok, |row| {
                                row.child(action_button(
                                    "btn-organize-vbcable",
                                    sp,
                                    ActionTone::Soft,
                                    Some(IconName::Sparkles),
                                    s.t("优化命名/隐藏16ch", "Clean Up Names"),
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.trigger_vbcable_organize(cx);
                                    }),
                                ))
                            })
                            .child(pill_button(
                                "btn-install-vbcable",
                                sp,
                                if vb_ok {
                                    PillTone::Secondary
                                } else {
                                    PillTone::Accent
                                },
                                None,
                                if vb_ok {
                                    s.t("重装驱动", "Reinstall")
                                } else {
                                    s.t("一键安装 VB-CABLE", "Install VB-CABLE")
                                },
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.trigger_vbcable_install(cx);
                                }),
                            )),
                    ),
            )
            .child(hairline(sp))
            .child(
                v_flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(sp.text_secondary)
                            .child(s.t("输入物理麦克风", "Physical Microphone Input")),
                    )
                    .child(mic_grid),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_muted)
                    .child(s.t(
                        "虚拟声卡驱动由 VB-Audio Software (vb-audio.com) 提供（Donationware）。",
                        "Virtual driver by VB-Audio Software (vb-audio.com, Donationware).",
                    )),
            )
    }

    fn render_appearance_and_close_card(
        &self,
        s: Strings,
        sp: Spectrum,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme_idx = match self.config.theme_mode {
            ThemeMode::System => 0,
            ThemeMode::Light => 1,
            ThemeMode::Dark => 2,
        };
        let lang_idx = match self.config.language {
            LanguageSetting::Auto => 0,
            LanguageSetting::ZhCn => 1,
            LanguageSetting::EnUs => 2,
        };
        let close_idx = match self.config.close_action {
            CloseAction::Ask => 0,
            CloseAction::MinimizeToTray => 1,
            CloseAction::Exit => 2,
        };

        let theme_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("界面主题", "Theme")),
            )
            .child(segmented_picker(
                "theme-segmented",
                sp,
                vec![
                    SharedString::from(s.t("跟随系统", "System")),
                    SharedString::from(s.t("浅色", "Light")),
                    SharedString::from(s.t("深色", "Dark")),
                ],
                Some(theme_idx),
                true,
                cx.listener(|this, ix: &usize, window, cx| {
                    let mode = match *ix {
                        0 => ThemeMode::System,
                        1 => ThemeMode::Light,
                        _ => ThemeMode::Dark,
                    };
                    this.set_theme_mode(mode, window, cx);
                }),
            ));

        let lang_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("界面语言", "Language")),
            )
            .child(segmented_picker(
                "lang-segmented",
                sp,
                vec![
                    SharedString::from(s.t("自动", "Auto")),
                    SharedString::from("简体中文"),
                    SharedString::from("English"),
                ],
                Some(lang_idx),
                true,
                cx.listener(|this, ix: &usize, window, cx| {
                    let lang = match *ix {
                        0 => LanguageSetting::Auto,
                        1 => LanguageSetting::ZhCn,
                        _ => LanguageSetting::EnUs,
                    };
                    this.set_language(lang, window, cx);
                }),
            ));

        let close_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("关闭窗口时", "When Closing Window")),
            )
            .child(segmented_picker(
                "close-segmented",
                sp,
                vec![
                    SharedString::from(s.t("每次询问", "Ask")),
                    SharedString::from(s.t("收进托盘", "Tray")),
                    SharedString::from(s.t("直接退出", "Exit")),
                ],
                Some(close_idx),
                true,
                cx.listener(|this, ix: &usize, _, cx| {
                    this.config.close_action = match *ix {
                        0 => CloseAction::Ask,
                        1 => CloseAction::MinimizeToTray,
                        _ => CloseAction::Exit,
                    };
                    this.config.save();
                    cx.notify();
                }),
            ));

        let controls = if wide {
            h_flex()
                .w_full()
                .gap(px(14.0))
                .child(theme_col)
                .child(lang_col)
                .child(close_col)
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap(px(14.0))
                .child(theme_col)
                .child(lang_col)
                .child(close_col)
                .into_any_element()
        };

        surface_card(sp)
            .gap(px(16.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(sp.text_primary)
                    .child(s.t("外观、语言与关闭行为", "Appearance, Language & Close")),
            )
            .child(controls)
    }
}
