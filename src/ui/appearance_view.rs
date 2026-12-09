use crate::config::CloseAction;
use crate::i18n::{LanguageSetting, Strings};
use crate::ui::app_view::EasyRvcApp;
use crate::ui::spectrum::{
    Spectrum, hairline, radio_semantics, segmented_picker, surface_card,
};
use crate::ui::theme::{ColorScheme, ThemeMode};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, div, px,
};

impl EasyRvcApp {
    pub(super) fn render_appearance_and_close_card(
        &self,
        s: Strings,
        sp: Spectrum,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme_idx = match self.config.theme_mode {
            ThemeMode::System => 0,
            ThemeMode::Light => 1,
            ThemeMode::Dark => 2,
        };
        let lang_idx = match self.config.language {
            LanguageSetting::Auto => 0,
            LanguageSetting::ZhCn => 1,
            LanguageSetting::EnUs => 2,
            LanguageSetting::JaJp => 3,
        };
        let close_idx = match self.config.close_action {
            CloseAction::Ask => 0,
            CloseAction::MinimizeToTray => 1,
            CloseAction::Exit => 2,
        };

        let mut scheme_row = h_flex()
            .id("settings-color-scheme-group")
            .role(Role::RadioGroup)
            .aria_label(s.t("配色方案", "Color Scheme"))
            .w_full()
            .flex_wrap()
            .gap(px(8.0));
        for (idx, scheme) in ColorScheme::ALL.into_iter().enumerate() {
            let active = self.config.color_scheme == scheme;
            let swatch = scheme.swatch(sp.is_dark);
            let label = scheme.label(s);
            let bg = if active { sp.accent_soft } else { sp.layer_1 };
            let hover_bg = if active { sp.accent_soft_hover } else { sp.control_bg };
            let border = if active { sp.accent } else { sp.border_subtle };

            let pill = h_flex()
                .id(("settings-color-scheme", idx))
                .px(px(12.0))
                .h(px(34.0))
                .rounded(px(9.0))
                .bg(bg)
                .border(px(0.5))
                .border_color(border)
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(move |st| st.bg(hover_bg))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_color_scheme(scheme, window, cx);
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        this.set_color_scheme(scheme, window, cx);
                    }
                }))
                .child(div().size(px(11.0)).rounded_full().bg(swatch))
                .child(
                    div()
                        .text_size(px(12.0))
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
                )
                .children(active.then(|| {
                    Icon::new(IconName::Check)
                        .size(px(13.0))
                        .text_color(sp.accent_text)
                }));

            scheme_row = scheme_row.child(radio_semantics(pill, sp, label, active));
        }

        let theme_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("明暗模式", "Brightness Mode")),
            )
            .child(segmented_picker(
                "theme-segmented",
                sp,
                vec![
                    SharedString::from(s.t("跟随系统", "System")),
                    SharedString::from(s.t("浅色", "Light")),
                    SharedString::from(s.t("深色", "Dark")),
                ],
                Some(theme_idx),
                true,
                cx.listener(|this, ix: &usize, window, cx| {
                    let mode = match *ix {
                        0 => ThemeMode::System,
                        1 => ThemeMode::Light,
                        _ => ThemeMode::Dark,
                    };
                    this.set_theme_mode(mode, window, cx);
                }),
            ));

        let lang_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("界面语言", "Language")),
            )
            .child(segmented_picker(
                "lang-segmented",
                sp,
                vec![
                    SharedString::from(s.t("自动", "Auto")),
                    SharedString::from("简体中文"),
                    SharedString::from("English"),
                    SharedString::from("日本語"),
                ],
                Some(lang_idx),
                true,
                cx.listener(|this, ix: &usize, window, cx| {
                    let lang = match *ix {
                        0 => LanguageSetting::Auto,
                        1 => LanguageSetting::ZhCn,
                        2 => LanguageSetting::EnUs,
                        _ => LanguageSetting::JaJp,
                    };
                    this.set_language(lang, window, cx);
                }),
            ));

        let close_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(sp.text_secondary)
                    .child(s.t("关闭窗口时", "When Closing Window")),
            )
            .child(segmented_picker(
                "close-segmented",
                sp,
                vec![
                    SharedString::from(s.t("每次询问", "Ask")),
                    SharedString::from(s.t("收进托盘", "Tray")),
                    SharedString::from(s.t("直接退出", "Exit")),
                ],
                Some(close_idx),
                true,
                cx.listener(|this, ix: &usize, _, cx| {
                    this.config.close_action = match *ix {
                        0 => CloseAction::Ask,
                        1 => CloseAction::MinimizeToTray,
                        _ => CloseAction::Exit,
                    };
                    this.config.save();
                    cx.notify();
                }),
            ));

        let controls = if wide {
            v_flex()
                .w_full()
                .gap(px(14.0))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(14.0))
                        .child(theme_col)
                        .child(close_col),
                )
                .child(lang_col)
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap(px(14.0))
                .child(theme_col)
                .child(lang_col)
                .child(close_col)
                .into_any_element()
        };

        surface_card(sp)
            .gap(px(16.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(sp.text_primary)
                    .child(s.t("外观、配色与关闭行为", "Appearance, Palette & Close")),
            )
            .child(
                v_flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(sp.text_secondary)
                            .child(s.t("配色方案", "Color Palette")),
                    )
                    .child(scheme_row),
            )
            .child(hairline(sp))
            .child(controls)
    }
}
