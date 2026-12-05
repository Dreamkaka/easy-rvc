use crate::config::{CloseAction, F0Method, LatencyMode};
use crate::i18n::{LanguageSetting, Strings};
use crate::ui::app_view::EasyRvcApp;
use crate::ui::theme::{Palette, ThemeMode};
use gpui::prelude::FluentBuilder;
use gpui::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled,
};

const MODELSCOPE_URL: &str =
    "https://modelscope.cn/models/aihobbyist/RVC_Model_Collection/files";
const HUGGINGFACE_URL: &str =
    "https://huggingface.co/chaye741/RVC-Voice-Models/tree/main";

impl EasyRvcApp {
    pub fn render_settings_tab(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(self.render_dir_and_links_card(p, s, cx))
            .child(self.render_engine_defaults_card(p, s, cx))
            .child(self.render_vbcable_and_mic_card(p, s, cx))
            .child(self.render_appearance_and_close_card(p, s, cx))
    }

    fn render_dir_and_links_card(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_card)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .text_size(px(15.0))
                    .text_color(p.text_primary)
                    .child(s.t("模型与音效目录", "Model & Sound Folders")),
            )
            // Models dir
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(p.text_secondary)
                            .child(if s.is_zh() {
                                format!(
                                    "声音模型目录（已扫描 {} 个 · 自动兼容 48k / 40k / 32k 模型）",
                                    self.models.len()
                                )
                            } else {
                                format!(
                                    "Voice Models Folder ({} found · auto-supports 48k / 40k / 32k)",
                                    self.models.len()
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .px(px(10.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.bg_input)
                                    .border_1()
                                    .border_color(p.border)
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .child(self.config.models_dir.clone()),
                            )
                            .child(
                                div()
                                    .id("open-models-dir-settings")
                                    .px(px(11.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.bg_subtle)
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .cursor_pointer()
                                    .hover(|st| st.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.open_models_folder();
                                    }))
                                    .child(s.t("打开", "Open")),
                            )
                            .child(
                                div()
                                    .id("pick-models-dir")
                                    .px(px(12.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.accent)
                                    .text_size(px(12.0))
                                    .text_color(p.accent_fg)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pick_models_folder(cx);
                                    }))
                                    .child(s.t("更换目录", "Browse")),
                            ),
                    )
                    // Recommended downloadable model collections (clickable hyperlinks)
                    .child(
                        div()
                            .pt(px(4.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(14.0))
                            .text_size(px(12.0))
                            .child(
                                div()
                                    .text_color(p.text_muted)
                                    .child(s.t("推荐模型下载：", "Recommended Models:")),
                            )
                            .child(
                                div()
                                    .id("link-modelscope")
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded(px(6.0))
                                    .bg(p.accent_soft)
                                    .border_1()
                                    .border_color(p.accent)
                                    .cursor_pointer()
                                    .text_color(if p.is_dark { p.text_primary } else { p.accent })
                                    .hover(|st| st.bg(p.accent).text_color(p.accent_fg))
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.open_external_link(MODELSCOPE_URL);
                                    }))
                                    .child(s.t(
                                        "↗ 魔搭 ModelScope 模型库（国内直连）",
                                        "↗ ModelScope RVC Collection",
                                    )),
                            )
                            .child(
                                div()
                                    .id("link-huggingface")
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded(px(6.0))
                                    .bg(p.accent_soft)
                                    .border_1()
                                    .border_color(p.accent)
                                    .cursor_pointer()
                                    .text_color(if p.is_dark { p.text_primary } else { p.accent })
                                    .hover(|st| st.bg(p.accent).text_color(p.accent_fg))
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.open_external_link(HUGGINGFACE_URL);
                                    }))
                                    .child(s.t(
                                        "↗ HuggingFace RVC 模型合集",
                                        "↗ HuggingFace RVC Voice Models",
                                    )),
                            ),
                    ),
            )
            .child(div().h(px(1.0)).w_full().bg(p.border))
            // Soundpad dir
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(p.text_secondary)
                            .child(if s.is_zh() {
                                format!("音效板目录（已扫描 {} 个音频文件）", self.sounds.len())
                            } else {
                                format!("Soundpad Audio Folder ({} clips)", self.sounds.len())
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .px(px(10.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.bg_input)
                                    .border_1()
                                    .border_color(p.border)
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .child(self.config.soundpad_dir.clone()),
                            )
                            .child(
                                div()
                                    .id("open-sounds-dir-settings")
                                    .px(px(11.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.bg_subtle)
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .cursor_pointer()
                                    .hover(|st| st.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.open_soundpad_folder();
                                    }))
                                    .child(s.t("打开", "Open")),
                            )
                            .child(
                                div()
                                    .id("pick-sounds-dir")
                                    .px(px(12.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(p.bg_subtle)
                                    .text_size(px(12.0))
                                    .text_color(p.text_primary)
                                    .cursor_pointer()
                                    .hover(|st| st.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pick_soundpad_folder(cx);
                                    }))
                                    .child(s.t("更换目录", "Browse")),
                            ),
                    ),
            )
    }

    fn render_engine_defaults_card(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let algos = [
            (F0Method::Fcpe, s.t("FCPE（推荐 · 低延迟）", "FCPE (Recommended · Fast)")),
            (F0Method::Rmvpe, s.t("RMVPE（唱歌/高音更稳）", "RMVPE (Singing / Stable)")),
        ];
        let latencies = [
            (LatencyMode::Fast, s.t("极速 (~160ms)", "Fast (~160ms)")),
            (LatencyMode::Balanced, s.t("均衡 (推荐 ~280ms)", "Balanced (Rec. ~280ms)")),
            (LatencyMode::Quality, s.t("高音质 (~440ms)", "Quality (~440ms)")),
        ];
        let similarities = [
            (0.0f32, s.t("自然 (0%)", "Natural (0%)")),
            (0.5f32, s.t("均衡 (推荐 50%)", "Balanced (50%)")),
            (0.75f32, s.t("极像 (75%)", "Strong (75%)")),
        ];

        div()
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_card)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .text_color(p.text_primary)
                                    .child(s.t("声音算法与延迟（默认已调优）", "Voice Engine & Latency Defaults")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .child(s.t(
                                        "普通用户保持推荐默认即可；如果觉得有延迟可切到「极速」",
                                        "Defaults work great out of the box; switch to Fast for lower delay",
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("btn-reset-engine-defaults")
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .hover(|st| st.text_color(p.text_primary))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reset_engine_defaults(cx);
                            }))
                            .child(s.t("恢复推荐默认", "Reset Defaults")),
                    ),
            )
            // Algorithm segmented control
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child(s.t("音高提取算法", "Pitch Algorithm")),
                    )
                    .child(
                        div()
                            .p(px(3.0))
                            .rounded(px(9.0))
                            .bg(p.bg_subtle)
                            .flex()
                            .gap(px(2.0))
                            .children(algos.into_iter().map(|(method, label)| {
                                let active = self.config.f0_method == method;
                                div()
                                    .id(("algo-opt", method as usize))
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
                                        this.set_f0_method(method, cx);
                                    }))
                                    .child(label)
                            })),
                    ),
            )
            // Latency preset segmented control
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child(s.t("响应速度（算法延迟）", "Response Speed (Latency)")),
                    )
                    .child(
                        div()
                            .p(px(3.0))
                            .rounded(px(9.0))
                            .bg(p.bg_subtle)
                            .flex()
                            .gap(px(2.0))
                            .children(latencies.into_iter().map(|(mode, label)| {
                                let active = self.config.latency_mode == mode;
                                div()
                                    .id(("settings-latency", mode as usize))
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
                                        this.set_latency_mode(mode, cx);
                                    }))
                                    .child(label)
                            })),
                    ),
            )
            // Similarity / Index rate segmented control
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child(s.t("音色相似度（Index 特征融合）", "Voice Similarity (Index Blend)")),
                    )
                    .child(
                        div()
                            .p(px(3.0))
                            .rounded(px(9.0))
                            .bg(p.bg_subtle)
                            .flex()
                            .gap(px(2.0))
                            .children(similarities.into_iter().enumerate().map(|(i, (val, label))| {
                                let active = (self.config.index_rate - val).abs() < 0.12;
                                div()
                                    .id(("sim-opt", i))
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
                                        this.set_index_rate(val, cx);
                                    }))
                                    .child(label)
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(p.text_muted)
                    .child(s.t(
                        "默认参数：切片 280ms · 平滑衔接 80ms · 上下文 500ms · 48k / 40k / 32k 自动重采样",
                        "Defaults: 280ms chunk · 80ms crossfade · 500ms context · auto 48k/40k/32k resample",
                    )),
            )
    }

    fn render_vbcable_and_mic_card(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let vb_ok = self.audio_env.has_vbcable();
        let mics = self.audio_env.physical_mics();
        let preferred = self.config.preferred_input_device.clone();

        div()
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_card)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .text_color(p.text_primary)
                                    .child(s.t("虚拟声卡与麦克风", "Virtual Audio & Microphone")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(if vb_ok { p.success } else { p.warning })
                                    .child(if vb_ok {
                                        s.t("VB-CABLE 虚拟声卡已就绪", "VB-CABLE is ready")
                                    } else {
                                        s.t(
                                            "尚未安装 VB-CABLE，点击右侧一键安装",
                                            "VB-CABLE not installed yet",
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("btn-refresh-audio")
                                    .px(px(11.0))
                                    .py(px(6.0))
                                    .rounded(px(8.0))
                                    .bg(p.bg_subtle)
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .cursor_pointer()
                                    .hover(|st| st.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_devices(cx);
                                    }))
                                    .child(s.t("刷新", "Refresh")),
                            )
                            .when(vb_ok, |row| {
                                row.child(
                                    div()
                                        .id("btn-organize-vbcable")
                                        .px(px(11.0))
                                        .py(px(6.0))
                                        .rounded(px(8.0))
                                        .bg(p.accent_soft)
                                        .border_1()
                                        .border_color(p.accent)
                                        .text_size(px(12.0))
                                        .text_color(if p.is_dark { p.text_primary } else { p.accent })
                                        .cursor_pointer()
                                        .hover(|st| st.bg(p.accent).text_color(p.accent_fg))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.trigger_vbcable_organize(cx);
                                        }))
                                        .child(s.t("优化命名/隐藏16ch", "Clean Up Names")),
                                )
                            })
                            .child(
                                div()
                                    .id("btn-install-vbcable")
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(8.0))
                                    .bg(if vb_ok { p.bg_subtle } else { p.accent })
                                    .text_size(px(12.0))
                                    .text_color(if vb_ok { p.text_secondary } else { p.accent_fg })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_vbcable_install(cx);
                                    }))
                                    .child(if vb_ok {
                                        s.t("重装驱动", "Reinstall")
                                    } else {
                                        s.t("一键安装 VB-CABLE", "Install VB-CABLE")
                                    }),
                            ),
                    ),
            )
            .child(div().h(px(1.0)).w_full().bg(p.border))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child(s.t(
                                "使用哪支物理麦克风（默认自动选当前系统麦）",
                                "Physical Microphone (auto-follows system default)",
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.0))
                            .child({
                                let active = preferred.is_none();
                                div()
                                    .id("mic-auto")
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(px(7.0))
                                    .cursor_pointer()
                                    .text_size(px(12.0))
                                    .bg(if active { p.accent } else { p.bg_subtle })
                                    .text_color(if active {
                                        p.accent_fg
                                    } else {
                                        p.text_secondary
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.preferred_input_device = None;
                                        this.config.save();
                                        cx.notify();
                                    }))
                                    .child(s.t("自动跟随", "Auto"))
                            })
                            .children(mics.into_iter().enumerate().map(|(idx, dev)| {
                                let name = dev.name.clone();
                                let active = preferred.as_deref() == Some(name.as_str());
                                div()
                                    .id(("mic-dev", idx))
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(px(7.0))
                                    .cursor_pointer()
                                    .text_size(px(12.0))
                                    .bg(if active { p.accent } else { p.bg_subtle })
                                    .text_color(if active {
                                        p.accent_fg
                                    } else {
                                        p.text_secondary
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.config.preferred_input_device = Some(name.clone());
                                        this.config.save();
                                        cx.notify();
                                    }))
                                    .child(dev.name.clone())
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(p.text_muted)
                    .child(s.t(
                        "虚拟声卡驱动由 VB-Audio Software (vb-audio.com) 提供（Donationware）。",
                        "Virtual driver by VB-Audio Software (vb-audio.com, Donationware).",
                    )),
            )
    }

    fn render_appearance_and_close_card(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let themes = [
            (ThemeMode::System, s.t("跟随系统", "System")),
            (ThemeMode::Light, s.t("浅色", "Light")),
            (ThemeMode::Dark, s.t("深色", "Dark")),
        ];
        let langs = [
            (LanguageSetting::Auto, s.t("自动", "Auto")),
            (LanguageSetting::ZhCn, "简体中文"),
            (LanguageSetting::EnUs, "English"),
        ];
        let closes = [
            (CloseAction::Ask, s.t("每次询问", "Ask")),
            (CloseAction::MinimizeToTray, s.t("收进托盘", "Tray")),
            (CloseAction::Exit, s.t("直接退出", "Exit")),
        ];

        div()
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_card)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .text_size(px(15.0))
                    .text_color(p.text_primary)
                    .child(s.t("外观、语言与关闭行为", "Appearance, Language & Close")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .child(s.t("界面主题", "Theme")),
                            )
                            .child(
                                div()
                                    .p(px(3.0))
                                    .rounded(px(9.0))
                                    .bg(p.bg_subtle)
                                    .flex()
                                    .gap(px(2.0))
                                    .children(themes.into_iter().map(|(mode, label)| {
                                        let active = self.config.theme_mode == mode;
                                        div()
                                            .id(("theme-opt", mode as usize))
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
                                                this.set_theme_mode(mode, cx);
                                            }))
                                            .child(label)
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .child(s.t("语言 (i18n)", "Language")),
                            )
                            .child(
                                div()
                                    .p(px(3.0))
                                    .rounded(px(9.0))
                                    .bg(p.bg_subtle)
                                    .flex()
                                    .gap(px(2.0))
                                    .children(langs.into_iter().map(|(lang, label)| {
                                        let active = self.config.language == lang;
                                        div()
                                            .id(("lang-opt", lang as usize))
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
                                                this.set_language(lang, cx);
                                            }))
                                            .child(label)
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child(s.t("点右上角关闭窗口时", "When closing window")),
                    )
                    .child(
                        div()
                            .p(px(3.0))
                            .rounded(px(9.0))
                            .bg(p.bg_subtle)
                            .flex()
                            .gap(px(2.0))
                            .children(closes.into_iter().map(|(action, label)| {
                                let active = self.config.close_action == action;
                                div()
                                    .id(("close-pref", action as usize))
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
                                        this.config.close_action = action;
                                        this.config.save();
                                        cx.notify();
                                    }))
                                    .child(label)
                            })),
                    ),
            )
    }
}
