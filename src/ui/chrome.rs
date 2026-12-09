use crate::config::LatencyMode;
use crate::engine_bridge::ModelLoadState;
use crate::i18n::Strings;
use crate::runtime_setup::SetupPhase;
use crate::ui::app_view::EasyRvcApp;
use crate::ui::spectrum::{
    STATUS_BAR_HEIGHT, Spectrum, StatusTone, button_semantics, hairline, icon_button, status_badge,
};
use crate::ui::state::{ActiveTab, SettingsSection};
use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Toggled, div, px,
};

impl EasyRvcApp {
    pub(super) fn render_sidebar(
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
                self.local_sfx_snap.playing
                    || self.telemetry.sfx_playing
                    || self.soundpad_app.is_some(),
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
            let expand_tip = s.t("展开侧栏", "Expand Sidebar").to_string();
            v_flex()
                .w_full()
                .items_center()
                .gap(px(8.0))
                .pt(px(14.0))
                .pb(px(10.0))
                .child(brand_badge)
                .child(
                    icon_button(
                        "sidebar-collapse-toggle",
                        sp,
                        s.t("展开侧栏", "Expand Sidebar"),
                        false,
                        true,
                        36.0,
                        Icon::new(IconName::PanelLeft)
                            .size(px(15.0))
                            .text_color(sp.text_muted),
                        cx.listener(|this, _, _, cx| {
                            this.sidebar_collapsed = Some(false);
                            cx.notify();
                        }),
                    )
                    .rounded(px(9.0))
                    .tooltip(move |window, cx| Tooltip::new(expand_tip.clone()).build(window, cx)),
                )
                .child(div().w_full().px(px(12.0)).pt(px(2.0)).child(hairline(sp)))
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
            .items_center()
            .px(px(10.0))
            .py(px(6.0))
            .gap(px(6.0));

        for (idx, (tab, icon, label, active_dot)) in nav_items.into_iter().enumerate() {
            let is_active = self.active_tab == tab;
            let item = if collapsed {
                let bg = if is_active {
                    sp.layer_2
                } else {
                    gpui_kit::transparent_black()
                };
                let icon_color = if is_active {
                    sp.accent
                } else {
                    sp.text_muted
                };
                let hover_bg = if is_active {
                    sp.layer_2
                } else {
                    sp.control_bg
                };
                let tip_label = label.to_string();

                let mut tile = div()
                    .id(("nav-rail", idx))
                    .relative()
                    .size(px(40.0))
                    .rounded(px(10.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(bg)
                    .cursor_pointer()
                    .hover(move |st| st.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_tab(tab, window, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            this.open_tab(tab, window, cx);
                        }
                    }));

                if is_active {
                    tile = tile.border(px(0.5)).border_color(sp.border_subtle);
                }

                button_semantics(tile, sp, label)
                    .aria_toggled(if is_active {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .tooltip(move |window, cx| Tooltip::new(tip_label.clone()).build(window, cx))
                    .child(Icon::new(icon).size(px(17.0)).text_color(icon_color))
                    .children(active_dot.then(|| {
                        div()
                            .absolute()
                            .top(px(7.0))
                            .right(px(7.0))
                            .size(px(6.5))
                            .rounded_full()
                            .bg(if voice_loading && tab == ActiveTab::Home {
                                sp.accent
                            } else {
                                sp.positive
                            })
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

                let mut row = h_flex()
                    .id(("nav-item", idx))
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
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_tab(tab, window, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            this.open_tab(tab, window, cx);
                        }
                    }));

                if is_active {
                    row = row.border(px(0.5)).border_color(sp.border_subtle);
                }

                button_semantics(row, sp, label)
                    .aria_toggled(if is_active {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .child(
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
            let swatch = self.config.color_scheme.swatch(is_dark);
            let palette_tip = if s.is_zh() {
                format!("配色方案：{}", self.config.color_scheme.label(s))
            } else {
                format!("Color Palette: {}", self.config.color_scheme.label(s))
            };
            let theme_label = if is_dark {
                s.t("切换到浅色", "Switch to Light")
            } else {
                s.t("切换到深色", "Switch to Dark")
            };
            let theme_tip = theme_label.to_string();
            let vb_label = if vb_ok {
                s.t("虚拟麦已就绪", "Virtual Mic Ready")
            } else {
                s.t("需安装 VB-CABLE", "Install VB-CABLE")
            };
            let vb_tip = vb_label.to_string();

            let palette_btn = div()
                .id("sidebar-palette-toggle")
                .size(px(36.0))
                .rounded(px(9.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(if self.show_palette_popover {
                    sp.layer_2
                } else {
                    sp.control_bg
                })
                .border(px(0.5))
                .border_color(if self.show_palette_popover {
                    sp.accent
                } else {
                    sp.border_subtle
                })
                .cursor_pointer()
                .hover(move |st| st.bg(sp.control_hover))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_palette_popover(window, cx);
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        this.toggle_palette_popover(window, cx);
                    }
                }))
                .child(div().size(px(11.0)).rounded_full().bg(swatch));

            let vb_btn = div()
                .id("sidebar-vb-dot")
                .relative()
                .size(px(36.0))
                .rounded(px(9.0))
                .bg(if vb_ok {
                    sp.positive_soft
                } else {
                    sp.notice_soft
                })
                .border(px(0.5))
                .border_color(if vb_ok { sp.positive } else { sp.notice })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_settings_section(SettingsSection::Microphone, cx);
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        this.open_settings_section(SettingsSection::Microphone, cx);
                    }
                }))
                .child(
                    Icon::new(IconName::Mic)
                        .size(px(14.0))
                        .text_color(if vb_ok { sp.positive } else { sp.notice }),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(6.0))
                        .right(px(6.0))
                        .size(px(6.0))
                        .rounded_full()
                        .bg(if vb_ok { sp.positive } else { sp.notice }),
                );

            v_flex()
                .w_full()
                .items_center()
                .px(px(10.0))
                .py(px(12.0))
                .gap(px(8.0))
                .border_t(px(0.5))
                .border_color(sp.border_subtle)
                .child(
                    button_semantics(palette_btn, sp, s.t("切换配色与外观", "Theme & Palette"))
                        .tooltip(move |window, cx| {
                            Tooltip::new(palette_tip.clone()).build(window, cx)
                        }),
                )
                .child(
                    icon_button(
                        "sidebar-theme-toggle",
                        sp,
                        theme_label,
                        false,
                        false,
                        36.0,
                        Icon::new(if is_dark {
                            IconName::Sun
                        } else {
                            IconName::Moon
                        })
                        .size(px(15.0))
                        .text_color(sp.text_primary),
                        cx.listener(|this, _, window, cx| {
                            this.toggle_quick_theme(window, cx);
                        }),
                    )
                    .rounded(px(9.0))
                    .border(px(0.5))
                    .border_color(sp.border_subtle)
                    .tooltip(move |window, cx| Tooltip::new(theme_tip.clone()).build(window, cx)),
                )
                .child(
                    button_semantics(vb_btn, sp, vb_label)
                        .tooltip(move |window, cx| Tooltip::new(vb_tip.clone()).build(window, cx)),
                )
        } else {
            let swatch = self.config.color_scheme.swatch(is_dark);
            let palette_btn = h_flex()
                .id("sidebar-palette-toggle")
                .flex_1()
                .min_w_0()
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .bg(if self.show_palette_popover {
                    sp.layer_2
                } else {
                    sp.control_bg
                })
                .border(px(0.5))
                .border_color(if self.show_palette_popover {
                    sp.accent
                } else {
                    sp.border_subtle
                })
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .cursor_pointer()
                .hover(move |st| st.bg(sp.control_hover))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_palette_popover(window, cx);
                }))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(7.0))
                        .min_w_0()
                        .child(div().size(px(10.0)).rounded_full().flex_shrink_0().bg(swatch))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(sp.text_primary)
                                .overflow_hidden()
                                .child(self.config.color_scheme.label(s)),
                        ),
                )
                .child(
                    Icon::new(IconName::Palette)
                        .size(px(13.0))
                        .text_color(sp.text_muted),
                );

            v_flex()
                .w_full()
                .px(px(12.0))
                .py(px(12.0))
                .gap(px(8.0))
                .border_t(px(0.5))
                .border_color(sp.border_subtle)
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap(px(6.0))
                        .child(button_semantics(
                            palette_btn,
                            sp,
                            s.t("配色方案", "Color Palette"),
                        ))
                        .child(icon_button(
                            "sidebar-theme-toggle",
                            sp,
                            if is_dark {
                                s.t("切换到浅色", "Switch to Light")
                            } else {
                                s.t("切换到深色", "Switch to Dark")
                            },
                            false,
                            false,
                            32.0,
                            Icon::new(if is_dark {
                                IconName::Sun
                            } else {
                                IconName::Moon
                            })
                            .size(px(14.0))
                            .text_color(sp.text_primary),
                            cx.listener(|this, _, window, cx| {
                                this.toggle_quick_theme(window, cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .id("sidebar-vb-status")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_settings_section(SettingsSection::Microphone, cx);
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

    pub(super) fn render_telemetry_bar(
        &self,
        s: Strings,
        sp: Spectrum,
        content_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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

        let is_failed =
            self.telemetry.model_load == ModelLoadState::Failed || self.telemetry.engine_crashed;
        let high_latency = self.telemetry.model_load == ModelLoadState::Ready
            && self.telemetry.latency_ms > 150.0;

        let runtime_phase = self.runtime_setup.phase;
        let infer_text = match self.telemetry.model_load {
            ModelLoadState::Ready if self.telemetry.latency_ms > 0.0 => {
                format!("{:.1} ms", self.telemetry.latency_ms)
            }
            ModelLoadState::Preparing => s.t("启动中", "Starting").into(),
            ModelLoadState::Loading => s.t("加载中", "Loading").into(),
            ModelLoadState::WarmingUp => s.t("预热中", "Warming").into(),
            ModelLoadState::Ready => s.t("就绪", "Ready").into(),
            ModelLoadState::Failed => s.t("引擎异常（查看日志）", "Engine Error (Logs)").into(),
            ModelLoadState::Idle if self.telemetry.engine_crashed => {
                s.t("引擎已退出（查看日志）", "Engine Exited (Logs)").into()
            }
            ModelLoadState::Idle if runtime_phase == SetupPhase::ScanningDisks => {
                s.t("全盘扫描环境中", "Scanning Disks").into()
            }
            ModelLoadState::Idle if runtime_phase == SetupPhase::CheckingLocal => {
                s.t("检测本地环境中", "Checking Local").into()
            }
            ModelLoadState::Idle if runtime_phase.is_installing() => {
                s.t("安装依赖中", "Installing Deps").into()
            }
            ModelLoadState::Idle if !self.runtime_ready => {
                s.t("待安装依赖", "Install Deps").into()
            }
            ModelLoadState::Idle => s.t("待机", "Idle").into(),
        };

        let runtime_chip_clickable =
            !is_failed && self.telemetry.model_load == ModelLoadState::Idle && !self.runtime_ready;

        let infer_color = if is_failed {
            sp.negative
        } else if high_latency {
            sp.notice
        } else if self.telemetry.model_load == ModelLoadState::Ready {
            sp.positive
        } else if runtime_phase.is_busy() {
            sp.accent
        } else if !self.runtime_ready {
            sp.notice
        } else {
            sp.text_secondary
        };

        let gpu_util = self.gpu_stats.gpu_util_pct;
        let gpu_color = if gpu_util >= 85.0 {
            sp.notice
        } else if gpu_util >= 1.0 {
            sp.positive
        } else {
            sp.text_muted
        };
        let gpu_text = format!("GPU {:.0}%", gpu_util);

        let status_dot_color = match self.telemetry.model_load {
            ModelLoadState::Ready => sp.positive,
            ModelLoadState::Failed => sp.negative,
            _ if self.telemetry.engine_crashed => sp.negative,
            _ if self.enabled => sp.accent,
            _ => sp.text_muted,
        };

        let quiet_metric = |icon: IconName, text: String| {
            h_flex()
                .items_center()
                .gap(px(4.0))
                .child(Icon::new(icon).size(px(11.0)).text_color(sp.text_muted))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(sp.text_muted)
                        .child(text),
                )
        };
        let sep = || div().w(px(0.5)).h(px(12.0)).bg(sp.border_subtle);

        let show_total_vram = content_w >= 780.0;

        let infer_chip = h_flex()
            .id("telemetry-infer-chip")
            .px(px(8.0))
            .h(px(22.0))
            .rounded(px(6.0))
            .bg(if is_failed {
                sp.negative_soft
            } else if high_latency {
                sp.notice_soft
            } else {
                sp.control_bg
            })
            .items_center()
            .gap(px(5.0))
            .when(is_failed, |el| {
                el.cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_engine_logs(window, cx);
                    }))
            })
            .when(runtime_chip_clickable, |el| {
                el.cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_settings_section(SettingsSection::Runtime, cx);
                    }))
            })
            .child(Icon::new(IconName::Clock).size(px(11.5)).text_color(infer_color))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if is_failed || high_latency {
                        infer_color
                    } else {
                        sp.text_primary
                    })
                    .child(infer_text),
            );

        let gpu_chip = h_flex()
            .px(px(8.0))
            .h(px(22.0))
            .rounded(px(6.0))
            .bg(sp.control_bg)
            .items_center()
            .gap(px(5.0))
            .child(Icon::new(IconName::Zap).size(px(11.5)).text_color(gpu_color))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(sp.text_primary)
                    .child(gpu_text),
            );

        h_flex()
            .w_full()
            .h(px(STATUS_BAR_HEIGHT))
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
                    .child(
                        div()
                            .size(px(7.0))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(status_dot_color),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(sp.text_secondary)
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
                    .gap(px(8.0))
                    .child(quiet_metric(IconName::Cpu, model_vram_text))
                    .children(show_total_vram.then(|| sep()))
                    .children(
                        show_total_vram.then(|| quiet_metric(IconName::Gauge, total_vram_text)),
                    )
                    .child(sep())
                    .child(infer_chip)
                    .child(gpu_chip),
            )
    }
}
