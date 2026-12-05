use crate::i18n::Strings;
use crate::ui::app_view::{ActiveTab, EasyRvcApp};
use crate::ui::theme::Palette;
use gpui::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled,
};

impl EasyRvcApp {
    pub fn render_soundpad_tab(
        &self,
        p: Palette,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let vol_pct = (self.config.sfx_volume * 100.0).round() as i32;
        let active_sfx = self.telemetry.sfx_path.clone().unwrap_or_default();

        let controls = div()
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_card)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(12.0))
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
                                    .text_size(px(15.0))
                                    .text_color(p.text_primary)
                                    .child(s.t("音效板", "Soundpad")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.text_secondary)
                                    .child(s.t(
                                        "点击音效直接原声发给对方（不走变声），游戏内可按 Ctrl+Alt+1~9 触发",
                                        "Plays original audio directly to virtual mic (bypassing RVC). Hotkeys: Ctrl+Alt+1..9",
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("sfx-stop-btn")
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .bg(if self.telemetry.sfx_playing {
                                p.danger
                            } else {
                                p.bg_subtle
                            })
                            .text_size(px(13.0))
                            .text_color(if self.telemetry.sfx_playing {
                                p.accent_fg
                            } else {
                                p.text_secondary
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.stop_soundpad(cx);
                            }))
                            .child(s.t("停止播放", "Stop")),
                    ),
            )
            .child(div().h(px(1.0)).w_full().bg(p.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .child(
                                div()
                                    .text_color(p.text_secondary)
                                    .child(if s.is_zh() {
                                        format!("音量 {}%", vol_pct)
                                    } else {
                                        format!("Volume {}%", vol_pct)
                                    }),
                            )
                            .child(
                                div()
                                    .id("sfx-vol-down")
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(6.0))
                                    .bg(p.bg_subtle)
                                    .cursor_pointer()
                                    .text_color(p.text_secondary)
                                    .hover(|st| st.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let v = this.config.sfx_volume - 0.1;
                                        this.set_sfx_volume(v, cx);
                                    }))
                                    .child("−10%"),
                            )
                            .child(
                                div()
                                    .id("sfx-vol-up")
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(6.0))
                                    .bg(p.bg_subtle)
                                    .cursor_pointer()
                                    .text_color(p.text_secondary)
                                    .hover(|st| st.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let v = this.config.sfx_volume + 0.1;
                                        this.set_sfx_volume(v, cx);
                                    }))
                                    .child("+10%"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .text_size(px(12.0))
                            .child(
                                div()
                                    .id("sfx-self-monitor")
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .bg(if self.config.sfx_monitor {
                                        p.success_soft
                                    } else {
                                        p.bg_subtle
                                    })
                                    .text_color(if self.config.sfx_monitor {
                                        p.success
                                    } else {
                                        p.text_secondary
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_sfx_monitor(cx);
                                    }))
                                    .child(if self.config.sfx_monitor {
                                        s.t("自己也能听见：开", "Self Preview: ON")
                                    } else {
                                        s.t("自己也能听见：关", "Self Preview: OFF")
                                    }),
                            )
                            .child(
                                div()
                                    .id("sfx-open-dir")
                                    .cursor_pointer()
                                    .text_color(p.text_secondary)
                                    .hover(|st| st.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, _| {
                                        this.open_soundpad_folder();
                                    }))
                                    .child(s.t("打开文件夹", "Open Folder")),
                            )
                            .child(
                                div()
                                    .id("sfx-rescan")
                                    .cursor_pointer()
                                    .text_color(p.text_secondary)
                                    .hover(|st| st.text_color(p.text_primary))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.rescan_sounds(cx);
                                    }))
                                    .child(s.t("刷新", "Refresh")),
                            ),
                    ),
            );

        let list = if self.sounds.is_empty() {
            div()
                .p(px(28.0))
                .rounded(px(12.0))
                .bg(p.bg_card)
                .border_1()
                .border_color(p.border)
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(p.text_secondary)
                        .child(s.t(
                            "目录下暂无音频文件（支持 WAV / MP3 / FLAC / OGG / M4A）",
                            "No audio clips found (supports WAV / MP3 / FLAC / OGG / M4A)",
                        )),
                )
                .child(
                    div()
                        .id("sfx-pick-folder-empty")
                        .px(px(14.0))
                        .py(px(7.0))
                        .rounded(px(8.0))
                        .bg(p.accent)
                        .text_size(px(13.0))
                        .text_color(p.accent_fg)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_soundpad_folder(cx);
                        }))
                        .child(s.t("选择音效目录", "Choose Folder")),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_wrap()
                .gap(px(10.0))
                .children(self.sounds.iter().enumerate().map(|(idx, clip)| {
                    let clip_path = clip.path.to_string_lossy().to_string();
                    let playing = self.telemetry.sfx_playing
                        && !active_sfx.is_empty()
                        && active_sfx.eq_ignore_ascii_case(&clip_path);

                    div()
                        .id(("sfx-clip", idx))
                        .w(px(174.0))
                        .p(px(13.0))
                        .rounded(px(10.0))
                        .cursor_pointer()
                        .bg(if playing { p.success_soft } else { p.bg_card })
                        .border_1()
                        .border_color(if playing { p.success } else { p.border })
                        .hover(|st| if playing { st } else { st.bg(p.bg_hover) })
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_soundpad_clip(&clip_path, cx);
                        }))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(if playing { p.success } else { p.text_primary })
                                .child(if playing {
                                    format!("▶ {}", clip.display_name)
                                } else {
                                    clip.display_name.clone()
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(12.0))
                                .text_color(p.text_muted)
                                .child(if clip.group.is_empty() {
                                    s.t("默认", "Root").into()
                                } else {
                                    clip.group.clone()
                                })
                                .child(if idx < 9 {
                                    format!("Alt+{}", idx + 1)
                                } else {
                                    String::new()
                                }),
                        )
                }))
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(controls)
            .child(list)
            .child(
                div().flex().justify_end().child(
                    div()
                        .id("sfx-goto-settings")
                        .text_size(px(12.0))
                        .text_color(p.text_muted)
                        .cursor_pointer()
                        .hover(|st| st.text_color(p.text_primary))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_tab = ActiveTab::Settings;
                            cx.notify();
                        }))
                        .child(s.t("去设置更改音效目录 →", "Change folder in Settings →")),
                ),
            )
    }
}
