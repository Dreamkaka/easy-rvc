use crate::engine_bridge::ModelLoadState;
use crate::i18n::Strings;
use crate::scanner::VoiceModel;
use crate::ui::app_view::{ActiveTab, EasyRvcApp, model_load_label};
use crate::ui::spectrum::{
    ActionTone, PillTone, Spectrum, StatusTone, action_button, button_semantics, hairline, icon_button, kbd_chip,
    pill_button, segmented_picker, spectrum_slider, spectrum_switch, status_badge,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Icon, Sizable, h_flex, v_flex};
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Toggled, div, px, relative,
};
use std::collections::BTreeSet;

const ROOT_CATEGORY_KEY: &str = "__root__";

impl EasyRvcApp {
    pub fn render_home_tab(
        &self,
        s: Strings,
        sp: Spectrum,
        content_w: f32,
        content_h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.models.is_empty() {
            return self.render_model_library_pane(s, sp, content_w, false, cx).into_any_element();
        }
        let dual_pane = content_w >= 740.0;

        if dual_pane {
            let inspector_w = (content_w * 0.34).clamp(312.0, 412.0);
            let library_w = (content_w - inspector_w).max(360.0);

            h_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .child(self.render_model_library_pane(s, sp, library_w, false, cx))
                .child(self.render_inspector_pane(s, sp, inspector_w, cx))
                .into_any_element()
        } else {
            let library_h = (content_h * 0.48).clamp(240.0, 440.0);

            div()
                .id("home-compact-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scrollbar()
                .child(
                    v_flex()
                        .w_full()
                        .p(px(16.0))
                        .gap(px(14.0))
                        .child(
                            div()
                                .rounded(px(12.0))
                                .bg(sp.layer_2)
                                .border(px(0.5))
                                .border_color(sp.border_subtle)
                                .p(px(16.0))
                                .child(self.render_master_block(s, sp, cx)),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(library_h))
                                .rounded(px(12.0))
                                .bg(sp.layer_2)
                                .border(px(0.5))
                                .border_color(sp.border_subtle)
                                .overflow_hidden()
                                .child(self.render_model_library_pane(
                                    s,
                                    sp,
                                    content_w - 32.0,
                                    true,
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .rounded(px(12.0))
                                .bg(sp.layer_2)
                                .border(px(0.5))
                                .border_color(sp.border_subtle)
                                .p(px(16.0))
                                .child(self.render_pitch_block(s, sp, cx)),
                        )
                        .child(
                            div()
                                .rounded(px(12.0))
                                .bg(sp.layer_2)
                                .border(px(0.5))
                                .border_color(sp.border_subtle)
                                .p(px(16.0))
                                .child(self.render_noise_block(s, sp, cx)),
                        ),
                )
                .into_any_element()
        }
    }

    fn render_model_library_pane(
        &self,
        s: Strings,
        sp: Spectrum,
        pane_w: f32,
        compact_card: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected_path = self.config.selected_model_path.clone().unwrap_or_default();

        // Collect unique top-level folder categories from scanned models
        let mut categories = BTreeSet::new();
        let mut has_root = false;
        for m in &self.models {
            if let Some(cat) = m.category() {
                categories.insert(cat.to_string());
            } else {
                has_root = true;
            }
        }
        let show_categories = !categories.is_empty();

        let query = self.model_search_query.trim().to_lowercase();
        let active_cat = self.selected_model_category.as_deref();

        let filtered_models: Vec<(usize, &VoiceModel)> = self
            .models
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                let cat_ok = match active_cat {
                    None => true,
                    Some(ROOT_CATEGORY_KEY) => m.category().is_none(),
                    Some(target) => m.category() == Some(target),
                };
                if !cat_ok {
                    return false;
                }
                query.is_empty() || m.display_name.to_lowercase().contains(&query)
            })
            .collect();

        let pad_x = if compact_card { 14.0 } else { 22.0 };
        let pad_top = if compact_card { 14.0 } else { 18.0 };
        let inner_w = (pane_w - pad_x * 2.0).max(260.0);
        let grid_cols: usize = if inner_w >= 820.0 {
            3
        } else if inner_w >= 470.0 {
            2
        } else {
            1
        };

        // Top header bar
        let header = h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                h_flex()
                    .items_center()
                    .gap(px(10.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(if compact_card { 16.0 } else { 20.0 }))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(s.t("声音模型库", "Voice Models")),
                    )
                    .child(status_badge(
                        sp,
                        StatusTone::Neutral,
                        false,
                        if filtered_models.len() == self.models.len() {
                            if s.is_zh() {
                                format!("{} 个模型", self.models.len())
                            } else {
                                format!("{} models", self.models.len())
                            }
                        } else if s.is_zh() {
                            format!("{} / {}", filtered_models.len(), self.models.len())
                        } else {
                            format!("{} of {}", filtered_models.len(), self.models.len())
                        },
                    )),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(6.0))
                    // Grid / List view switcher
                    .child(
                        h_flex()
                            .p(px(2.0))
                            .rounded(px(8.0))
                            .bg(sp.control_bg)
                            .gap(px(2.0))
                            .child(icon_button(
                                "view-mode-grid",
                                sp,
                                s.t("网格视图", "Grid View"),
                                self.model_grid_view,
                                true,
                                24.0,
                                Icon::new(IconName::LayoutGrid).size(px(13.0)).text_color(
                                    if self.model_grid_view {
                                        sp.inverse_fg
                                    } else {
                                        sp.text_secondary
                                    },
                                ),
                                cx.listener(|this, _, _, cx| {
                                    this.model_grid_view = true;
                                    cx.notify();
                                }),
                            ))
                            .child(icon_button(
                                "view-mode-list",
                                sp,
                                s.t("列表视图", "List View"),
                                !self.model_grid_view,
                                true,
                                24.0,
                                Icon::new(IconName::List).size(px(13.0)).text_color(
                                    if !self.model_grid_view {
                                        sp.inverse_fg
                                    } else {
                                        sp.text_secondary
                                    },
                                ),
                                cx.listener(|this, _, _, cx| {
                                    this.model_grid_view = false;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(action_button(
                        "home-open-models-dir",
                        sp,
                        ActionTone::Soft,
                        Some(IconName::FolderOpen),
                        s.t("打开目录", "Open Folder"),
                        true,
                        cx.listener(|this, _, _, _| {
                            this.open_models_folder();
                        }),
                    ))
                    .child(action_button(
                        "home-rescan-models",
                        sp,
                        ActionTone::Soft,
                        Some(IconName::RefreshCw),
                        s.t("刷新", "Refresh"),
                        true,
                        cx.listener(|this, _, window, cx| {
                            this.rescan_models(window, cx);
                        }),
                    )),
            );

        // Search input + category filter chips
        let search_bar = (!self.models.is_empty()).then(|| {
            v_flex()
                .w_full()
                .gap(px(10.0))
                .child(
                    Input::new(&self.model_search_input)
                        .small()
                        .cleanable(true)
                        .prefix(
                            Icon::new(IconName::Search)
                                .size(px(14.0))
                                .text_color(sp.text_muted),
                        ),
                )
                .children(show_categories.then(|| {
                    let mut chips = div().flex().flex_wrap().items_center().gap(px(6.0));
                    let all_selected = active_cat.is_none();
                    chips = chips.child(action_button(
                        "cat-filter-all",
                        sp,
                        if all_selected {
                            ActionTone::Selected
                        } else {
                            ActionTone::Soft
                        },
                        None,
                        s.t("全部", "All"),
                        true,
                        cx.listener(|this, _, _, cx| {
                            this.selected_model_category = None;
                            cx.notify();
                        }),
                    ));

                    for (ci, cat) in categories.iter().enumerate() {
                        let is_active = active_cat == Some(cat.as_str());
                        let cat_owned = cat.clone();
                        chips = chips.child(action_button(
                            ("cat-filter", ci),
                            sp,
                            if is_active {
                                ActionTone::Selected
                            } else {
                                ActionTone::Soft
                            },
                            None,
                            cat.clone(),
                            true,
                            cx.listener(move |this, _, _, cx| {
                                this.selected_model_category = Some(cat_owned.clone());
                                cx.notify();
                            }),
                        ));
                    }

                    if has_root {
                        let root_active = active_cat == Some(ROOT_CATEGORY_KEY);
                        chips = chips.child(action_button(
                            "cat-filter-root",
                            sp,
                            if root_active {
                                ActionTone::Selected
                            } else {
                                ActionTone::Soft
                            },
                            None,
                            s.t("根目录", "Root"),
                            true,
                            cx.listener(|this, _, _, cx| {
                                this.selected_model_category = Some(ROOT_CATEGORY_KEY.to_string());
                                cx.notify();
                            }),
                        ));
                    }

                    chips
                }))
        });

        // Scrollable full-height model list / adaptive grid
        let body = if self.models.is_empty() {
            v_flex()
                .flex_1()
                .w_full()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .py(px(32.0))
                .child(
                    div()
                        .size(px(48.0))
                        .rounded(px(14.0))
                        .bg(sp.control_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(IconName::AudioWaveform)
                                .size(px(22.0))
                                .text_color(sp.text_muted),
                        ),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(sp.text_primary)
                        .child(s.t("还没有声音模型", "No Voice Models Yet")),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(sp.text_muted)
                        .child(s.t(
                            "选择存放 .pth 模型的文件夹，子文件夹也会自动扫描。",
                            "Choose the folder containing your .pth models. Subfolders are scanned too.",
                        )),
                )
                .child(
                    h_flex().gap(px(8.0))
                        .child(pill_button(
                            "home-pick-models-folder", sp, PillTone::Accent, Some(IconName::FolderOpen),
                            s.t("选择模型文件夹", "Choose Models Folder"), false,
                            cx.listener(|this, _, window, cx| this.pick_models_folder(window, cx)),
                        ))
                        .child(action_button(
                            "goto-settings-models", sp, ActionTone::Soft, Some(IconName::Download),
                            s.t("查找下载地址", "Find Download Links"), false,
                            cx.listener(|this, _, _, cx| {
                                this.active_tab = ActiveTab::Settings;
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element()
        } else if filtered_models.is_empty() {
            v_flex()
                .flex_1()
                .w_full()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .py(px(32.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(sp.text_muted)
                        .child(s.t("没有找到匹配的声音模型", "No matching voice models")),
                )
                .children(active_cat.is_some().then(|| {
                    action_button(
                        "clear-cat-filter",
                        sp,
                        ActionTone::Soft,
                        None,
                        s.t("查看全部分类", "Show All Categories"),
                        true,
                        cx.listener(|this, _, _, cx| {
                            this.selected_model_category = None;
                            cx.notify();
                        }),
                    )
                }))
                .into_any_element()
        } else if self.model_grid_view {
            let mut rows = v_flex().w_full().gap(px(10.0)).pb(px(18.0));

            for chunk in filtered_models.chunks(grid_cols) {
                let mut row = h_flex().w_full().gap(px(10.0));
                for &(idx, m) in chunk {
                    row = row.child(self.render_model_card(idx, m, &selected_path, s, sp, cx));
                }
                for _ in chunk.len()..grid_cols {
                    row = row.child(div().flex_1().min_w_0());
                }
                rows = rows.child(row);
            }

            div()
                .id("model-library-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scrollbar()
                .child(rows)
                .into_any_element()
        } else {
            let rows = v_flex()
                .w_full()
                .gap(px(4.0))
                .pb(px(18.0))
                .children(filtered_models.into_iter().map(|(idx, m)| {
                    self.render_model_row(idx, m, &selected_path, s, sp, cx)
                }));

            div()
                .id("model-library-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scrollbar()
                .child(rows)
                .into_any_element()
        };

        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .px(px(pad_x))
            .pt(px(pad_top))
            .gap(px(12.0))
            .child(header)
            .children(search_bar)
            .child(body)
    }

    fn render_model_card(
        &self,
        idx: usize,
        m: &VoiceModel,
        selected_path: &str,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pth_str = m.pth_path.to_string_lossy().to_string();
        let is_selected = pth_str == selected_path;
        let saved_pitch = self.config.pitch_for_model(Some(&pth_str));
        let pitch_str = if saved_pitch > 0 {
            format!("+{saved_pitch}")
        } else {
            format!("{saved_pitch}")
        };
        let has_index = m.index_path.is_some();
        let folder = m
            .folder_path()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| s.t("根目录", "Root").to_string());

        let bg = if is_selected {
            sp.accent_soft
        } else {
            sp.layer_2
        };
        let hover_bg = if is_selected {
            sp.accent_soft
        } else {
            sp.layer_2_hover
        };

        let mut card = v_flex()
            .id(("model-card", idx))
            .flex_1()
            .min_w_0()
            .p(px(12.0))
            .rounded(px(11.0))
            .bg(bg)
            .cursor_pointer()
            .gap(px(10.0))
            .hover(move |st| st.bg(hover_bg))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_model(pth_str.clone(), window, cx);
            }));

        card = if is_selected {
            card.border(px(0.5)).border_color(sp.accent)
        } else {
            card.border(px(0.5)).border_color(sp.border_subtle)
        };

        button_semantics(card, sp, m.display_name.clone())
            .aria_toggled(if is_selected { Toggled::True } else { Toggled::False })
            .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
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
                                .bg(if is_selected {
                                    sp.accent
                                } else {
                                    sp.control_bg
                                })
                                .child(
                                    Icon::new(if is_selected {
                                        IconName::Check
                                    } else {
                                        IconName::AudioWaveform
                                    })
                                    .size(px(14.0))
                                    .text_color(if is_selected {
                                        sp.on_accent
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
                                .text_color(if is_selected {
                                    sp.accent
                                } else {
                                    sp.text_primary
                                })
                                .child(m.short_name().to_string()),
                        ),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(6.0))
                        .flex_shrink_0()
                        .bg(if is_selected {
                            sp.layer_2
                        } else {
                            sp.control_bg
                        })
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_selected {
                            sp.accent
                        } else {
                            sp.text_secondary
                        })
                        .child(pitch_str),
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
                        .child(folder),
                )
                .children(has_index.then(|| {
                    div()
                        .px(px(5.5))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .flex_shrink_0()
                        .bg(sp.control_bg)
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(sp.text_muted)
                        .child("IDX")
                })),
        )
    }

    fn render_model_row(
        &self,
        idx: usize,
        m: &VoiceModel,
        selected_path: &str,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pth_str = m.pth_path.to_string_lossy().to_string();
        let is_selected = pth_str == selected_path;
        let saved_pitch = self.config.pitch_for_model(Some(&pth_str));
        let pitch_str = if saved_pitch > 0 {
            format!("+{saved_pitch}")
        } else {
            format!("{saved_pitch}")
        };
        let folder = m
            .folder_path()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| s.t("根目录", "Root").to_string());

        let bg = if is_selected {
            sp.accent_soft
        } else {
            sp.layer_2
        };
        let hover_bg = if is_selected {
            sp.accent_soft
        } else {
            sp.layer_2_hover
        };

        let mut row = h_flex()
            .id(("model-row", idx))
            .w_full()
            .h(px(42.0))
            .px(px(12.0))
            .rounded(px(9.0))
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .bg(bg)
            .cursor_pointer()
            .hover(move |st| st.bg(hover_bg))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_model(pth_str.clone(), window, cx);
            }));

        row = if is_selected {
            row.border(px(0.5)).border_color(sp.accent)
        } else {
            row.border(px(0.5)).border_color(sp.border_subtle)
        };

        button_semantics(row, sp, m.display_name.clone())
            .aria_toggled(if is_selected { Toggled::True } else { Toggled::False })
            .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .size(px(18.0))
                        .rounded_full()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if is_selected {
                            sp.accent
                        } else {
                            sp.control_bg
                        })
                        .children(is_selected.then(|| {
                            Icon::new(IconName::Check)
                                .size(px(11.0))
                                .text_color(sp.on_accent)
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_size(px(14.0))
                        .font_weight(if is_selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if is_selected {
                            sp.accent
                        } else {
                            sp.text_primary
                        })
                        .child(m.short_name().to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(sp.text_muted)
                        .child(folder),
                ),
        )
        .child(
            h_flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(6.0))
                .children(m.index_path.is_some().then(|| {
                    div()
                        .px(px(5.5))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(sp.control_bg)
                        .text_size(px(12.0))
                        .text_color(sp.text_muted)
                        .child("IDX")
                }))
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(6.0))
                        .bg(sp.control_bg)
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(sp.text_secondary)
                        .child(pitch_str),
                ),
        )
    }

    fn render_inspector_pane(
        &self,
        s: Strings,
        sp: Spectrum,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("home-inspector-scroll")
            .w(px(width))
            .flex_shrink_0()
            .h_full()
            .bg(sp.layer_2)
            .border_l(px(0.5))
            .border_color(sp.border_subtle)
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .p(px(18.0))
                    .gap(px(18.0))
                    .child(self.render_master_block(s, sp, cx))
                    .child(hairline(sp))
                    .child(self.render_pitch_block(s, sp, cx))
                    .child(hairline(sp))
                    .child(self.render_noise_block(s, sp, cx)),
            )
    }

    fn render_master_block(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on = self.enabled;
        let status = self.telemetry.model_load;
        let title = if status != ModelLoadState::Idle {
            model_load_label(status, s)
        } else if on && self.telemetry.running {
            s.t("原声直通", "Mic Passthrough")
        } else if on && self.telemetry.last_error.is_some() {
            s.t("音频启动失败", "Audio Startup Failed")
        } else if on {
            s.t("正在启动音频", "Starting Audio")
        } else {
            s.t("实时变声", "Voice Changer")
        };

        let status_tone = match status {
            ModelLoadState::Ready => StatusTone::Positive,
            ModelLoadState::Failed => StatusTone::Negative,
            _ if on => StatusTone::Accent,
            _ => StatusTone::Neutral,
        };

        let load_progress = match status {
            ModelLoadState::Preparing => Some(0.30f32),
            ModelLoadState::Loading => Some(0.65f32),
            ModelLoadState::WarmingUp => Some(0.90f32),
            _ => None,
        };

        let selected_model = self.selected_model();
        let has_model = selected_model.is_some();
        let selected_name = selected_model
            .map(|m| m.short_name().to_string())
            .unwrap_or_else(|| s.t("未选择声音模型", "No model selected").to_string());

        let load_detail = if status.is_loading() {
            let elapsed = self
                .telemetry
                .model_load_started_at
                .map(|t| t.elapsed().as_secs());
            let detail = self
                .telemetry
                .model_stage_detail
                .clone()
                .or_else(|| self.telemetry.recent_logs.back().cloned())
                .unwrap_or_else(|| model_load_label(status, s).to_string());
            Some(match elapsed {
                Some(sec) => format!("{detail} ({sec}s)"),
                None => detail,
            })
        } else {
            None
        };

        let monitor_output = if on && self.telemetry.running && self.config.monitor_enabled {
            self.telemetry
                .monitor_device
                .as_deref()
                .map(|device| format!("{}{device}", s.t("本地试听设备：", "Monitor device: ")))
                .or_else(|| Some(s.t("本地试听设备不可用", "Monitor device unavailable").into()))
        } else {
            None
        };

        let cta_label = if on && status.is_loading() {
            s.t("取消加载", "Cancel Loading")
        } else if on {
            s.t("停止实时变声", "Stop Voice Changer")
        } else if !has_model {
            s.t("请先选择音色", "Select a Voice First")
        } else {
            s.t("开启实时变声", "Start Voice Changer")
        };
        let cta_tone = if on {
            PillTone::Negative
        } else if !has_model {
            PillTone::Secondary
        } else {
            PillTone::Accent
        };

        v_flex()
            .w_full()
            .gap(px(12.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(status_badge(sp, status_tone, true, title))
                    .child(if self.hotkeys.voice_available {
                        kbd_chip(sp, "Ctrl+Alt+M")
                    } else {
                        status_badge(sp, StatusTone::Notice, false, s.t("Ctrl+Alt+M 不可用", "Ctrl+Alt+M Unavailable"))
                    }),
            )
            // Current voice preview strip
            .child(
                v_flex()
                    .w_full()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(9.0))
                    .bg(sp.layer_1)
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(s.t("当前已选音色", "Active Voice")),
                    )
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(selected_name),
                    )
                    .children(selected_model.and_then(|model| model.folder_path()).map(|folder| {
                        div().text_size(px(12.0)).text_color(sp.text_muted).child(folder.to_owned())
                    }))
                    .children((on && status == ModelLoadState::Ready).then(|| {
                        let input = self.telemetry.input_device.as_deref().unwrap_or(s.t("未知设备", "Unknown device"));
                        let cable = self.audio_env.vbcable_capture.as_ref().map(|device| device.name.as_str())
                            .unwrap_or(s.t("虚拟麦克风", "Virtual microphone"));
                        let output = if self.mic_route_active && s.is_zh() {
                            format!("已设为 Windows 默认麦克风：{cable}")
                        } else if self.mic_route_active {
                            format!("Windows default microphone: {cable}")
                        } else if s.is_zh() {
                            format!("请在聊天软件中选择「{cable}」")
                        } else {
                            format!("Select {cable} in your chat app")
                        };
                        v_flex().gap(px(3.0)).text_size(px(12.0)).text_color(sp.text_secondary)
                            .child(format!("{}{input}", s.t("输入：", "Input: ")))
                            .child(output)
                    }))
                    .children(monitor_output.map(|info| {
                        div()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(info)
                    })),
            )
            // Loading progress track + live step detail
            .children(load_progress.map(|ratio| {
                v_flex()
                    .w_full()
                    .gap(px(5.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(sp.track_bg)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(ratio)).rounded_full().bg(sp.accent)),
                    )
                    .children(load_detail.map(|detail| {
                        div()
                            .w_full()
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(detail)
                    }))
            }))
            // Primary Spectrum 2 Pill CTA
            .child(
                pill_button(
                    "master-power-switch",
                    sp,
                    cta_tone,
                    Some(IconName::Power),
                    cta_label,
                    true,
                    cx.listener(|this, _, _, cx| this.toggle_master_switch(cx)),
                )
                .w_full(),
            )
            // Monitor toggle row
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(px(8.0))
                    .pt(px(2.0))
                    .child(
                        Icon::new(IconName::Headphones).size(px(15.0)).text_color(sp.text_secondary),
                    )
                    .child(spectrum_switch(
                        "toggle-monitor",
                        sp,
                        self.config.monitor_enabled,
                        s.t("听听我的变声", "Monitor My Voice"),
                        cx.listener(|this, checked: &bool, _, cx| {
                            this.set_monitor_enabled(*checked, cx);
                        }),
                    ).flex_1().justify_between()),
            )
    }

    fn render_pitch_block(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pitch = self.current_pitch();
        let presets: [(i32, &str); 5] = [(-12, "-12"), (-6, "-6"), (0, "0"), (6, "+6"), (12, "+12")];
        let preset_idx = presets.iter().position(|(v, _)| *v == pitch);
        let pitch_display = if pitch > 0 {
            format!("+{pitch}")
        } else {
            format!("{pitch}")
        };

        v_flex()
            .w_full()
            .gap(px(10.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        v_flex()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(sp.text_primary)
                                    .child(s.t("音调调节", "Voice Pitch")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(sp.text_muted)
                                    .child(s.t("自动按模型独立记忆", "Saved per model")),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon_button(
                                "pitch-dec",
                                sp,
                                s.t("降低音调", "Lower Pitch"),
                                false,
                                false,
                                26.0,
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("−"),
                                cx.listener(|this, _, window, cx| {
                                    let v = this.current_pitch();
                                    this.set_pitch(v - 1, window, cx);
                                }),
                            ))
                            .child(
                                div()
                                    .min_w(px(38.0))
                                    .h(px(26.0))
                                    .px(px(6.0))
                                    .rounded(px(7.0))
                                    .bg(sp.accent_soft)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(sp.accent_text)
                                    .child(pitch_display),
                            )
                            .child(icon_button(
                                "pitch-inc",
                                sp,
                                s.t("升高音调", "Raise Pitch"),
                                false,
                                false,
                                26.0,
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child("+"),
                                cx.listener(|this, _, window, cx| {
                                    let v = this.current_pitch();
                                    this.set_pitch(v + 1, window, cx);
                                }),
                            )),
                    ),
            )
            .child(spectrum_slider(&self.pitch_slider, &self.pitch_focus, s.t("音调", "Voice Pitch"), sp, true, cx))
            .child(segmented_picker(
                "pitch-presets",
                sp,
                presets
                    .into_iter()
                    .map(|(_, label)| SharedString::from(label))
                    .collect(),
                preset_idx,
                true,
                cx.listener(|this, ix: &usize, window, cx| {
                    let vals = [-12, -6, 0, 6, 12];
                    if let Some(&val) = vals.get(*ix) {
                        this.set_pitch(val, window, cx);
                    }
                }),
            ))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(sp.text_muted)
                    .child(s.t(
                        "同性别 0，男变女 +6/+12，女变男 -6/-12",
                        "Same gender 0, M→F +6/+12, F→M -6/-12",
                    )),
            )
    }

    fn render_noise_block(
        &self,
        s: Strings,
        sp: Spectrum,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let level_ratio = ((self.telemetry.rms_db + 80.0) / 80.0).clamp(0.0, 1.0);
        let gate_ratio = ((self.config.threshold_db + 80.0) / 80.0).clamp(0.0, 1.0);

        v_flex()
            .w_full()
            .gap(px(10.0))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(sp.text_primary)
                            .child(s.t("降噪与门限", "Noise Gate & VAD")),
                    )
                    .child(spectrum_switch(
                        "toggle-vad",
                        sp,
                        self.config.vad_enabled,
                        s.t("只传人声", "Voice Only"),
                        cx.listener(|this, checked: &bool, _, cx| {
                            this.set_vad_enabled(*checked, cx);
                        }),
                    )),
            )
            // Studio live dB meter + gate threshold line
            .child(
                v_flex()
                    .w_full()
                    .gap(px(6.0))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(14.0))
                            .rounded(px(6.0))
                            .bg(sp.layer_0)
                            .border(px(0.5))
                            .border_color(sp.border_subtle)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(level_ratio))
                                    .bg(if self.telemetry.gated {
                                        sp.text_muted.alpha(0.45)
                                    } else {
                                        sp.positive
                                    }),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(relative(gate_ratio))
                                    .w(px(0.5))
                                    .bg(sp.negative),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .text_size(px(12.0))
                            .child(
                                div()
                                    .text_color(sp.text_muted)
                                    .child(if s.is_zh() {
                                        format!("当前 {:.0} dB", self.telemetry.rms_db)
                                    } else {
                                        format!("Input {:.0} dB", self.telemetry.rms_db)
                                    }),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(sp.text_primary)
                                    .child(if s.is_zh() {
                                        format!("门限 {:.0} dB", self.config.threshold_db)
                                    } else {
                                        format!("Gate {:.0} dB", self.config.threshold_db)
                                    }),
                            ),
                    ),
            )
            .child(spectrum_slider(&self.gate_slider, &self.gate_focus, s.t("麦克风音量门限", "Microphone Noise Gate"), sp, false, cx))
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
                            .text_size(px(12.0))
                            .text_color(sp.text_muted)
                            .child(s.t(
                                "红线移到杂音右侧一点即可静音",
                                "Place red line just right of idle noise",
                            )),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(4.0))
                            .child(action_button(
                                "gate-dec",
                                sp,
                                ActionTone::Soft,
                                None,
                                "-2dB",
                                true,
                                cx.listener(|this, _, window, cx| {
                                    let v = this.config.threshold_db - 2.0;
                                    this.set_threshold_db(v, window, cx);
                                }),
                            ))
                            .child(action_button(
                                "gate-inc",
                                sp,
                                ActionTone::Soft,
                                None,
                                "+2dB",
                                true,
                                cx.listener(|this, _, window, cx| {
                                    let v = this.config.threshold_db + 2.0;
                                    this.set_threshold_db(v, window, cx);
                                }),
                            )),
                    ),
            )
    }
}
