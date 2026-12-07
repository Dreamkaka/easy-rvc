use crate::i18n::Strings;
use crate::ui::app_view::{ActiveTab, EasyRvcApp, SoundpadOutput};
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, StatusTone, action_button, button_semantics, hairline,
    icon_button, kbd_chip, pill_button, segmented_picker, spectrum_slider,
    status_badge, surface_card,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{
    App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px,
};

fn playback_menu(
    menu: PopupMenu,
    s: Strings,
    play: impl Fn(SoundpadOutput, &mut App) + 'static,
) -> PopupMenu {
    let play = std::rc::Rc::new(play);
    SoundpadOutput::ALL.into_iter().fold(menu, |menu, output| {
        let play = play.clone();
        menu.item(PopupMenuItem::new(output.menu_label(s)).on_click(move |_, _, cx| {
            play(output, cx);
        }))
    })
}

impl EasyRvcApp {
    pub fn render_soundpad_tab(
        &self,
        s: Strings,
        sp: Spectrum,
        inner_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let vol_pct = (self.config.sfx_volume * 100.0).round() as i32;
        let active_sfx = self.telemetry.sfx_path.clone().unwrap_or_default();
        let is_playing_any = self.telemetry.sfx_playing || self.soundpad_app.is_some();

        let header = h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                h_flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(s.t("音效板", "Soundpad")),
                    )
                    .children((!self.hotkeys.stop_available).then(|| {
                        status_badge(sp, StatusTone::Notice, false, s.t("Ctrl+Alt+0 不可用", "Ctrl+Alt+0 Unavailable"))
                    })),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(action_button(
                        "sfx-open-dir",
                        sp,
                        ActionTone::Soft,
                        Some(IconName::FolderOpen),
                        s.t("打开目录", "Folder"),
                        false,
                        cx.listener(|this, _, _, _| {
                            this.open_soundpad_folder();
                        }),
                    ))
                    .child(action_button(
                        "sfx-rescan",
                        sp,
                        ActionTone::Soft,
                        Some(IconName::RefreshCw),
                        s.t("刷新", "Refresh"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.rescan_sounds(cx);
                        }),
                    ))
                    .child(pill_button(
                        "sfx-stop-btn",
                        sp,
                        if is_playing_any {
                            PillTone::Negative
                        } else {
                            PillTone::Secondary
                        },
                        Some(IconName::Square),
                        s.t("停止播放", "Stop"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.stop_soundpad(cx);
                        }),
                    )),
            );

        let controls = surface_card(sp)
            .gap(px(14.0))
            .child(
                h_flex()
                    .gap(px(12.0))
                    .items_center()
                    .flex_wrap()
                    .child(
                        div().text_size(px(12.0)).text_color(sp.text_secondary)
                            .child(s.t("播放到", "Play to")),
                    )
                    .child(segmented_picker(
                        "soundpad-output", sp,
                        SoundpadOutput::ALL.into_iter().map(|output| SharedString::from(output.label(s))).collect(),
                        SoundpadOutput::ALL.iter().position(|output| *output == self.soundpad_output), true,
                        cx.listener(|this, index: &usize, _, cx| this.set_soundpad_output(SoundpadOutput::ALL[*index], cx)),
                    )),
            )
            .children((self.soundpad_output.sends_to_mic() && !self.enabled).then(|| {
                div().text_size(px(12.0)).text_color(sp.text_secondary).child(s.t(
                    "单独播放音效时会临时切换 Windows 默认麦克风，只发送音效。",
                    "Playing a sound on its own temporarily switches the Windows default microphone and sends only the sound.",
                ))
            }))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(18.0))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                Icon::new(if vol_pct == 0 {
                                    IconName::VolumeX
                                } else {
                                    IconName::Volume2
                                })
                                .size(px(16.0))
                                .text_color(sp.text_secondary),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(spectrum_slider(&self.sfx_vol_slider, &self.sfx_vol_focus, s.t("音效音量", "Soundpad Volume"), sp, true, cx)),
                            )
                            .child(
                                div()
                                    .min_w(px(44.0))
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(6.0))
                                    .bg(sp.control_bg)
                                    .flex()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(sp.text_primary)
                                    .child(format!("{vol_pct}%")),
                            ),
                    ),
            )
            .children(
                (self.soundpad_app.is_some()
                    && self.soundpad_app_output == Some(SoundpadOutput::Mic))
                .then(|| {
                    div()
                        .text_size(px(12.0))
                        .text_color(sp.text_secondary)
                        .child(s.t(
                            "「仅麦克风」模式下应用音频直通虚拟麦克风，请在目标应用内直接调节音量。",
                            "In Microphone Only mode, app audio routes directly to the virtual mic. Adjust volume inside the target app.",
                        ))
                }),
            )
            .child(hairline(sp))
            .child(self.render_soundpad_app_source(s, sp, inner_w, cx));

        let cols = if inner_w >= 1100.0 {
            5
        } else if inner_w >= 860.0 {
            4
        } else if inner_w >= 620.0 {
            3
        } else if inner_w >= 390.0 {
            2
        } else {
            1
        };

        let list = if self.sounds.is_empty() {
            surface_card(sp)
                .py(px(40.0))
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(48.0))
                        .rounded(px(14.0))
                        .bg(sp.control_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(IconName::Music)
                                .size(px(22.0))
                                .text_color(sp.text_muted),
                        ),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(sp.text_primary)
                        .child(s.t("目录下暂无音频文件", "No Audio Clips Found")),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(sp.text_muted)
                        .child(s.t(
                            "支持 WAV、MP3、FLAC、OGG 和 M4A。",
                            "Supports WAV, MP3, FLAC, OGG, and M4A.",
                        )),
                )
                .child(pill_button(
                    "sfx-pick-folder-empty",
                    sp,
                    PillTone::Accent,
                    Some(IconName::FolderOpen),
                    s.t("选择音效目录", "Choose Folder"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.pick_soundpad_folder(cx);
                    }),
                ))
                .into_any_element()
        } else {
            let indexed: Vec<(usize, &crate::scanner::SoundClip)> =
                self.sounds.iter().enumerate().collect();
            let mut grid = v_flex().w_full().gap(px(10.0));

            for chunk in indexed.chunks(cols) {
                let mut row = h_flex().w_full().gap(px(10.0));
                for &(idx, clip) in chunk {
                    let clip_path = clip.path.to_string_lossy().to_string();
                    let menu_path = clip_path.clone();
                    let app_view = cx.entity().downgrade();
                    let hotkey_slot = self.config.soundpad_hotkey_slot(&clip_path);
                    let playing = self.telemetry.sfx_playing
                        && !active_sfx.is_empty()
                        && active_sfx.eq_ignore_ascii_case(&clip_path);

                    let bg = if playing {
                        sp.positive_soft
                    } else {
                        sp.layer_2
                    };
                    let hover_bg = if playing {
                        sp.positive_soft
                    } else {
                        sp.layer_2_hover
                    };

                    let mut card = v_flex()
                        .id(("sfx-clip", idx))
                        .flex_1()
                        .min_w_0()
                        .p(px(13.0))
                        .rounded(px(11.0))
                        .cursor_pointer()
                        .bg(bg)
                        .hover(move |st| st.bg(hover_bg))
                        .gap(px(10.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_soundpad_clip(&clip_path, cx);
                        }));

                    card = if playing {
                        card.border(px(0.5)).border_color(sp.positive)
                    } else {
                        card.border(px(0.5)).border_color(sp.border_subtle)
                    };

                    card = button_semantics(card, sp, clip.display_name.clone())
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .gap(px(9.0))
                                .child(
                                    div()
                                        .size(px(28.0))
                                        .rounded(px(8.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(sp.control_bg)
                                        .child(
                                            Icon::new(IconName::Play)
                                                .size(px(12.0))
                                                .text_color(if playing {
                                                    sp.positive
                                                } else {
                                                    sp.text_secondary
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if playing {
                                            sp.positive
                                        } else {
                                            sp.text_primary
                                        })
                                        .child(clip.display_name.clone()),
                                ),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_size(px(12.0))
                                        .text_color(sp.text_muted)
                                        .child(if clip.group.is_empty() {
                                            s.t("默认目录", "Root").into()
                                        } else {
                                            clip.group.clone()
                                        }),
                                )
                                .children(hotkey_slot.map(|slot| {
                                    let shortcut = format!("Ctrl+Alt+{}", slot + 1);
                                    if self.hotkeys.sound_available[slot] {
                                        kbd_chip(sp, shortcut)
                                    } else {
                                        let label = if s.is_zh() { format!("{shortcut} 不可用") } else { format!("{shortcut} Unavailable") };
                                        status_badge(sp, StatusTone::Notice, false, label)
                                    }
                                })),
                        );

                    row = row.child(card.context_menu(move |menu, _, _| {
                        let app_view = app_view.clone();
                        let path = menu_path.clone();
                        playback_menu(menu, s, move |output, cx| {
                            let _ = app_view.update(cx, |this, cx| this.play_soundpad_clip_to(&path, output, cx));
                        })
                    }));
                }
                for _ in chunk.len()..cols {
                    row = row.child(div().flex_1().min_w_0());
                }
                grid = grid.child(row);
            }

            grid.into_any_element()
        };

        v_flex()
            .w_full()
            .gap(px(16.0))
            .child(header)
            .child(controls)
            .child(list)
            .child(
                h_flex().w_full().justify_end().child(action_button(
                    "sfx-goto-settings",
                    sp,
                    ActionTone::Quiet,
                    None,
                    s.t("去设置更改音效目录 →", "Change folder in Settings →"),
                    true,
                    cx.listener(|this, _, _, cx| {
                        this.active_tab = ActiveTab::Settings;
                        cx.notify();
                    }),
                )),
            )
    }

    fn render_soundpad_app_source(
        &self,
        s: Strings,
        sp: Spectrum,
        inner_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_pid = self.soundpad_app.as_ref().map(|a| a.pid);
        let list_open = self.soundpad_apps.is_some();
        let app_connected = self.soundpad_app.as_ref().is_some_and(|app| {
            self.soundpad_app_output != Some(SoundpadOutput::SpeakersAndMic)
                || (self.telemetry.sfx_playing && self.telemetry.sfx_path.as_deref() == Some(app.name.as_str()))
        });

        let app_cols: usize = if inner_w >= 860.0 {
            3
        } else if inner_w >= 520.0 {
            2
        } else {
            1
        };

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
                            .min_w_0()
                            .child(
                                Icon::new(IconName::AppWindow)
                                    .size(px(15.0))
                                    .text_color(sp.text_secondary),
                            )
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(sp.text_primary)
                                    .child(s.t("应用音源", "App Audio")),
                            )
                            .children(self.soundpad_apps.as_ref().map(|apps| {
                                status_badge(
                                    sp,
                                    StatusTone::Neutral,
                                    false,
                                    if s.is_zh() {
                                        format!("{} 个应用", apps.len())
                                    } else {
                                        format!("{} apps", apps.len())
                                    },
                                )
                            }))
                            .children(self.soundpad_app.as_ref().map(|app| {
                                status_badge(
                                    sp,
                                    if app_connected {
                                        StatusTone::Positive
                                    } else {
                                        StatusTone::Accent
                                    },
                                    true,
                                    format!(
                                        "{} · {}",
                                        app.name,
                                        if app_connected {
                                            s.t("已接入", "Connected")
                                        } else {
                                            s.t("正在接入", "Connecting")
                                        }
                                    ),
                                )
                            })),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(6.0))
                            .child(action_button(
                                "soundpad-apps-refresh",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::RefreshCw),
                                if list_open {
                                    s.t("刷新应用", "Refresh Apps")
                                } else if self.soundpad_app.is_some() {
                                    s.t("切换应用", "Switch App")
                                } else {
                                    s.t("选择应用", "Choose App")
                                },
                                true,
                                cx.listener(|this, _, _, cx| {
                                    this.refresh_soundpad_apps(cx);
                                }),
                            ))
                            .children(list_open.then(|| {
                                icon_button(
                                    "soundpad-apps-close",
                                    sp,
                                    s.t("收起应用列表", "Collapse App List"),
                                    false,
                                    true,
                                    28.0,
                                    Icon::new(IconName::X)
                                        .size(px(14.0))
                                        .text_color(sp.text_secondary),
                                    cx.listener(|this, _, _, cx| {
                                        this.soundpad_apps = None;
                                        cx.notify();
                                    }),
                                )
                            })),
                    ),
            )
            // Compact active-app banner when connected and picker is collapsed
            .children((!list_open).then(|| {
                self.soundpad_app.as_ref().map(|app| {
                    let menu_app = app.clone();
                    let app_view = cx.entity().downgrade();
                    let tint_bg = if app_connected {
                        sp.positive_soft
                    } else {
                        sp.accent_soft
                    };
                    let tint_fg = if app_connected {
                        sp.positive
                    } else {
                        sp.accent_text
                    };

                    h_flex()
                        .id(("soundpad-active-app", app.pid as usize))
                        .w_full()
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(10.0))
                        .bg(tint_bg)
                        .border(px(0.5))
                        .border_color(tint_fg)
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .size(px(28.0))
                                        .rounded(px(8.0))
                                        .flex_shrink_0()
                                        .bg(sp.layer_2)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::new(IconName::Volume2)
                                                .size(px(14.0))
                                                .text_color(tint_fg),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(1.0))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(sp.text_primary)
                                                .child(app.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(tint_fg)
                                                .child(if app_connected {
                                                    self.soundpad_app_output.unwrap_or(self.soundpad_output).label(s)
                                                } else {
                                                    s.t("正在建立应用音频捕获...", "Connecting audio loopback...")
                                                }),
                                        ),
                                ),
                        )
                        .child(action_button(
                            "soundpad-app-disconnect",
                            sp,
                            ActionTone::Soft,
                            Some(IconName::Square),
                            s.t("断开", "Disconnect"),
                            true,
                            cx.listener(|this, _, _, cx| {
                                this.stop_soundpad(cx);
                            }),
                        ))
                        .context_menu(move |menu, _, _| {
                            let app_view = app_view.clone();
                            let app = menu_app.clone();
                            playback_menu(menu, s, move |output, cx| {
                                let _ = app_view.update(cx, |this, cx| this.play_soundpad_app_to(app.clone(), output, cx));
                            })
                        })
                })
            }).flatten())
            // Adaptive multi-column Spectrum 2 App Card Grid
            .children(self.soundpad_apps.as_ref().map(|apps| {
                if apps.is_empty() {
                    return h_flex()
                        .w_full()
                        .px(px(14.0))
                        .py(px(12.0))
                        .rounded(px(10.0))
                        .bg(sp.layer_1)
                        .border(px(0.5))
                        .border_color(sp.border_subtle)
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            Icon::new(IconName::VolumeX)
                                .size(px(15.0))
                                .text_color(sp.text_muted),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(sp.text_muted)
                                .child(s.t(
                                    "未检测到正在发声的应用。请先在播放器或浏览器中开始播放，再点击「刷新应用」。",
                                    "No audio apps detected. Start playback in your player or browser, then click Refresh Apps.",
                                )),
                        )
                        .into_any_element();
                }

                let mut grid = v_flex().w_full().gap(px(8.0));
                for chunk in apps.chunks(app_cols) {
                    let mut row = h_flex().w_full().gap(px(8.0));
                    for app in chunk {
                        let name = app.name.clone();
                        let pid = app.pid;
                        let playing = app.playing;
                        let is_selected = active_pid == Some(pid);
                        let duplicate = apps.iter().any(|other| other.pid != pid && other.name == name);
                        let title = if duplicate {
                            format!("{name} ({pid})")
                        } else {
                            name
                        };

                        let subtitle = if is_selected {
                            s.t("当前已接入 · 点击重新连接", "Connected · Click to reconnect").to_string()
                        } else if let Some(detail) = &app.detail {
                            detail.clone()
                        } else if playing {
                            s.t("正在出声 · 点击选择", "Playing · Click to select").to_string()
                        } else {
                            s.t("静音待机 · 点击预设接入", "Idle · Click to route").to_string()
                        };

                        let bg = if is_selected {
                            sp.accent_soft
                        } else if playing {
                            sp.layer_2
                        } else {
                            sp.layer_1
                        };
                        let hover_bg = if is_selected {
                            sp.accent_soft
                        } else {
                            sp.control_bg
                        };
                        let border_color = if is_selected {
                            sp.accent
                        } else if playing {
                            sp.positive
                        } else {
                            sp.border_subtle
                        };

                        let icon_tile_bg = if is_selected {
                            sp.accent
                        } else if playing {
                            sp.positive_soft
                        } else {
                            sp.control_bg
                        };
                        let icon_tile_fg = if is_selected {
                            sp.on_accent
                        } else if playing {
                            sp.positive
                        } else {
                            sp.text_secondary
                        };
                        let icon_name = if is_selected {
                            IconName::Check
                        } else if playing {
                            IconName::Volume2
                        } else {
                            IconName::AppWindow
                        };

                        let app_clone = app.clone();
                        let menu_app = app.clone();
                        let app_view = cx.entity().downgrade();
                        let card = h_flex()
                            .id(("soundpad-app", pid as usize))
                            .flex_1()
                            .min_w_0()
                            .px(px(11.0))
                            .py(px(10.0))
                            .rounded(px(10.0))
                            .bg(bg)
                            .border(px(0.5))
                            .border_color(border_color)
                            .hover(move |st| st.bg(hover_bg))
                            .cursor_pointer()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.play_soundpad_app(app_clone.clone(), cx);
                            }));

                        let card = button_semantics(card, sp, title.clone())
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .size(px(30.0))
                                            .rounded(px(8.0))
                                            .flex_shrink_0()
                                            .bg(icon_tile_bg)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(icon_name)
                                                    .size(px(14.0))
                                                    .text_color(icon_tile_fg),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .overflow_hidden()
                                                    .text_size(px(13.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if is_selected {
                                                        sp.accent_text
                                                    } else {
                                                        sp.text_primary
                                                    })
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .overflow_hidden()
                                                    .text_size(px(11.0))
                                                    .text_color(sp.text_muted)
                                                    .child(subtitle),
                                            ),
                                    ),
                            )
                            .children(is_selected.then(|| {
                                status_badge(sp, StatusTone::Accent, true, s.t("已接入", "Active"))
                            }))
                            .children((!is_selected && playing).then(|| {
                                status_badge(
                                    sp,
                                    StatusTone::Positive,
                                    true,
                                    s.t("出声中", "Live"),
                                )
                            }));

                        row = row.child(card.context_menu(move |menu, _, _| {
                            let app_view = app_view.clone();
                            let app = menu_app.clone();
                            playback_menu(menu, s, move |output, cx| {
                                let _ = app_view.update(cx, |this, cx| this.play_soundpad_app_to(app.clone(), output, cx));
                            })
                        }));
                    }
                    for _ in chunk.len()..app_cols {
                        row = row.child(div().flex_1().min_w_0());
                    }
                    grid = grid.child(row);
                }

                div()
                    .id("soundpad-app-list")
                    .max_h(px(210.0))
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(grid)
                    .into_any_element()
            }))
    }
}
