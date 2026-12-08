use crate::i18n::Strings;
use crate::ui::app_view::EasyRvcApp;
use crate::ui::overlays::block_mouse_events;
use crate::ui::spectrum::{
    POPOVER_BOTTOM_OFFSET, POPOVER_SIDEBAR_GAP, Spectrum, hairline, radio_semantics,
};
use crate::ui::theme::{ColorScheme, ThemeMode};
use gpui_kit::assets::IconName;
use gpui_kit::base::FocusTrapElement;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Role, StatefulInteractiveElement, Styled, div, px,
};

impl EasyRvcApp {
    pub(super) fn render_palette_popover(
        &self,
        s: Strings,
        sp: Spectrum,
        sidebar_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mode_items: [(ThemeMode, &str); 3] = [
            (ThemeMode::Light, s.t("浅色", "Light")),
            (ThemeMode::Dark, s.t("深色", "Dark")),
            (ThemeMode::System, s.t("跟随系统", "System")),
        ];

        let mut mode_list = v_flex()
            .id("popover-mode-group")
            .role(Role::RadioGroup)
            .aria_label(s.t("明暗模式", "Appearance"))
            .w_full()
            .gap(px(2.0));
        for (idx, (mode, label)) in mode_items.into_iter().enumerate() {
            let active = self.config.theme_mode == mode;
            let row = radio_semantics(
                h_flex()
                    .id(("popover-mode", idx))
                    .w_full()
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded(px(7.0))
                    .items_center()
                    .justify_between()
                    .bg(if active {
                        sp.control_bg
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(move |st| st.bg(sp.control_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.set_theme_mode(mode, window, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            this.set_theme_mode(mode, window, cx);
                        }
                    })),
                sp,
                label,
                active,
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(sp.text_primary)
                    .child(label),
            )
            .children(active.then(|| {
                Icon::new(IconName::Check)
                    .size(px(13.0))
                    .text_color(sp.accent_text)
            }));
            mode_list = mode_list.child(row);
        }

        let mut scheme_list = v_flex()
            .id("popover-scheme-group")
            .role(Role::RadioGroup)
            .aria_label(s.t("配色方案", "Color Palette"))
            .w_full()
            .gap(px(2.0));
        for (idx, scheme) in ColorScheme::ALL.into_iter().enumerate() {
            let active = self.config.color_scheme == scheme;
            let swatch = scheme.swatch(sp.is_dark);
            let label = scheme.label(s);
            let row = radio_semantics(
                h_flex()
                    .id(("popover-scheme", idx))
                    .w_full()
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded(px(7.0))
                    .items_center()
                    .justify_between()
                    .bg(if active {
                        sp.accent_soft
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(move |st| {
                        st.bg(if active {
                            sp.accent_soft_hover
                        } else {
                            sp.control_hover
                        })
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.set_color_scheme(scheme, window, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            this.set_color_scheme(scheme, window, cx);
                        }
                    })),
                sp,
                label,
                active,
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(
                        div()
                            .size(px(10.0))
                            .mt(px(1.0))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(swatch),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                sp.accent_text
                            } else {
                                sp.text_primary
                            })
                            .child(label),
                    ),
            )
            .children(active.then(|| {
                Icon::new(IconName::Check)
                    .size(px(13.0))
                    .text_color(sp.accent_text)
            }));
            scheme_list = scheme_list.child(row);
        }

        div()
            .id("palette-popover-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.dismiss_palette_popover(window, cx);
            }))
            .child(
                block_mouse_events(
                    v_flex()
                        .id("palette-popover-panel")
                        .role(Role::Dialog)
                        .aria_label(s.t("外观与配色切换", "Appearance and Color Palette"))
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "escape" {
                                cx.stop_propagation();
                                this.dismiss_palette_popover(window, cx);
                            }
                        }))
                        .absolute()
                        .left(px(sidebar_w + POPOVER_SIDEBAR_GAP))
                        .bottom(px(POPOVER_BOTTOM_OFFSET))
                        .w(px(210.0))
                        .p(px(10.0))
                        .rounded(px(12.0))
                        .bg(sp.layer_2)
                        .border(px(0.5))
                        .border_color(sp.border_strong)
                        .when(!sp.is_dark, |el| el.shadow_lg())
                        .gap(px(8.0)),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(sp.text_muted)
                        .child(s.t("明暗模式", "Appearance")),
                )
                .child(mode_list)
                .child(hairline(sp))
                .child(
                    div()
                        .px(px(6.0))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(sp.text_muted)
                        .child(s.t("配色方案", "Color Palette")),
                )
                .child(scheme_list)
                .focus_trap("palette-popover-focus", &self.palette_popover_focus),
            )
    }
}
