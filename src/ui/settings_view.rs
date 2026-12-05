use crate::config::{CloseAction, F0Method, LatencyMode};
use crate::i18n::{LanguageSetting, Strings};
use crate::ui::app_view::EasyRvcApp;
use crate::ui::theme::ThemeMode;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants};
use gpui_kit::component::separator::Separator;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

const MODELSCOPE_URL: &str =
    "https://modelscope.cn/models/aihobbyist/RVC_Model_Collection/files";
const HUGGINGFACE_URL: &str =
    "https://huggingface.co/chaye741/RVC-Voice-Models/tree/main";

impl EasyRvcApp {
    pub fn render_settings_tab(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap(px(16.0))
            .child(self.render_dir_and_links_card(s, cx))
            .child(self.render_engine_defaults_card(s, cx))
            .child(self.render_vbcable_and_mic_card(s, cx))
            .child(self.render_appearance_and_close_card(s, cx))
    }

    fn render_dir_and_links_card(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        GroupBox::new().outline().child(
            v_flex()
                .w_full()
                .gap(px(14.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(s.t("模型与音效目录", "Model & Sound Folders")),
                )
                // Models dir
                .child(
                    v_flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(if s.is_zh() {
                                    format!(
                                        "声音模型目录（已扫描 {} 个 · 自动兼容 48k / 44.1k / 40k 模型）",
                                        self.models.len()
                                    )
                                } else {
                                    format!(
                                        "Voice Models Folder ({} found · auto-supports 48k / 44.1k / 40k)",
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
                                        .px(px(10.0))
                                        .py(px(6.0))
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().secondary)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .text_size(px(12.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(self.config.models_dir.clone()),
                                )
                                .child(
                                    Button::new("open-models-dir-settings")
                                        .outline()
                                        .small()
                                        .icon(IconName::FolderOpen)
                                        .label(s.t("打开", "Open"))
                                        .on_click(cx.listener(|this, _, _, _| {
                                            this.open_models_folder();
                                        })),
                                )
                                .child(
                                    Button::new("pick-models-dir")
                                        .primary()
                                        .small()
                                        .label(s.t("更换目录", "Browse"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.pick_models_folder(window, cx);
                                        })),
                                ),
                        )
                        // Recommended links
                        .child(
                            h_flex()
                                .pt(px(2.0))
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(s.t("推荐模型下载：", "Recommended Models:")),
                                )
                                .child(
                                    Button::new("link-modelscope")
                                        .outline()
                                        .xsmall()
                                        .icon(IconName::ExternalLink)
                                        .label(s.t(
                                            "魔搭 ModelScope 模型库（国内直连）",
                                            "ModelScope RVC Collection",
                                        ))
                                        .on_click(cx.listener(|this, _, _, _| {
                                            this.open_external_link(MODELSCOPE_URL);
                                        })),
                                )
                                .child(
                                    Button::new("link-huggingface")
                                        .outline()
                                        .xsmall()
                                        .icon(IconName::ExternalLink)
                                        .label(s.t(
                                            "HuggingFace RVC 模型合集",
                                            "HuggingFace RVC Models",
                                        ))
                                        .on_click(cx.listener(|this, _, _, _| {
                                            this.open_external_link(HUGGINGFACE_URL);
                                        })),
                                ),
                        ),
                )
                .child(Separator::horizontal())
                // Soundpad dir
                .child(
                    v_flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(cx.theme().muted_foreground)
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
                                        .px(px(10.0))
                                        .py(px(6.0))
                                        .rounded(cx.theme().radius)
                                        .bg(cx.theme().secondary)
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .text_size(px(12.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(self.config.soundpad_dir.clone()),
                                )
                                .child(
                                    Button::new("open-sounds-dir-settings")
                                        .outline()
                                        .small()
                                        .icon(IconName::FolderOpen)
                                        .label(s.t("打开", "Open"))
                                        .on_click(cx.listener(|this, _, _, _| {
                                            this.open_soundpad_folder();
                                        })),
                                )
                                .child(
                                    Button::new("pick-sounds-dir")
                                        .outline()
                                        .small()
                                        .label(s.t("更换目录", "Browse"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pick_soundpad_folder(cx);
                                        })),
                                ),
                        ),
                ),
        )
    }

