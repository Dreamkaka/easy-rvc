use crate::i18n::Strings;
use crate::ui::app_view::EasyRvcApp;
use crate::ui::overlays::{block_mouse_events, modal_backdrop};
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, StatusTone, action_button, icon_button, pill_button,
    status_badge,
};
use gpui_kit::assets::IconName;
use gpui_kit::base::FocusTrapElement;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, px,
};

impl EasyRvcApp {
    pub(super) fn render_setup_wizard_dialog(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let vb_ok = self.audio_env.has_vbcable();
        let vb_unavailable = self.audio_env.vbcable_installed_but_unavailable();
        let rt_ok = self.runtime_ready;
        let all_ready = vb_ok && rt_ok;

        block_mouse_events(
            div()
                .id("setup-wizard-backdrop")
                .occlude()
                .absolute()
                .inset_0()
                .bg(modal_backdrop(sp))
                .flex()
                .items_center()
                .justify_center()
                .p(px(20.0)),
        )
        .child(
            block_mouse_events(
                v_flex()
                    .id("runtime-setup-card")
                    .role(Role::Dialog)
                    .aria_label(s.t("首次环境检测与配置", "First-Run Environment Setup"))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            this.dismiss_setup_wizard(window, cx);
                        }
                    }))
                    .w(px(620.0))
                    .max_w_full()
                    .max_h(px(680.0))
                    .overflow_hidden()
                    .rounded(px(16.0))
                    .bg(sp.layer_2)
                    .border(px(0.5))
                    .border_color(if sp.is_dark {
                        sp.border_strong
                    } else {
                        sp.border_subtle
                    })
                    .when(!sp.is_dark, |el| el.shadow_lg()),
            )
            .child(
                v_flex()
                    .id("runtime-setup-scroll")
                    .w_full()
                    .overflow_y_scrollbar()
                    .p(px(24.0))
                    .gap(px(16.0))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .size(px(36.0))
                                            .rounded(px(8.0))
                                            .bg(sp.accent)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::Sparkles)
                                                    .size(px(18.0))
                                                    .text_color(sp.on_accent),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(sp.text_primary)
                                            .child(s.t("首次环境检测与配置", "First-Run Environment Setup")),
                                    ),
                            )
                            .child(icon_button(
                                "wizard-close-x",
                                sp,
                                s.t("关闭向导", "Close Setup"),
                                false,
                                true,
                                28.0,
                                Icon::new(IconName::X)
                                    .size(px(14.0))
                                    .text_color(sp.text_secondary),
                                cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.dismiss_setup_wizard(window, cx);
                                }),
                            )),
                    )
                    // Step 1: GPU PyTorch Inference Runtime
                    .child(
                        v_flex()
                            .w_full()
                            .overflow_hidden()
                            .p(px(16.0))
                            .rounded(px(8.0))
                            .bg(sp.layer_1)
                            .border(px(0.5))
                            .border_color(if rt_ok {
                                sp.positive
                            } else {
                                sp.border_subtle
                            })
                            .gap(px(8.0))
                            .child(self.render_runtime_activity(
                                1,
                                Some(s.t(
                                    "显卡推理依赖（PyTorch CUDA / ROCm）",
                                    "GPU Inference Dependencies (PyTorch CUDA / ROCm)",
                                )),
                                s,
                                sp,
                                cx,
                            )),
                    )
                    // Step 2: VB-CABLE Virtual Audio Driver
                    .child(
                        v_flex()
                            .w_full()
                            .overflow_hidden()
                            .p(px(16.0))
                            .rounded(px(8.0))
                            .bg(sp.layer_1)
                            .border(px(0.5))
                            .border_color(if vb_ok {
                                sp.positive
                            } else {
                                sp.border_subtle
                            })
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
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .text_size(px(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(sp.text_primary)
                                                    .child(s.t(
                                                        "虚拟麦克风驱动（VB-CABLE）",
                                                        "Virtual Microphone Driver (VB-CABLE)",
                                                    )),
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
                                                    s.t("已就绪", "Ready")
                                                } else if vb_unavailable {
                                                    s.t("已安装未启用", "Installed · Inactive")
                                                } else {
                                                    s.t("未安装", "Missing")
                                                },
                                            )),
                                    )
                                    .children((!vb_ok).then(|| {
                                        h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(action_button(
                                                "wizard-refresh-vb",
                                                sp,
                                                ActionTone::Soft,
                                                Some(IconName::RefreshCw),
                                                s.t("刷新", "Check"),
                                                true,
                                                cx.listener(|this, _, _, cx| {
                                                    this.recheck_vbcable(cx);
                                                }),
                                            ))
                                            .child(pill_button(
                                                "wizard-install-vb",
                                                sp,
                                                if vb_unavailable {
                                                    PillTone::Secondary
                                                } else {
                                                    PillTone::Accent
                                                },
                                                Some(if vb_unavailable {
                                                    IconName::Wrench
                                                } else {
                                                    IconName::Download
                                                }),
                                                if self.vbcable_installing {
                                                    s.t("处理中…", "Working…")
                                                } else if vb_unavailable {
                                                    s.t("管理驱动", "Manage Driver")
                                                } else {
                                                    s.t("安装驱动", "Install Driver")
                                                },
                                                false,
                                                cx.listener(|this, _, _, cx| {
                                                    this.trigger_vbcable_install(cx);
                                                }),
                                            ))
                                    })),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_muted)
                                    .child(if vb_ok {
                                        s.t(
                                            "已检测到虚拟麦克风驱动，开启变声后会自动接管系统默认麦克风",
                                            "Virtual cable detected and ready for automatic mic routing",
                                        )
                                    } else if vb_unavailable {
                                        s.t(
                                            "检测到本机已安装 VB-CABLE 驱动，但当前未找到可用录制端点（可能被系统禁用、处于远程桌面音频模式，或刚安装尚未重启电脑）。请启用或重启后点「刷新」，无需重复安装。",
                                            "VB-CABLE driver is installed, but no active endpoint is visible (disabled in Windows Sound, redirected by Remote Desktop, or pending reboot). Enable or restart, then click Check.",
                                        )
                                    } else {
                                        s.t(
                                            "用于将变声后的声音输出到虚拟麦克风（游戏、语音软件与直播工具使用）",
                                            "Routes transformed voice to a virtual microphone for games and voice apps",
                                        )
                                    }),
                            ),
                    )
                    .children(self.vbcable_installing.then(|| {
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_secondary)
                            .child(s.t(
                                "正在下载官方驱动包，请留意管理员权限弹窗，并在弹出的安装窗口中点击「Install Driver」。",
                                "Downloading the official driver. Approve the Windows UAC prompt, then click 'Install Driver' in the popup.",
                            ))
                    }))
                    .children(
                        self.vbcable_install_notice
                            .as_ref()
                            .map(|(message, is_error)| {
                                div()
                                    .text_size(px(12.0))
                                    .text_color(if *is_error {
                                        sp.negative
                                    } else {
                                        sp.text_secondary
                                    })
                                    .child(message.clone())
                            }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_end()
                            .child(if all_ready {
                                pill_button(
                                    "wizard-dismiss",
                                    sp,
                                    PillTone::Accent,
                                    Some(IconName::Check),
                                    s.t("开始使用", "Start Using Easy-RVC"),
                                    false,
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.dismiss_setup_wizard(window, cx);
                                    }),
                                )
                                .into_any_element()
                            } else {
                                action_button(
                                    "wizard-dismiss",
                                    sp,
                                    ActionTone::Soft,
                                    None,
                                    s.t("返回主界面", "Back to Main Window"),
                                    false,
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.dismiss_setup_wizard(window, cx);
                                    }),
                                )
                                .into_any_element()
                            }),
                    ),
            )
            .focus_trap("setup-wizard-focus", &self.setup_wizard_focus),
        )
    }
}
