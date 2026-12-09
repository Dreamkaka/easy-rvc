use crate::i18n::Strings;
use crate::runtime_setup::{summarize_runtime_error, SetupPhase};
use crate::ui::app_view::EasyRvcApp;
use crate::ui::spectrum::{
    action_button, status_badge, surface_card, ActionTone, Spectrum, StatusTone,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{div, px, Context, Div, FontWeight, IntoElement, ParentElement, Styled};

impl EasyRvcApp {
    pub(super) fn render_runtime_activity(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let phase = self.runtime_setup.phase;
        let (tone, status) = if self.runtime_ready {
            (StatusTone::Positive, s.t("已就绪", "Ready"))
        } else if phase == SetupPhase::Failed {
            (StatusTone::Negative, s.t("配置失败", "Setup Failed"))
        } else if phase == SetupPhase::Cancelled {
            (StatusTone::Notice, s.t("已取消", "Cancelled"))
        } else {
            (StatusTone::Neutral, s.t("准备中", "Preparing"))
        };
        let installing = phase.is_busy() && phase != SetupPhase::CheckingLocal;
        let can_retry =
            !self.runtime_ready && matches!(phase, SetupPhase::Failed | SetupPhase::Cancelled);
        v_flex()
            .gap(px(8.0))
            .child(
                h_flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_wrap()
                    .child(status_badge(sp, tone, true, status))
                    .children(installing.then(|| {
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_secondary)
                            .child(phase.label(s.is_zh()))
                    }))
                    .children(installing.then(|| {
                        action_button(
                            "cancel-runtime-setup",
                            sp,
                            ActionTone::Soft,
                            None,
                            s.t("取消安装", "Cancel Installation"),
                            false,
                            cx.listener(|this, _, _, cx| this.cancel_runtime_install(cx)),
                        )
                    }))
                    .children(can_retry.then(|| {
                        action_button(
                            "retry-runtime-setup",
                            sp,
                            ActionTone::Soft,
                            Some(IconName::RefreshCw),
                            s.t("重试", "Retry"),
                            false,
                            cx.listener(|this, _, _, cx| this.retry_runtime_setup(cx)),
                        )
                    })),
            )
            .children(self.runtime_setup.error.as_ref().map(|error| {
                let detail = if self.gpu_plan.recommended.is_none()
                    && error == "No supported NVIDIA or AMD GPU detected."
                {
                    format!(
                        "{} ({})",
                        s.t("没有可用的显卡推理环境", "No compatible GPU runtime"),
                        self.gpu_plan.primary_gpu
                    )
                } else {
                    summarize_runtime_error(error)
                };
                div()
                    .text_size(px(12.0))
                    .text_color(sp.negative)
                    .child(detail)
            }))
            .children(self.engine.verified_runtime().map(|runtime| {
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_secondary)
                    .child(runtime.summary)
            }))
    }

    pub(super) fn render_runtime_env_card(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> Div {
        surface_card(sp)
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(sp.text_primary)
                    .child(s.t("变声运行环境", "Voice Runtime")),
            )
            .child(self.render_runtime_activity(s, sp, cx))
    }
}
