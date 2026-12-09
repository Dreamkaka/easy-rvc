use crate::i18n::Strings;
use crate::ui::app_view::EasyRvcApp;
use crate::ui::overlays::{block_mouse_events, modal_backdrop};
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, action_button, pill_button, spectrum_checkbox,
};
use gpui_kit::base::FocusTrapElement;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, px,
};

impl EasyRvcApp {
    pub(super) fn render_close_dialog(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let remember = self.close_dialog_remember;
        let voice_active = self.enabled || self.mic_route_active || self.telemetry.running;
        let runtime_installing = self.runtime_setup.phase.is_installing();
        let runtime_probing = self.runtime_setup.phase.is_probing();
        let mic_testing = self.mic_tester.is_active();
        let close_prompt = if runtime_installing {
            s.t(
                "正在后台下载并安装显卡推理依赖。最小化到托盘可继续完成安装，直接退出会中断安装进度。",
                "GPU runtime dependencies are currently installing. Minimize to tray to let installation finish, or exit to cancel it.",
            )
        } else if voice_active {
            s.t(
                "实时变声正在运行。要收进右下角托盘继续在后台变声，还是直接退出并恢复原麦克风？",
                "Voice changing is active. Minimize to the tray to keep running, or exit and restore your microphone?",
            )
        } else if runtime_probing {
            s.t(
                "正在扫描本地显卡推理环境。最小化到托盘可继续在后台检测，或直接退出程序。",
                "Scanning local directories for a GPU runtime. Minimize to tray to finish in the background, or exit now.",
            )
        } else if mic_testing {
            s.t(
                "当前正在进行本机麦克风测试。收进托盘或直接退出都会自动停止试麦。",
                "Local microphone test is active. Minimizing to tray or exiting will stop the test automatically.",
            )
        } else {
            s.t(
                "当前处于待机状态。要收进右下角托盘以便快捷键随时唤起，还是直接退出程序？",
                "Easy-RVC is currently idle. Minimize to the system tray for quick access, or exit now?",
            )
        };

        block_mouse_events(
            div()
                .id("close-dialog-backdrop")
                .occlude()
                .absolute()
                .inset_0()
                .bg(modal_backdrop(sp))
                .flex()
                .items_center()
                .justify_center(),
        )
        .child(
            block_mouse_events(
                v_flex()
                    .id("close-dialog-card")
                    .role(Role::Dialog)
                    .aria_label(s.t("关闭窗口", "Close Window"))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            this.cancel_close(window, cx);
                        }
                    }))
                    .w(px(430.0))
                    .p(px(24.0))
                    .rounded(px(16.0))
                    .bg(sp.layer_2)
                    .border(px(0.5))
                    .border_color(if sp.is_dark {
                        sp.border_strong
                    } else {
                        sp.border_subtle
                    })
                    .when(!sp.is_dark, |el| el.shadow_lg())
                    .gap(px(14.0)),
            )
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(sp.text_primary)
                    .child(s.t("关闭窗口", "Close Window")),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(sp.text_secondary)
                    .child(close_prompt),
            )
            .child(spectrum_checkbox(
                "close-remember-checkbox",
                sp,
                remember,
                s.t("记住我的选择，下次不再提示", "Remember my choice"),
                cx.listener(|this, checked: &bool, _, cx| {
                    cx.stop_propagation();
                    this.close_dialog_remember = *checked;
                    cx.notify();
                }),
            ))
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .gap(px(8.0))
                    .mt(px(6.0))
                    .child(action_button(
                        "btn-close-cancel",
                        sp,
                        ActionTone::Quiet,
                        None,
                        s.t("取消", "Cancel"),
                        false,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.cancel_close(window, cx);
                        }),
                    ))
                    .child(pill_button(
                        "btn-close-exit",
                        sp,
                        PillTone::Negative,
                        None,
                        s.t("直接退出", "Exit"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.confirm_close_exit(cx);
                        }),
                    ))
                    .child(pill_button(
                        "btn-close-tray",
                        sp,
                        PillTone::Accent,
                        None,
                        s.t("最小化到后台", "Minimize to Tray"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.confirm_close_minimize(cx);
                        }),
                    )),
            )
            .focus_trap("close-dialog-focus", &self.close_dialog_focus),
        )
    }
}
