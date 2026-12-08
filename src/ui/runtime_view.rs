use crate::i18n::Strings;
use crate::runtime_setup::summarize_runtime_error;
use crate::ui::app_view::EasyRvcApp;
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, StatusTone, action_button, pill_button, status_badge,
    surface_card,
};
use crate::ui::state::truncate_display_path;
use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

impl EasyRvcApp {
    pub(super) fn render_runtime_location(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let needed = self
            .selected_runtime_backend
            .map(|b| b.required_gib())
            .unwrap_or(10);
        let available = self.runtime_free_gib;
        let space = match (s.is_zh(), available) {
            (true, Some(free)) => format!("可用 {free} GiB / 建议预留 {needed} GiB"),
            (false, Some(free)) => format!("{free} GiB free / {needed} GiB recommended"),
            (true, None) => format!("建议预留 {needed} GiB"),
            (false, None) => format!("{needed} GiB recommended"),
        };
        let full_path = self.runtime_root.display().to_string();
        let display_path = truncate_display_path(&self.runtime_root, 2);
        v_flex()
            .gap(px(5.0))
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_secondary)
                            .child(s.t("推理环境存储位置", "Runtime storage")),
                    )
                    .children((!self.runtime_setup.phase.is_busy()).then(|| {
                        action_button(
                            "runtime-choose-folder",
                            sp,
                            ActionTone::Soft,
                            None,
                            s.t("更改", "Change"),
                            false,
                            cx.listener(|this, _, _, cx| this.pick_runtime_folder(cx)),
                        )
                    })),
            )
            .child(
                div()
                    .id("runtime-path-display")
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(7.0))
                    .bg(sp.control_bg)
                    .text_size(px(12.0))
                    .text_color(sp.text_primary)
                    .tooltip(move |window, cx| Tooltip::new(full_path.clone()).build(window, cx))
                    .child(display_path),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_muted)
                    .child(space),
            )
    }

    pub(super) fn render_runtime_activity(&self, s: Strings, sp: Spectrum) -> impl IntoElement {
        let snapshot = &self.runtime_setup;
        let mut status = snapshot.phase.label(s.is_zh()).to_owned();
        if snapshot.phase.is_busy() {
            let elapsed = snapshot.elapsed_secs;
            status.push_str(&format!(" ({}:{:02})", elapsed / 60, elapsed % 60));
        }
        let error = snapshot
            .error
            .as_ref()
            .or(self.runtime_probe_error.as_ref());
        v_flex()
            .gap(px(6.0))
            .children(self.runtime_probe_pending.then(|| {
                h_flex().child(status_badge(
                    sp,
                    StatusTone::Accent,
                    true,
                    s.t("正在检测本地推理环境…", "Probing local runtime…"),
                ))
            }))
            .children((!self.runtime_probe_pending && !status.is_empty()).then(|| {
                if snapshot.phase.is_busy() {
                    h_flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(status_badge(
                            sp,
                            StatusTone::Accent,
                            true,
                            s.t("进行中", "Working"),
                        ))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(sp.text_secondary)
                                .child(status),
                        )
                        .into_any_element()
                } else {
                    div()
                        .text_size(px(12.0))
                        .text_color(sp.text_primary)
                        .child(status)
                        .into_any_element()
                }
            }))
            .children(
                (snapshot.phase.is_busy() && !snapshot.last_log.is_empty()).then(|| {
                    div()
                        .text_size(px(12.0))
                        .text_color(sp.text_muted)
                        .child(snapshot.last_log.clone())
                }),
            )
            .children(error.map(|error| {
                let detail = summarize_runtime_error(error);
                div()
                    .text_size(px(12.0))
                    .text_color(sp.negative)
                    .child(detail)
            }))
            .children((!self.runtime_ready).then(|| {
                self.reusable_local_torch.as_ref().map(|cand| {
                    let count = cand.missing.len();
                    let msg = if s.is_zh() {
                        format!(
                            "已检测到本机现有 GPU PyTorch（{}），可直接复用免重下 10+ GiB 显卡依赖（仅需补齐 {} 个轻量音频包）：{}",
                            cand.summary,
                            count,
                            truncate_display_path(&cand.python, 3)
                        )
                    } else {
                        format!(
                            "Detected existing local GPU PyTorch ({}). Reuse it directly without re-downloading 10+ GiB (only {} small audio packages needed): {}",
                            cand.summary,
                            count,
                            truncate_display_path(&cand.python, 3)
                        )
                    };
                    div()
                        .w_full()
                        .p(px(10.0))
                        .rounded(px(8.0))
                        .bg(sp.positive_soft)
                        .border(px(0.5))
                        .border_color(sp.positive)
                        .text_size(px(12.0))
                        .text_color(sp.text_primary)
                        .child(msg)
                })
            }).flatten())
            .children(self.engine.verified_runtime().map(|runtime| {
                div()
                    .text_size(px(12.0))
                    .text_color(sp.positive)
                    .child(runtime.summary)
            }))
    }

    pub(super) fn render_runtime_env_card(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> Div {
        let rt_ok = self.runtime_ready;
        let busy = self.runtime_setup.phase.is_busy();
        let has_supported_gpu = self.gpu_plan.recommended.is_some();
        let current_py = self
            .engine
            .verified_runtime()
            .map(|runtime| runtime.python.display().to_string());

        let mut backend_chips = div().flex().flex_wrap().gap(px(6.0));
        for (idx, backend) in self.gpu_plan.backend_choices().iter().copied().enumerate() {
            let active = self.selected_runtime_backend == Some(backend);
            let base_label = if s.is_zh() {
                backend.short_label()
            } else {
                backend.short_label_en()
            };
            let label = if Some(backend) == self.gpu_plan.recommended {
                if s.is_zh() {
                    format!("{base_label}（推荐）")
                } else {
                    format!("{base_label} (Recommended)")
                }
            } else {
                base_label.to_string()
            };
            backend_chips = backend_chips.child(action_button(
                ("settings-rt-backend", idx),
                sp,
                if active {
                    ActionTone::Selected
                } else {
                    ActionTone::Soft
                },
                None,
                label,
                true,
                cx.listener(move |this, _, _, cx| {
                    if !this.runtime_setup.phase.is_busy() {
                        this.selected_runtime_backend = Some(backend);
                        cx.notify();
                    }
                }),
            ));
        }

        surface_card(sp)
            .gap(px(14.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .flex_wrap()
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(sp.text_primary)
                                    .child(s.t(
                                        "推理运行环境（显卡后端）",
                                        "AI Inference Runtime (GPU Backend)",
                                    )),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_wrap()
                                    .child(status_badge(
                                        sp,
                                        if rt_ok {
                                            StatusTone::Positive
                                        } else if busy {
                                            StatusTone::Accent
                                        } else {
                                            StatusTone::Notice
                                        },
                                        true,
                                        if rt_ok {
                                            s.t("推理环境已就绪", "Runtime Ready")
                                        } else if busy {
                                            s.t("正在自动配置…", "Installing…")
                                        } else if !has_supported_gpu {
                                            s.t("未检测到受支持显卡", "Unsupported GPU")
                                        } else {
                                            s.t("尚未配置推理环境", "Runtime Missing")
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(sp.text_muted)
                                            .child(self.gpu_plan.primary_gpu.clone()),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(8.0))
                            .child(action_button(
                                "settings-pick-existing-py",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::FolderOpen),
                                s.t("选择已有 Python", "Use Local Python"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.pick_existing_python(cx);
                                }),
                            ))
                            .child(action_button(
                                "settings-reprobe-rt",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::RefreshCw),
                                s.t("重新扫描", "Rescan"),
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.reprobe_runtime(cx);
                                }),
                            ))
                            .child(action_button(
                                "settings-open-wizard",
                                sp,
                                ActionTone::Soft,
                                Some(IconName::Sparkles),
                                s.t("初始化向导", "Setup Wizard"),
                                false,
                                cx.listener(|this, _, window, cx| {
                                    this.open_setup_wizard(window, cx);
                                }),
                            ))
                            .children(
                                (!self.runtime_probe_pending && (busy || has_supported_gpu)).then(
                                    || {
                                        if busy {
                                            action_button(
                                                "settings-cancel-rt",
                                                sp,
                                                ActionTone::Soft,
                                                None,
                                                s.t("取消", "Cancel"),
                                                false,
                                                cx.listener(|this, _, _, cx| {
                                                    this.cancel_runtime_install(cx);
                                                }),
                                            )
                                        } else {
                                            let can_reuse = !rt_ok
                                                && self.reusable_local_torch.as_ref().is_some_and(
                                                    |c| {
                                                        self.selected_runtime_backend.is_none()
                                                            || self.selected_runtime_backend
                                                                == Some(c.backend)
                                                    },
                                                );
                                            pill_button(
                                                "settings-install-rt",
                                                sp,
                                                if rt_ok {
                                                    PillTone::Secondary
                                                } else {
                                                    PillTone::Accent
                                                },
                                                Some(if can_reuse {
                                                    IconName::Sparkles
                                                } else {
                                                    IconName::Download
                                                }),
                                                if rt_ok {
                                                    s.t("切换 / 重装后端", "Switch / Reinstall")
                                                } else if can_reuse {
                                                    s.t("复用本机 PyTorch", "Reuse Local PyTorch")
                                                } else {
                                                    s.t("一键自动配置", "Auto Install")
                                                },
                                                false,
                                                cx.listener(|this, _, _, cx| {
                                                    this.start_runtime_install(cx);
                                                }),
                                            )
                                        }
                                    },
                                ),
                            ),
                    ),
            )
            .children(has_supported_gpu.then_some(backend_chips))
            .children((!has_supported_gpu).then(|| {
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(9.0))
                    .bg(sp.notice_soft)
                    .text_size(px(12.0))
                    .text_color(sp.text_primary)
                    .child(if self.gpu_plan.is_legacy_amd {
                        s.t(
                            "实时 RVC 变声需要 NVIDIA GTX 900/RTX 系列或 AMD RX 7000/9000 系列（ROCm 7）显卡。当前显卡暂不支持实时变声加速，但本地音效板试听可正常使用。",
                            "Realtime RVC requires an NVIDIA GTX 900+/RTX or AMD RX 7000/9000 (ROCm 7) GPU. Local Soundpad preview still works without GPU acceleration.",
                        )
                    } else {
                        s.t(
                            "未检测到受支持的 NVIDIA / AMD 独立显卡。实时变声需要显卡加速支持；您仍可在「音效板」中使用本机扬声器试听功能。",
                            "No supported NVIDIA or AMD discrete GPU was detected. Realtime voice changing requires GPU acceleration; local Soundpad playback remains available.",
                        )
                    })
            }))
            .children(has_supported_gpu.then(|| self.render_runtime_location(s, sp, cx)))
            .child(self.render_runtime_activity(s, sp))
            .children(current_py.map(|path| {
                div()
                    .w_full()
                    .overflow_hidden()
                    .text_size(px(12.0))
                    .text_color(sp.text_muted)
                    .child(if s.is_zh() {
                        format!("当前 Python 引擎：{path}")
                    } else {
                        format!("Active Python runtime: {path}")
                    })
            }))
    }
}
