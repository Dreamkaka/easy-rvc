use crate::i18n::Strings;
use crate::ui::app_view::EasyRvcApp;
use crate::ui::overlays::{block_mouse_events, modal_backdrop};
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, action_button, icon_button, pill_button,
};
use crate::ui::state::BannerNotice;
use gpui_kit::assets::IconName;
use gpui_kit::base::FocusTrapElement;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    ClipboardItem, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Role, StatefulInteractiveElement, Styled, div, px,
};

impl EasyRvcApp {
    pub(super) fn render_engine_logs_dialog(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let logs = self.engine.recent_logs();
        let error_summary = self
            .telemetry
            .model_error
            .clone()
            .or_else(|| self.telemetry.last_error.clone())
            .unwrap_or_else(|| {
                s.t(
                    "音频引擎意外退出，请检查日志并重试。",
                    "Audio engine exited unexpectedly.",
                )
                .to_string()
            });
        let full_log_text = if logs.is_empty() {
            error_summary.clone()
        } else {
            logs.join("\n")
        };
        let copy_payload = full_log_text.clone();

        div()
            .id("engine-logs-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .bg(modal_backdrop(sp))
            .flex()
            .items_center()
            .justify_center()
            .p(px(20.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.dismiss_engine_logs(window, cx);
            }))
            .child(
                block_mouse_events(
                    v_flex()
                        .id("engine-logs-card")
                        .role(Role::Dialog)
                        .aria_label(s.t("引擎诊断日志", "Engine Diagnostic Logs"))
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "escape" {
                                cx.stop_propagation();
                                this.dismiss_engine_logs(window, cx);
                            }
                        }))
                        .w(px(600.0))
                        .max_w_full()
                        .max_h(px(520.0))
                        .p(px(22.0))
                        .rounded(px(16.0))
                        .bg(sp.layer_2)
                        .border(px(0.5))
                        .border_color(sp.border_strong)
                        .when(!sp.is_dark, |el| el.shadow_lg())
                        .gap(px(14.0)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Icon::new(IconName::CircleAlert)
                                        .size(px(16.0))
                                        .text_color(sp.negative),
                                )
                                .child(
                                    div()
                                        .text_size(px(16.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(sp.text_primary)
                                        .child(s.t("引擎诊断日志", "Engine Diagnostic Logs")),
                                ),
                        )
                        .child(icon_button(
                            "engine-logs-close-x",
                            sp,
                            s.t("关闭", "Close"),
                            false,
                            true,
                            28.0,
                            Icon::new(IconName::X)
                                .size(px(14.0))
                                .text_color(sp.text_secondary),
                            cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.dismiss_engine_logs(window, cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(sp.negative_soft)
                        .text_size(px(12.0))
                        .text_color(sp.negative)
                        .child(error_summary),
                )
                .child(
                    div()
                        .id("engine-logs-scroll")
                        .w_full()
                        .h(px(260.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(sp.layer_0)
                        .border(px(0.5))
                        .border_color(sp.border_subtle)
                        .overflow_y_scrollbar()
                        .child(
                            div()
                                .w_full()
                                .text_size(px(12.0))
                                .text_color(sp.text_secondary)
                                .child(full_log_text),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.0))
                        .child(action_button(
                            "btn-copy-full-diagnostics",
                            sp,
                            ActionTone::Soft,
                            Some(IconName::Copy),
                            s.t("复制诊断报告", "Copy Diagnostics"),
                            false,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.copy_diagnostics_report(cx);
                            }),
                        ))
                        .child(action_button(
                            "btn-copy-engine-logs",
                            sp,
                            ActionTone::Soft,
                            None,
                            s.t("复制日志", "Copy Logs"),
                            false,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    copy_payload.clone(),
                                ));
                                let s = this.strings();
                                this.banner_notice = Some(BannerNotice::info(s.t(
                                    "已复制最近引擎日志到剪贴板",
                                    "Copied recent engine logs to clipboard",
                                )));
                                cx.notify();
                            }),
                        ))
                        .child(pill_button(
                            "btn-retry-engine-from-logs",
                            sp,
                            PillTone::Accent,
                            Some(IconName::RefreshCw),
                            s.t("重新加载变声", "Reload Voice"),
                            false,
                            cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.dismiss_engine_logs(window, cx);
                                this.retry_voice_start(cx);
                            }),
                        )),
                )
                .focus_trap("engine-logs-focus", &self.engine_logs_focus),
            )
    }
}
