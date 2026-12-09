use crate::config::{F0Method, LatencyMode};
use crate::i18n::Strings;
use crate::ui::app_view::EasyRvcApp;
use crate::ui::spectrum::{
    ActionTone, Spectrum, StatusTone, action_button, hairline, segmented_picker, spectrum_slider,
    status_badge, surface_card,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px};

impl EasyRvcApp {
    pub(super) fn render_engine_defaults_card(
        &self,
        s: Strings,
        sp: Spectrum,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let algo_idx = match self.config.f0_method {
            F0Method::Fcpe => 0,
            F0Method::Rmvpe => 1,
        };
        let latency_idx = match self.config.latency_mode {
            LatencyMode::Fast => 0,
            LatencyMode::Balanced => 1,
            LatencyMode::Quality => 2,
        };
        let sim_pct = (self.current_index_rate() * 100.0).round() as i32;

        let latency_guide = match self.config.latency_mode {
            LatencyMode::Fast => s.t(
                "极速 160ms（处理间隔预设）：延迟最低、跟嘴最快，适合游戏开黑与实时互动，需要较好显卡。",
                "Fast 160ms preset: lowest latency for gaming and live banter; requires a faster GPU.",
            ),
            LatencyMode::Balanced => s.t(
                "均衡 280ms（处理间隔预设）：延迟与音质兼顾，适合日常语音聊天、连麦与直播（推荐默认）。",
                "Balanced 280ms preset: best balance of latency and voice quality for daily chat and streaming.",
            ),
            LatencyMode::Quality => s.t(
                "高质 440ms（处理间隔预设）：更长处理窗口、断句更平滑自然，适合录播或对音质要求更高的场景。",
                "Quality 440ms preset: longer processing window for smoother, more natural tone in recordings.",
            ),
        };

        let algo_col = v_flex()
            .flex_1()
            .flex_basis(px(0.0))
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
            ))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_muted)
                    .child(match self.config.f0_method {
                        F0Method::Fcpe => s.t(
                            "FCPE 响应更快、显存占用低，适合实时聊天开黑。",
                            "FCPE is faster with lower VRAM usage for live voice chat.",
                        ),
                        F0Method::Rmvpe => s.t(
                            "RMVPE 对转音与高音更准确，适合唱歌与情感表达。",
                            "RMVPE tracks pitch nuances better for singing and expressive speech.",
                        ),
                    }),
            );

        let latency_col = v_flex()
            .flex_1()
            .flex_basis(px(0.0))
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("音频处理间隔预设", "Audio Processing Interval Presets")),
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
            ))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_muted)
                    .child(latency_guide),
            );

        let pickers = if wide {
            h_flex()
                .w_full()
                .items_start()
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
                            .flex_wrap()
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
                    .child(spectrum_slider(
                        &self.index_rate_slider,
                        &self.index_rate_focus,
                        s.t("音色相似度", "Voice Similarity"),
                        sp,
                        true,
                        cx,
                    )),
            )
            .children(
                self.selected_model()
                    .filter(|model| model.index_path.is_none())
                    .map(|_| {
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(s.t(
                                "当前音色没有索引文件，此设置只对有索引的音色生效。",
                                "This setting applies to voices with an index file.",
                            ))
                    }),
            )
    }
}
