use crate::i18n::Strings;
use crate::ui::app_view::{ActiveTab, EasyRvcApp};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

impl EasyRvcApp {
    pub fn render_soundpad_tab(&self, s: Strings, cx: &mut Context<Self>) -> impl IntoElement {
        let vol_pct = (self.config.sfx_volume * 100.0).round() as i32;
        let active_sfx = self.telemetry.sfx_path.clone().unwrap_or_default();
        let is_playing_any = self.telemetry.sfx_playing || self.soundpad_app.is_some();

        let mut stop_btn = Button::new("sfx-stop-btn")
            .small()
            .icon(IconName::Square)
            .label(s.t("停止播放", "Stop"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.stop_soundpad(cx);
            }));
        stop_btn = if is_playing_any {
            stop_btn.danger()
        } else {
            stop_btn.outline()
        };

        let controls = GroupBox::new().outline().child(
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
                            h_flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Icon::new(IconName::Music)
                                        .size(px(16.0))
                                        .text_color(cx.theme().primary),
                                )
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(s.t("音效板", "Soundpad")),
                                )
                                .child(Kbd::label("Ctrl+Alt+1–9").outline()),
                        )
                        .child(stop_btn),
                )
                .child(Separator::horizontal())
                // Volume Slider + Preview Switch + Folder actions
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    Icon::new(if vol_pct == 0 {
                                        IconName::VolumeX
                                    } else {
                                        IconName::Volume2
                                    })
                                    .size(px(15.0))
                                    .text_color(cx.theme().muted_foreground),
                                )
                                .child(div().flex_1().child(Slider::new(&self.sfx_vol_slider)))
                                .child(
                                    Tag::secondary()
                                        .outline()
                                        .xsmall()
                                        .child(format!("{vol_pct}%")),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    Switch::new("sfx-self-monitor")
                                        .checked(self.config.sfx_monitor)
                                        .small()
                                        .label(s.t("音效自听", "Preview"))
                                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                            this.set_sfx_monitor(*checked, cx);
                                        })),
                                )
                                .child(
                                    Button::new("sfx-open-dir")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::FolderOpen)
                                        .label(s.t("打开目录", "Folder"))
                                        .on_click(cx.listener(|this, _, _, _| {
                                            this.open_soundpad_folder();
                                        })),
                                )
                                .child(
                                    Button::new("sfx-rescan")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::RefreshCw)
                                        .label(s.t("刷新", "Refresh"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.rescan_sounds(cx);
                                        })),
                                ),
                        ),
                )
                .child(Separator::horizontal())
                .child(self.render_soundpad_app_source(s, cx)),
        );

        let list = if self.sounds.is_empty() {
            GroupBox::new()
                .outline()
                .child(
                    v_flex()
                        .w_full()
                        .py(px(28.0))
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            Icon::new(IconName::Music)
                                .size(px(28.0))
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(s.t(
                                    "目录下暂无音频文件（支持 WAV / MP3 / FLAC / OGG / M4A）",
                                    "No audio clips found (supports WAV / MP3 / FLAC / OGG / M4A)",
                                )),
                        )
                        .child(
                            Button::new("sfx-pick-folder-empty")
                                .primary()
                                .small()
                                .icon(IconName::FolderOpen)
                                .label(s.t("选择音效目录", "Choose Folder"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_soundpad_folder(cx);
                                })),
                        ),
                )
                .into_any_element()
        } else {
            let success = cx.theme().success;
            let success_soft = cx.theme().success.alpha(if cx.theme().is_dark() {
                0.18
            } else {
                0.10
            });
            let bg_card = cx.theme().background;
            let hover_bg = cx.theme().list_hover;
            let border = cx.theme().border;
            let fg = cx.theme().foreground;
            let muted_fg = cx.theme().muted_foreground;
            let radius = cx.theme().radius;

            div()
                .flex()
                .flex_wrap()
                .gap(px(10.0))
                .children(self.sounds.iter().enumerate().map(|(idx, clip)| {
                    let clip_path = clip.path.to_string_lossy().to_string();
                    let playing = self.telemetry.sfx_playing
                        && !active_sfx.is_empty()
                        && active_sfx.eq_ignore_ascii_case(&clip_path);

                    v_flex()
                        .id(("sfx-clip", idx))
                        .w(px(184.0))
                        .p(px(12.0))
                        .rounded(radius)
                        .cursor_pointer()
                        .bg(if playing { success_soft } else { bg_card })
                        .border_1()
                        .border_color(if playing { success } else { border })
                        .hover(move |st| if playing { st } else { st.bg(hover_bg) })
                        .gap(px(8.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_soundpad_clip(&clip_path, cx);
                        }))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    Icon::new(IconName::Play)
                                        .size(px(12.0))
                                        .text_color(if playing { success } else { muted_fg }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_size(px(13.0))
                                        .font_weight(if playing {
                                            FontWeight::MEDIUM
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if playing { success } else { fg })
                                        .child(clip.display_name.clone()),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(11.0))
                                .text_color(muted_fg)
                                .child(if clip.group.is_empty() {
                                    s.t("默认", "Root").into()
                                } else {
                                    clip.group.clone()
                                })
                                .children((idx < 9).then(|| {
                                    Kbd::label(format!("Ctrl+Alt+{}", idx + 1)).outline()
                                })),
                        )
                }))
                .into_any_element()
        };

        v_flex()
            .gap(px(16.0))
            .child(controls)
            .child(list)
            .child(
                h_flex().w_full().justify_end().child(
                    Button::new("sfx-goto-settings")
                        .ghost()
                        .xsmall()
                        .label(s.t("去设置更改音效目录 →", "Change folder in Settings →"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_tab = ActiveTab::Settings;
                            cx.notify();
                        })),
                ),
            )
    }

    fn render_soundpad_app_source(
        &self,
        s: Strings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hover_bg = cx.theme().list_hover;
        let bg_item = cx.theme().secondary;
        let border = cx.theme().border;
        let fg = cx.theme().foreground;
        let radius = cx.theme().radius;

        v_flex()
            .w_full()
            .gap(px(8.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                Icon::new(IconName::AppWindow)
                                    .size(px(14.0))
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .child(s.t("应用音源", "Application Audio")),
                            )
                            .children(self.soundpad_app.as_ref().map(|app| {
                                let connected = self.telemetry.sfx_playing
                                    && self.telemetry.sfx_path.as_deref()
                                        == Some(app.name.as_str());
                                let tag = if connected {
                                    Tag::success().outline()
                                } else {
                                    Tag::primary().outline()
                                };
                                tag.xsmall().child(format!(
                                    "{} · {}",
                                    app.name,
                                    if connected {
                                        s.t("已接入", "Connected")
                                    } else {
                                        s.t("正在接入", "Connecting")
                                    }
                                ))
                            })),
                    )
                    .child(
                        Button::new("soundpad-apps-refresh")
                            .outline()
                            .xsmall()
                            .icon(IconName::RefreshCw)
                            .label(if self.soundpad_apps.is_some() {
                                s.t("刷新应用", "Refresh Apps")
                            } else {
                                s.t("选择应用", "Choose App")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_soundpad_apps(cx);
                            })),
                    ),
            )
            .children(self.soundpad_apps.as_ref().map(|apps| {
                if apps.is_empty() {
                    return div()
                        .text_size(px(12.0))
                        .text_color(cx.theme().muted_foreground)
                        .child(s.t(
                            "让播放器开始播放，再刷新应用列表。",
                            "Start playback in the app, then refresh the list.",
                        ))
                        .into_any_element();
                }
                div()
                    .id("soundpad-app-list")
                    .max_h(px(130.0))
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .gap(px(4.0))
                            .children(apps.iter().cloned().map(|app| {
                                let name = app.name.clone();
                                h_flex()
                                    .id(("soundpad-app", app.pid as usize))
                                    .w_full()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(radius)
                                    .bg(bg_item)
                                    .border_1()
                                    .border_color(border)
                                    .hover(move |st| st.bg(hover_bg))
                                    .cursor_pointer()
                                    .text_size(px(12.0))
                                    .text_color(fg)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.play_soundpad_app(app.clone(), cx);
                                    }))
                                    .child(name)
                            })),
                    )
                    .into_any_element()
            }))
    }
}