    fn render_engine_defaults_card(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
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

        GroupBox::new().outline().child(
            v_flex()
                .w_full()
                .gap(px(14.0))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            v_flex()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(s.t(
                                            "声音算法与延迟（默认已调优）",
                                            "Voice Engine & Latency Defaults",
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(s.t(
                                            "普通用户保持推荐默认即可；如果觉得有延迟可切到「极速」",
                                            "Defaults work great out of the box; switch to Fast for lower delay",
                                        )),
                                ),
                        )
                        .child(
                            Button::new("btn-reset-engine-defaults")
                                .ghost()
                                .xsmall()
                                .icon(IconName::RotateCcw)
                                .label(s.t("恢复推荐默认", "Reset Defaults"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.reset_engine_defaults(window, cx);
                                })),
                        ),
                )
                // Pitch algorithm
                .child(
                    v_flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(s.t("音高提取算法", "Pitch Algorithm")),
                        )
                        .child(
                            TabBar::new("algo-segmented")
                                .segmented()
                                .small()
                                .selected_index(algo_idx)
                                .child(Tab::new().label(s.t(
                                    "FCPE（推荐 · 低延迟）",
                                    "FCPE (Recommended · Fast)",
                                )))
                                .child(Tab::new().label(s.t(
                                    "RMVPE（唱歌 / 高音更稳）",
                                    "RMVPE (Singing / Stable)",
                                )))
                                .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                    let method = if *ix == 0 {
                                        F0Method::Fcpe
                                    } else {
                                        F0Method::Rmvpe
                                    };
                                    this.set_f0_method(method, cx);
                                })),
                        ),
                )
                // Latency preset
                .child(
                    v_flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(s.t("响应速度（算法延迟）", "Response Speed (Latency)")),
                        )
                        .child(
                            TabBar::new("latency-segmented")
                                .segmented()
                                .small()
                                .selected_index(latency_idx)
                                .child(Tab::new().label(s.t("极速 (~160ms)", "Fast (~160ms)")))
                                .child(
                                    Tab::new()
                                        .label(s.t("均衡 (推荐 ~280ms)", "Balanced (~280ms)")),
                                )
                                .child(
                                    Tab::new().label(s.t("高音质 (~440ms)", "Quality (~440ms)")),
                                )
                                .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                    let mode = match *ix {
                                        0 => LatencyMode::Fast,
                                        1 => LatencyMode::Balanced,
                                        _ => LatencyMode::Quality,
                                    };
                                    this.set_latency_mode(mode, cx);
                                })),
                        ),
                )
                // Index similarity slider + quick presets
                .child(
                    v_flex()
                        .gap(px(8.0))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(cx.theme().muted_foreground)
                                                .child(s.t(
                                                    "音色相似度（Index 特征融合）",
                                                    "Voice Similarity (Index Blend)",
                                                )),
                                        )
                                        .child(
                                            Tag::primary()
                                                .outline()
                                                .xsmall()
                                                .child(format!("{sim_pct}%")),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(
                                            Button::new("sim-0")
                                                .ghost()
                                                .xsmall()
                                                .label(s.t("自然 0%", "0%"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.set_index_rate(0.0, window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("sim-50")
                                                .ghost()
                                                .xsmall()
                                                .label(s.t("均衡 50%", "50%"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.set_index_rate(0.5, window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("sim-75")
                                                .ghost()
                                                .xsmall()
                                                .label(s.t("极像 75%", "75%"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.set_index_rate(0.75, window, cx);
                                                })),
                                        ),
                                ),
                        )
                        .child(Slider::new(&self.index_rate_slider)),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(cx.theme().muted_foreground)
                        .child(s.t(
                            "默认参数：切片 280ms · 平滑衔接 80ms · 上下文 500ms · 48k / 44.1k / 40k 自动重采样",
                            "Defaults: 280ms chunk · 80ms crossfade · 500ms context · auto 48k/44.1k/40k resample",
                        )),
                ),
        )
    }

    fn render_vbcable_and_mic_card(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        let vb_ok = self.audio_env.has_vbcable();
        let mics = self.audio_env.physical_mics();
        let preferred = self.config.preferred_input_device.clone();

        let mut install_btn = Button::new("btn-install-vbcable")
            .small()
            .label(if vb_ok {
                s.t("重装驱动", "Reinstall")
            } else {
                s.t("一键安装 VB-CABLE", "Install VB-CABLE")
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.trigger_vbcable_install(cx);
            }));
        install_btn = if vb_ok {
            install_btn.outline()
        } else {
            install_btn.primary()
        };

        GroupBox::new().outline().child(
            v_flex()
                .w_full()
                .gap(px(14.0))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            v_flex()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(s.t("虚拟声卡与麦克风", "Virtual Audio & Microphone")),
                                )
                                .child(if vb_ok {
                                    Tag::success()
                                        .outline()
                                        .xsmall()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap(px(4.0))
                                                .child(Icon::new(IconName::Check).size(px(11.0)))
                                                .child(s.t(
                                                    "VB-CABLE 虚拟声卡已就绪",
                                                    "VB-CABLE is ready",
                                                )),
                                        )
                                } else {
                                    Tag::warning().outline().xsmall().child(s.t(
                                        "尚未安装 VB-CABLE，点击右侧一键安装",
                                        "VB-CABLE not installed yet",
                                    ))
                                }),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    Button::new("btn-refresh-audio")
                                        .outline()
                                        .small()
                                        .icon(IconName::RefreshCw)
                                        .label(s.t("刷新", "Refresh"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.refresh_devices(cx);
                                        })),
                                )
                                .when(vb_ok, |row| {
                                    row.child(
                                        Button::new("btn-organize-vbcable")
                                            .outline()
                                            .small()
                                            .icon(IconName::Sparkles)
                                            .label(s.t("优化命名/隐藏16ch", "Clean Up Names"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.trigger_vbcable_organize(cx);
                                            })),
                                    )
                                })
                                .child(install_btn),
                        ),
                )
                .child(Separator::horizontal())
                .child(
                    v_flex()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(cx.theme().muted_foreground)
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
                                    let btn = Button::new("mic-auto")
                                        .xsmall()
                                        .label(s.t("自动跟随", "Auto"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.config.preferred_input_device = None;
                                            this.config.save();
                                            cx.notify();
                                        }));
                                    if active { btn.primary() } else { btn.outline() }
                                })
                                .children(mics.into_iter().enumerate().map(|(idx, dev)| {
                                    let name = dev.name.clone();
                                    let active = preferred.as_deref() == Some(name.as_str());
                                    let btn = Button::new(("mic-dev", idx))
                                        .xsmall()
                                        .label(dev.name.clone())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.config.preferred_input_device = Some(name.clone());
                                            this.config.save();
                                            cx.notify();
                                        }));
                                    if active { btn.primary() } else { btn.outline() }
                                })),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(cx.theme().muted_foreground)
                        .child(s.t(
                            "虚拟声卡驱动由 VB-Audio Software (vb-audio.com) 提供（Donationware）。",
                            "Virtual driver by VB-Audio Software (vb-audio.com, Donationware).",
                        )),
                ),
        )
    }

    fn render_appearance_and_close_card(
        &self,
        s: Strings,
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

        GroupBox::new().outline().child(
            v_flex()
                .w_full()
                .gap(px(14.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(s.t("外观、语言与关闭行为", "Appearance, Language & Close")),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(14.0))
                        .child(
                            v_flex()
                                .flex_1()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(s.t("界面主题", "Theme")),
                                )
                                .child(
                                    TabBar::new("theme-segmented")
                                        .segmented()
                                        .small()
                                        .selected_index(theme_idx)
                                        .child(Tab::new().label(s.t("跟随系统", "System")))
                                        .child(Tab::new().label(s.t("浅色", "Light")))
                                        .child(Tab::new().label(s.t("深色", "Dark")))
                                        .on_click(cx.listener(|this, ix: &usize, window, cx| {
                                            let mode = match *ix {
                                                0 => ThemeMode::System,
                                                1 => ThemeMode::Light,
                                                _ => ThemeMode::Dark,
                                            };
                                            this.set_theme_mode(mode, window, cx);
                                        })),
                                ),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(s.t("语言 (i18n)", "Language")),
                                )
                                .child(
                                    TabBar::new("lang-segmented")
                                        .segmented()
                                        .small()
                                        .selected_index(lang_idx)
                                        .child(Tab::new().label(s.t("自动", "Auto")))
                                        .child(Tab::new().label("简体中文"))
                                        .child(Tab::new().label("English"))
                                        .on_click(cx.listener(|this, ix: &usize, window, cx| {
                                            let lang = match *ix {
                                                0 => LanguageSetting::Auto,
                                                1 => LanguageSetting::ZhCn,
                                                _ => LanguageSetting::EnUs,
                                            };
                                            this.set_language(lang, window, cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(s.t("点右上角关闭窗口时", "When closing window")),
                        )
                        .child(
                            TabBar::new("close-segmented")
                                .segmented()
                                .small()
                                .selected_index(close_idx)
                                .child(Tab::new().label(s.t("每次询问", "Ask")))
                                .child(Tab::new().label(s.t("收进托盘", "Tray")))
                                .child(Tab::new().label(s.t("直接退出", "Exit")))
                                .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                    this.config.close_action = match *ix {
                                        0 => CloseAction::Ask,
                                        1 => CloseAction::MinimizeToTray,
                                        _ => CloseAction::Exit,
                                    };
                                    this.config.save();
                                    cx.notify();
                                })),
                        ),
                ),
        )
    }
}
