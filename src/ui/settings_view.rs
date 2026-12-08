use crate::i18n::Strings;
use crate::ui::app_view::{EasyRvcApp, SettingsSection};
use crate::ui::spectrum::{
    ActionTone, Spectrum, action_button, hairline, surface_card,
};
use crate::ui::state::truncate_display_path;
use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use std::path::Path;

const MODELSCOPE_URL: &str =
    "https://modelscope.cn/models/aihobbyist/RVC_Model_Collection/files";
const HUGGINGFACE_URL: &str =
    "https://huggingface.co/chaye741/RVC-Voice-Models/tree/main";

impl EasyRvcApp {
    pub fn render_settings_anchor_bar(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let anchors: [(SettingsSection, &str); 5] = [
            (SettingsSection::Folders, s.t("模型与音效", "Folders")),
            (SettingsSection::Runtime, s.t("运行环境", "Runtime")),
            (SettingsSection::Engine, s.t("算法与延迟", "Engine")),
            (SettingsSection::Microphone, s.t("麦克风", "Microphone")),
            (SettingsSection::Appearance, s.t("外观与配色", "Appearance")),
        ];

        let mut bar = h_flex()
            .w_full()
            .flex_shrink_0()
            .px(px(24.0))
            .py(px(10.0))
            .bg(sp.layer_1)
            .border_b(px(0.5))
            .border_color(sp.border_subtle)
            .items_center()
            .justify_center();

        let mut inner = h_flex()
            .w_full()
            .max_w(px(920.0))
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .flex_wrap()
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(sp.text_primary)
                    .child(s.t("偏好设置", "Preferences")),
            );

        let mut nav = h_flex().items_center().gap(px(6.0)).flex_wrap();
        for (idx, (section, label)) in anchors.into_iter().enumerate() {
            let active = self.active_settings_section == section;
            nav = nav.child(action_button(
                ("settings-anchor", idx),
                sp,
                if active {
                    ActionTone::AccentSoft
                } else {
                    ActionTone::Soft
                },
                None,
                label,
                true,
                cx.listener(move |this, _, _, cx| {
                    this.jump_to_settings_section(section, cx);
                }),
            ));
        }

        inner = inner.child(nav);
        bar = bar.child(inner);
        bar
    }

    pub fn render_settings_sections(
        &self,
        s: Strings,
        sp: Spectrum,
        inner_w: f32,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let wide = inner_w >= 680.0;
        let wrap = |section: SettingsSection, content: Div| {
            let highlighted = self.active_settings_section == section;
            div()
                .w_full()
                .pb(px(16.0))
                .child(content.when(highlighted, |card| card.border_color(sp.accent)))
        };

        vec![
            wrap(
                SettingsSection::Folders,
                self.render_dir_and_links_card(s, sp, cx),
            ),
            wrap(
                SettingsSection::Runtime,
                self.render_runtime_env_card(s, sp, cx),
            ),
            wrap(
                SettingsSection::Engine,
                self.render_engine_defaults_card(s, sp, wide, cx),
            ),
            wrap(
                SettingsSection::Microphone,
                self.render_vbcable_and_mic_card(s, sp, wide, cx),
            ),
            wrap(
                SettingsSection::Appearance,
                self.render_appearance_and_close_card(s, sp, wide, cx),
            ),
        ]
    }

    fn render_dir_and_links_card(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> Div {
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
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(sp.text_secondary)
                                    .child(if s.is_zh() {
                                        format!("声音模型目录（已发现 {} 个）", self.models.len())
                                    } else {
                                        format!("Voice Models Folder ({} found)", self.models.len())
                                    }),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(action_button(
                                        "rescan-models-settings",
                                        sp,
                                        ActionTone::Soft,
                                        Some(IconName::RefreshCw),
                                        s.t("重新扫描", "Rescan"),
                                        true,
                                        cx.listener(|this, _, window, cx| {
                                            this.rescan_models(window, cx);
                                        }),
                                    ))
                                    .child(action_button(
                                        "open-models-dir-settings",
                                        sp,
                                        ActionTone::Soft,
                                        Some(IconName::FolderOpen),
                                        s.t("打开", "Open"),
                                        true,
                                        cx.listener(|this, _, _, _| {
                                            this.open_models_folder();
                                        }),
                                    ))
                                    .child(action_button(
                                        "pick-models-dir",
                                        sp,
                                        ActionTone::AccentSoft,
                                        None,
                                        s.t("更换目录", "Browse"),
                                        true,
                                        cx.listener(|this, _, window, cx| {
                                            this.pick_models_folder(window, cx);
                                        }),
                                    )),
                            ),
                    )
                    .child({
                        let full_models = self.config.models_dir.clone();
                        let display_models = truncate_display_path(Path::new(&full_models), 3);
                        div()
                            .id("settings-models-path")
                            .w_full()
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(sp.layer_1)
                            .border(px(0.5))
                            .border_color(sp.border_subtle)
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .text_color(sp.text_secondary)
                            .tooltip(move |window, cx| {
                                Tooltip::new(full_models.clone()).build(window, cx)
                            })
                            .child(display_models)
                    })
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
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .flex_wrap()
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
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(action_button(
                                        "rescan-sounds-settings",
                                        sp,
                                        ActionTone::Soft,
                                        Some(IconName::RefreshCw),
                                        s.t("重新扫描", "Rescan"),
                                        true,
                                        cx.listener(|this, _, _, cx| {
                                            this.rescan_sounds(cx);
                                        }),
                                    ))
                                    .child(action_button(
                                        "open-sounds-dir-settings",
                                        sp,
                                        ActionTone::Soft,
                                        Some(IconName::FolderOpen),
                                        s.t("打开", "Open"),
                                        true,
                                        cx.listener(|this, _, _, _| {
                                            this.open_soundpad_folder();
                                        }),
                                    ))
                                    .child(action_button(
                                        "pick-sounds-dir",
                                        sp,
                                        ActionTone::AccentSoft,
                                        None,
                                        s.t("更换目录", "Browse"),
                                        true,
                                        cx.listener(|this, _, _, cx| {
                                            this.pick_soundpad_folder(cx);
                                        }),
                                    )),
                            ),
                    )
                    .child({
                        let full_sounds = self.config.soundpad_dir.clone();
                        let display_sounds = truncate_display_path(Path::new(&full_sounds), 3);
                        div()
                            .id("settings-soundpad-path")
                            .w_full()
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(sp.layer_1)
                            .border(px(0.5))
                            .border_color(sp.border_subtle)
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .text_color(sp.text_secondary)
                            .tooltip(move |window, cx| {
                                Tooltip::new(full_sounds.clone()).build(window, cx)
                            })
                            .child(display_sounds)
                    }),
            )
    }
}
