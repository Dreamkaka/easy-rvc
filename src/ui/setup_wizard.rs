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
        let rt_ok = self.runtime_ready;
        let busy = self.runtime_setup.phase.is_busy();
        let has_supported_gpu = self.gpu_plan.recommended.is_some();
        let all_ready = vb_ok && rt_ok;

        let mut backend_row = div().flex().flex_wrap().gap(px(6.0));
        for (i, backend) in self.gpu_plan.backend_choices().iter().copied().enumerate() {
            let active = self.selected_runtime_backend == Some(backend);
            let base = if s.is_zh() {
                backend.short_label()
            } else {
                backend.short_label_en()
            };
            let label = if Some(backend) == self.gpu_plan.recommended {
                if s.is_zh() {
                    format!("{base}（推荐）")
                } else {
                    format!("{base} (Recommended)")
                }
            } else {
                base.to_string()
            };
            backend_row = backend_row.child(action_button(
                ("wizard-backend", i),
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

        let gpu_hint = if let Some(gfx) = self.gpu_plan.rocm_gfx {
            if s.is_zh() {
                format!(
                    "已识别显卡：{}，推荐原生 ROCm 7 ({gfx})",
                    self.gpu_plan.primary_gpu
                )
            } else {
                format!(
                    "Detected GPU: {}, recommended Native ROCm 7 ({gfx})",
                    self.gpu_plan.primary_gpu
                )
            }
        } else if let Some(rec) = self.gpu_plan.recommended {
            if s.is_zh() {
                format!(
                    "已识别显卡：{}，推荐 {}",
                    self.gpu_plan.primary_gpu,
                    rec.short_label()
                )
            } else {
                format!(
                    "Detected GPU: {}, recommended {}",
                    self.gpu_plan.primary_gpu,
                    rec.short_label_en()
                )
            }
        } else if self.gpu_plan.is_legacy_amd {
            if s.is_zh() {
                format!(
                    "已识别老款 A 卡：{}。实时变声需要 NVIDIA GTX 900/RTX 或 AMD RX 7000/9000 系列显卡，本机音效板试听仍可正常使用。",
                    self.gpu_plan.primary_gpu
                )
            } else {
                format!(
                    "Detected legacy AMD GPU: {}. Realtime voice requires NVIDIA GTX 900+/RTX or AMD RX 7000/9000. Local Soundpad preview still works.",
                    self.gpu_plan.primary_gpu
                )
            }
        } else if s.is_zh() {
            format!(
                "当前设备（{}）未检测到受支持的 NVIDIA / AMD 独立显卡，无法开启实时变声；本机音效板试听可正常使用。",
                self.gpu_plan.primary_gpu
            )
        } else {
            format!(
                "No supported NVIDIA or AMD GPU detected ({}). Realtime voice requires GPU acceleration; local Soundpad preview still works.",
                self.gpu_plan.primary_gpu
            )
        };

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
                    .aria_label(s.t("首次环境配置", "First-Run Environment Setup"))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" && !this.runtime_setup.phase.is_busy() {
                            cx.stop_propagation();
                            this.dismiss_setup_wizard(window, cx);
                        }
                    }))
                    .w(px(580.0))
                    .max_w_full()
                    .max_h(px(640.0))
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
                                        v_flex()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(16.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(sp.text_primary)
                                                    .child(s.t(
                                                        "首次环境配置",
                                                        "First-Run Environment Setup",
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(sp.text_muted)
                                                    .child(s.t(
                                                        "自动检测虚拟声卡与显卡推理环境，免命令行一键配置",
                                                        "Auto-configures virtual audio driver and GPU runtime",
                                                    )),
                                            ),
                                    ),
                            )
                            .children((!busy).then(|| {
                                icon_button(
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
                                )
                            })),
                    )
                    // Step 1: VB-CABLE Virtual Audio Driver
                    .child(
                        v_flex()
                            .w_full()
                            .p(px(16.0))
                            .rounded(px(8.0))
                            .bg(sp.layer_1)
                            .border(px(0.5))
                            .border_color(if vb_ok {
                                sp.positive
                            } else {
                                sp.border_subtle
                            })
                            .gap(px(10.0))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.0))
                                    .child(
                                        v_flex()
                                            .gap(px(4.0))
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(14.0))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(sp.text_primary)
                                                            .child(s.t(
                                                                "1. 虚拟麦克风驱动（VB-CABLE）",
                                                                "1. Virtual Microphone Driver (VB-CABLE)",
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
                                                        } else {
                                                            s.t("未安装", "Missing")
                                                        },
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(sp.text_muted)
                                                    .child(if vb_ok {
                                                        s.t(
                                                            "已检测到虚拟声卡，可一键接管系统麦克风",
                                                            "Virtual cable detected and ready for routing",
                                                        )
                                                    } else {
                                                        s.t(
                                                            "用于将变声输出发送给游戏、语音软件与直播工具",
                                                            "Routes transformed voice to games and chat apps",
                                                        )
                                                    }),
                                            ),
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
                                                PillTone::Accent,
                                                Some(IconName::Download),
                                                if self.vbcable_installing {
                                                    s.t("安装中…", "Installing…")
                                                } else {
                                                    s.t("安装驱动", "Install Driver")
                                                },
                                                false,
                                                cx.listener(|this, _, _, cx| {
                                                    this.trigger_vbcable_install(cx);
                                                }),
                                            ))
                                    })),
                            ),
                    )
                    .children(self.vbcable_installing.then(|| {
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_secondary)
                            .child(s.t(
                                "正在下载官方驱动包，请留意 Windows 管理员权限提示。",
                                "Downloading the official driver. Watch for the Windows administrator prompt.",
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
                    // Step 2: AI Inference Runtime
                    .child(
                        v_flex()
                            .w_full()
                            .p(px(16.0))
                            .rounded(px(8.0))
                            .bg(sp.layer_1)
                            .border(px(0.5))
                            .border_color(if rt_ok {
                                sp.positive
                            } else {
                                sp.border_subtle
                            })
                            .gap(px(12.0))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .text_size(px(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(sp.text_primary)
                                                    .child(s.t(
                                                        "2. AI 变声推理引擎",
                                                        "2. AI Voice Inference Runtime",
                                                    )),
                                            )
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
                                                    s.t("已就绪", "Ready")
                                                } else if busy {
                                                    s.t("配置中", "Installing")
                                                } else {
                                                    s.t("待配置", "Not Installed")
                                                },
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_secondary)
                                    .child(gpu_hint),
                            )
                            .children(
                                ((!rt_ok || busy) && has_supported_gpu).then(|| backend_row),
                            )
                            .children(
                                ((!rt_ok || busy) && has_supported_gpu)
                                    .then(|| self.render_runtime_location(s, sp, cx)),
                            )
                            .child(self.render_runtime_activity(s, sp))
                            .children(
                                (busy
                                    || (!rt_ok
                                        && !self.runtime_probe_pending
                                        && has_supported_gpu))
                                .then(|| {
                                    let can_reuse = self.reusable_local_torch.as_ref().is_some_and(
                                        |c| {
                                            self.selected_runtime_backend.is_none()
                                                || self.selected_runtime_backend == Some(c.backend)
                                        },
                                    );
                                    h_flex()
                                        .w_full()
                                        .justify_end()
                                        .flex_wrap()
                                        .gap(px(8.0))
                                        .children((!busy).then(|| {
                                            action_button(
                                                "wizard-pick-existing-py",
                                                sp,
                                                ActionTone::Soft,
                                                Some(IconName::FolderOpen),
                                                s.t("选择本机已有 Python", "Use Local Python"),
                                                false,
                                                cx.listener(|this, _, _, cx| {
                                                    this.pick_existing_python(cx);
                                                }),
                                            )
                                        }))
                                        .child(if busy {
                                            action_button(
                                                "wizard-cancel-rt",
                                                sp,
                                                ActionTone::Soft,
                                                None,
                                                s.t("取消安装", "Cancel"),
                                                false,
                                                cx.listener(|this, _, _, cx| {
                                                    this.cancel_runtime_install(cx);
                                                }),
                                            )
                                        } else {
                                            pill_button(
                                                "wizard-install-rt",
                                                sp,
                                                PillTone::Accent,
                                                Some(if can_reuse {
                                                    IconName::Sparkles
                                                } else {
                                                    IconName::Download
                                                }),
                                                if can_reuse {
                                                    s.t(
                                                        "复用本机 PyTorch（仅补齐轻量依赖）",
                                                        "Reuse Local PyTorch (Fast)",
                                                    )
                                                } else {
                                                    s.t(
                                                        "一键自动配置推理环境",
                                                        "Install Inference Runtime",
                                                    )
                                                },
                                                false,
                                                cx.listener(|this, _, _, cx| {
                                                    this.start_runtime_install(cx);
                                                }),
                                            )
                                        })
                                }),
                            ),
                    )
                    // Footer actions
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(px(14.0))
                            .pt(px(2.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.0))
                                    .line_height(px(18.0))
                                    .text_color(sp.text_muted)
                                    .child(if all_ready {
                                        s.t(
                                            "随时可在「设置 → 运行环境」中管理显卡后端",
                                            "Manage GPU backends anytime in Settings → Runtime",
                                        )
                                    } else {
                                        s.t(
                                            "跳过后仍可导入模型与本机试听音效，实时变声需先完成以上配置",
                                            "Skipping still allows model import and local sound preview",
                                        )
                                    }),
                            )
                            .child(if all_ready {
                                pill_button(
                                    "wizard-done-enter",
                                    sp,
                                    PillTone::Accent,
                                    Some(IconName::Check),
                                    s.t("进入主界面", "Start Using Easy-RVC"),
                                    false,
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.dismiss_setup_wizard(window, cx);
                                    }),
                                )
                            } else {
                                action_button(
                                    "wizard-skip-later",
                                    sp,
                                    ActionTone::Soft,
                                    None,
                                    if busy {
                                        s.t("后台继续安装", "Run in Background")
                                    } else {
                                        s.t("稍后配置", "Skip for Now")
                                    },
                                    false,
                                    cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.dismiss_setup_wizard(window, cx);
                                    }),
                                )
                            }),
                    ),
            )
            .focus_trap("setup-wizard-focus", &self.setup_wizard_focus),
        )
    }
}
