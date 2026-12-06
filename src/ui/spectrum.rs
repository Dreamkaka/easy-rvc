use gpui_kit::assets::IconName;
use gpui_kit::base::{
    Slider as BaseSlider, SliderIndicator, SliderThumb, SliderTrack,
};
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{
    App, Axis, ClickEvent, Div, ElementId, Entity, FontWeight, Hsla, InteractiveElement,
    FocusHandle, IntoElement, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Toggled, Window,
    div, px, relative, rgb, rgba,
};
use std::rc::Rc;

/// Light and dark sRGB tokens from Radix Colors. Steps 1–2 are backgrounds,
/// 3–5 are component states, 6–8 are borders, and 11–12 are text.
#[derive(Debug, Clone, Copy)]
pub struct Spectrum {
    pub is_dark: bool,

    // Neutral surface ramp
    pub layer_0: Hsla,
    pub layer_1: Hsla,
    pub layer_2: Hsla,
    pub layer_2_hover: Hsla,

    // Soft-filled Spectrum 2 action control ramp (no heavy outline needed)
    pub control_bg: Hsla,
    pub control_hover: Hsla,
    pub control_active: Hsla,

    // Subtle hairline & interactive borders
    pub border_subtle: Hsla,
    pub border_strong: Hsla,

    // Text hierarchy
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,

    // Indigo accent
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_active: Hsla,
    pub accent_soft: Hsla,
    pub accent_text: Hsla,
    pub on_accent: Hsla,

    // High-contrast inverse selection (Spectrum 2 selected ActionButton / Tooltip)
    pub inverse_bg: Hsla,
    pub inverse_hover: Hsla,
    pub inverse_fg: Hsla,

    // Semantic statuses
    pub positive: Hsla,
    pub positive_soft: Hsla,
    pub negative: Hsla,
    pub negative_button: Hsla,
    pub negative_hover: Hsla,
    pub negative_soft: Hsla,
    pub notice: Hsla,
    pub notice_soft: Hsla,

    // Slider & Switch specifics
    pub track_bg: Hsla,
    pub slider_fill: Hsla,
    pub thumb_bg: Hsla,
    pub thumb_border: Hsla,

    // Scrollbar
    pub scrollbar_thumb: Hsla,
    pub scrollbar_thumb_hover: Hsla,
}

impl Spectrum {
    pub fn of(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                layer_0: rgb(0x111111).into(),
                layer_1: rgb(0x191919).into(),
                layer_2: rgb(0x222222).into(),
                layer_2_hover: rgb(0x2a2a2a).into(),
                control_bg: rgb(0x2a2a2a).into(),
                control_hover: rgb(0x313131).into(),
                control_active: rgb(0x3a3a3a).into(),
                border_subtle: rgb(0x3a3a3a).into(),
                border_strong: rgb(0x606060).into(),
                text_primary: rgb(0xeeeeee).into(),
                text_secondary: rgb(0xb4b4b4).into(),
                text_muted: rgb(0xb4b4b4).into(),
                accent: rgb(0x3e63dd).into(),
                accent_hover: rgb(0x3358d4).into(),
                accent_active: rgb(0x1f2d5c).into(),
                accent_soft: rgb(0x182449).into(),
                accent_text: rgb(0x9eb1ff).into(),
                on_accent: rgb(0xFFFFFF).into(),
                inverse_bg: rgb(0xeeeeee).into(),
                inverse_hover: rgb(0xfcfcfc).into(),
                inverse_fg: rgb(0x202020).into(),
                positive: rgb(0x3dd68c).into(),
                positive_soft: rgb(0x132d21).into(),
                negative: rgb(0xff9592).into(),
                negative_button: rgb(0xce2c31).into(),
                negative_hover: rgb(0x641723).into(),
                negative_soft: rgb(0x3b1219).into(),
                notice: rgb(0xffca16).into(),
                notice_soft: rgb(0x302008).into(),
                track_bg: rgb(0x484848).into(),
                slider_fill: rgb(0xb4b4b4).into(),
                thumb_bg: rgb(0x222222).into(),
                thumb_border: rgb(0xeeeeee).into(),
                scrollbar_thumb: rgba(0xffffff33).into(),
                scrollbar_thumb_hover: rgba(0xffffff4d).into(),
            }
        } else {
            Self {
                is_dark: false,
                layer_0: rgb(0xf0f0f0).into(),
                layer_1: rgb(0xf9f9f9).into(),
                layer_2: rgb(0xfcfcfc).into(),
                layer_2_hover: rgb(0xf0f0f0).into(),
                control_bg: rgb(0xf0f0f0).into(),
                control_hover: rgb(0xe8e8e8).into(),
                control_active: rgb(0xe0e0e0).into(),
                border_subtle: rgb(0xd9d9d9).into(),
                border_strong: rgb(0xbbbbbb).into(),
                text_primary: rgb(0x202020).into(),
                text_secondary: rgb(0x646464).into(),
                text_muted: rgb(0x646464).into(),
                accent: rgb(0x3e63dd).into(),
                accent_hover: rgb(0x3358d4).into(),
                accent_active: rgb(0x1f2d5c).into(),
                accent_soft: rgb(0xedf2fe).into(),
                accent_text: rgb(0x3a5bc7).into(),
                on_accent: rgb(0xFFFFFF).into(),
                inverse_bg: rgb(0x202020).into(),
                inverse_hover: rgb(0x313131).into(),
                inverse_fg: rgb(0xFFFFFF).into(),
                positive: rgb(0x218358).into(),
                positive_soft: rgb(0xe6f6eb).into(),
                negative: rgb(0xce2c31).into(),
                negative_button: rgb(0xce2c31).into(),
                negative_hover: rgb(0x641723).into(),
                negative_soft: rgb(0xfeebec).into(),
                notice: rgb(0xab6400).into(),
                notice_soft: rgb(0xfff7c2).into(),
                track_bg: rgb(0xcecece).into(),
                slider_fill: rgb(0x646464).into(),
                thumb_bg: rgb(0xFFFFFF).into(),
                thumb_border: rgb(0x202020).into(),
                scrollbar_thumb: rgba(0x00000026).into(),
                scrollbar_thumb_hover: rgba(0x0000004d).into(),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    Accent,
    Negative,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionTone {
    /// Spectrum 2 soft gray filled button (no clunky border)
    Soft,
    /// Transparent toolbar button with soft hover fill
    Quiet,
    /// High-contrast selected state (Spectrum 2 dark/inverse chip)
    Selected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Neutral,
    Accent,
    Positive,
    Notice,
    Negative,
}

/// Spectrum 2 pill-shaped primary / destructive / secondary CTA button.
pub fn button_semantics(el: Stateful<Div>, sp: Spectrum, label: impl Into<SharedString>) -> Stateful<Div> {
    el.role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .focus_visible(move |style| style.border(px(0.5)).border_color(sp.accent_text))
}

pub fn pill_button(
    id: impl Into<ElementId>,
    sp: Spectrum,
    tone: PillTone,
    icon: Option<IconName>,
    label: impl Into<SharedString>,
    large: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, hover, fg) = match tone {
        PillTone::Accent => (sp.accent, sp.accent_hover, sp.on_accent),
        PillTone::Negative => (sp.negative_button, sp.negative_hover, sp.on_accent),
        PillTone::Secondary => (sp.control_bg, sp.control_hover, sp.text_primary),
    };

    let label = label.into();
    let mut el = h_flex()
        .id(id)
        .rounded_full()
        .items_center()
        .justify_center()
        .gap(px(if large { 8.0 } else { 6.0 }))
        .px(px(if large { 18.0 } else { 14.0 }))
        .h(px(if large { 38.0 } else { 32.0 }))
        .bg(bg)
        .text_color(fg)
        .text_size(px(if large { 14.0 } else { 12.0 }))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(on_click);

    if let Some(ic) = icon {
        el = el.child(Icon::new(ic).size(px(if large { 15.0 } else { 13.5 })).text_color(fg));
    }
    button_semantics(el, sp, label.clone()).child(label)
}

/// Spectrum 2 rounded-8px Action Button (soft-filled, quiet, or selected).
pub fn action_button(
    id: impl Into<ElementId>,
    sp: Spectrum,
    tone: ActionTone,
    icon: Option<IconName>,
    label: impl Into<SharedString>,
    compact: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, hover, fg) = match tone {
        ActionTone::Soft => (sp.control_bg, sp.control_hover, sp.text_primary),
        ActionTone::Quiet => (
            gpui_kit::transparent_black(),
            sp.control_bg,
            sp.text_secondary,
        ),
        ActionTone::Selected => (sp.inverse_bg, sp.inverse_hover, sp.inverse_fg),
    };

    let label = label.into();
    let mut el = h_flex()
        .id(id)
        .rounded(px(8.0))
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(if compact { 10.0 } else { 12.0 }))
        .h(px(if compact { 28.0 } else { 32.0 }))
        .bg(bg)
        .text_color(fg)
        .text_size(px(12.0))
        .font_weight(if matches!(tone, ActionTone::Selected) {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(on_click);

    if let Some(ic) = icon {
        el = el.child(Icon::new(ic).size(px(if compact { 13.0 } else { 14.0 })).text_color(fg));
    }
    button_semantics(el, sp, label.clone()).child(label)
}

/// Compact square icon-only or symbol-only Spectrum 2 button (e.g. steppers, view toggles).
pub fn icon_button(
    id: impl Into<ElementId>,
    sp: Spectrum,
    label: impl Into<SharedString>,
    selected: bool,
    quiet: bool,
    size_px: f32,
    content: impl IntoElement,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, hover, fg) = if selected {
        (sp.inverse_bg, sp.inverse_hover, sp.inverse_fg)
    } else if quiet {
        (gpui_kit::transparent_black(), sp.control_bg, sp.text_secondary)
    } else {
        (sp.control_bg, sp.control_hover, sp.text_primary)
    };

    let button = div()
        .id(id)
        .size(px(size_px))
        .rounded(px(7.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(on_click)
        .child(content);
    button_semantics(button, sp, label)
}

/// Spectrum 2 crisp Toggle Switch (36x20 track, crisp stroke when off, solid accent when on).
pub fn spectrum_switch(
    id: impl Into<ElementId>,
    sp: Spectrum,
    checked: bool,
    label: impl Into<SharedString>,
    on_toggle: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let track_bg = if checked {
        sp.accent
    } else {
        sp.control_bg
    };
    let track_border = if checked {
        sp.accent
    } else {
        sp.border_strong
    };
    let thumb_bg = if checked {
        sp.on_accent
    } else {
        sp.thumb_bg
    };
    let thumb_border = if checked {
        sp.on_accent
    } else {
        sp.thumb_border
    };

    let track = div()
        .relative()
        .w(px(36.0))
        .h(px(20.0))
        .rounded_full()
        .bg(track_bg)
        .border(px(0.5))
        .border_color(track_border)
        .flex_shrink_0()
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .left(px(if checked { 18.0 } else { 2.0 }))
                .size(px(14.0))
                .rounded_full()
                .bg(thumb_bg)
                .border(px(0.5))
                .border_color(thumb_border),
        );

    let next = !checked;
    let label = label.into();
    let row = h_flex()
        .id(id)
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            on_toggle(&next, window, cx);
        })
        .child(div()
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(sp.text_primary)
            .child(label.clone()))
        .child(track);
    button_semantics(row, sp, label).role(Role::Switch)
        .aria_toggled(if checked { Toggled::True } else { Toggled::False })
}

/// Spectrum 2 high-contrast Checkbox.
pub fn spectrum_checkbox(
    id: impl Into<ElementId>,
    sp: Spectrum,
    checked: bool,
    label: impl Into<SharedString>,
    on_toggle: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let box_el = div()
        .size(px(17.0))
        .rounded(px(4.5))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .bg(if checked { sp.inverse_bg } else { sp.layer_2 })
        .border(px(0.5))
        .border_color(if checked { sp.inverse_bg } else { sp.thumb_border })
        .children(checked.then(|| {
            Icon::new(IconName::Check)
                .size(px(11.0))
                .text_color(sp.inverse_fg)
        }));

    let next = !checked;
    let label = label.into();
    let row = h_flex()
        .id(id)
        .items_center()
        .gap(px(9.0))
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            on_toggle(&next, window, cx);
        })
        .child(box_el)
        .child(
            div()
                .text_size(px(14.0))
                .text_color(sp.text_primary)
                .child(label.clone()),
        );
    button_semantics(row, sp, label).role(Role::CheckBox)
        .aria_toggled(if checked { Toggled::True } else { Toggled::False })
}

/// Horizontal slider with a visible value track and a named accessibility node.
pub fn spectrum_slider(
    state: &Entity<SliderState>,
    focus: &FocusHandle,
    label: impl Into<SharedString>,
    sp: Spectrum,
    accent_fill: bool,
    cx: &App,
) -> impl IntoElement {
    let pct = state.read(cx).percentage().end.clamp(0.0, 1.0);
    let fill_color = if accent_fill {
        sp.accent
    } else {
        sp.slider_fill
    };
    let thumb_border = if accent_fill {
        sp.accent
    } else {
        sp.thumb_border
    };

    BaseSlider::new(state)
        .track_focus(focus)
        .accessibility_label(label)
        .axis(Axis::Horizontal)
        .flex()
        .w_full()
        .items_center()
        .child(
            SliderTrack::new(state)
                .axis(Axis::Horizontal)
                .flex()
                .items_center()
                .h(px(22.0))
                .w_full()
                .cursor_pointer()
                .child(
                    SliderIndicator::new(state)
                        .relative()
                        .w_full()
                        .h(px(4.0))
                        .rounded_full()
                        .bg(sp.track_bg)
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .w(relative(pct))
                                .rounded_full()
                                .bg(fill_color),
                        )
                        .child(
                            SliderThumb::new(state)
                                .axis(Axis::Horizontal)
                                .start(false)
                                .absolute()
                                .top(px(-6.0))
                                .left(relative(pct))
                                .ml(px(-8.0))
                                .size(px(16.0))
                                .rounded_full()
                                .bg(sp.thumb_bg)
                                .border(px(0.5))
                                .border_color(thumb_border),
                        ),
                ),
        )
}

/// Spectrum 2 Segmented Picker / Action Group (clean elevated active pill inside a soft container).
pub fn segmented_picker(
    id_prefix: &'static str,
    sp: Spectrum,
    labels: Vec<SharedString>,
    selected_idx: Option<usize>,
    full_width: bool,
    on_select: impl Fn(&usize, &mut Window, &mut App) + 'static,
) -> Div {
    let cb = Rc::new(on_select);
    let mut container = h_flex()
        .p(px(3.0))
        .rounded(px(9.0))
        .bg(sp.control_bg)
        .gap(px(2.0));

    if full_width {
        container = container.w_full();
    }

    for (idx, label) in labels.into_iter().enumerate() {
        let is_selected = selected_idx == Some(idx);
        let cb = Rc::clone(&cb);
        let mut item = div()
            .id((id_prefix, idx))
            .px(px(10.0))
            .h(px(26.0))
            .rounded(px(6.5))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                cb(&idx, window, cx);
            });

        item = button_semantics(item, sp, label.clone());
        item = item.aria_toggled(if is_selected { Toggled::True } else { Toggled::False });
        if full_width {
            item = item.flex_1().min_w_0();
        }

        if is_selected {
            item = item
                .bg(sp.layer_2)
                .text_color(sp.text_primary)
                .font_weight(FontWeight::SEMIBOLD);
        } else {
            let hover_bg = sp.control_hover;
            item = item
                .text_color(sp.text_secondary)
                .font_weight(FontWeight::MEDIUM)
                .hover(move |s| s.bg(hover_bg));
        }

        container = container.child(item.child(label));
    }

    container
}

/// Spectrum 2 elevated surface card (clean luminance separation + subtle hairline).
pub fn surface_card(sp: Spectrum) -> Div {
    v_flex()
        .w_full()
        .p(px(18.0))
        .rounded(px(12.0))
        .bg(sp.layer_2)
        .border(px(0.5))
        .border_color(sp.border_subtle)
}

/// Subtle soft-tinted status pill with optional colored indicator dot.
pub fn status_badge(
    sp: Spectrum,
    tone: StatusTone,
    dot: bool,
    label: impl Into<SharedString>,
) -> Div {
    let (bg, fg) = match tone {
        StatusTone::Neutral => (sp.control_bg, sp.text_secondary),
        StatusTone::Accent => (sp.accent_soft, sp.accent_text),
        StatusTone::Positive => (sp.positive_soft, sp.positive),
        StatusTone::Notice => (sp.notice_soft, sp.notice),
        StatusTone::Negative => (sp.negative_soft, sp.negative),
    };

    let mut pill = h_flex()
        .px(px(9.0))
        .h(px(22.0))
        .rounded_full()
        .bg(bg)
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0();

    if dot {
        pill = pill.child(div().size(px(6.0)).rounded_full().bg(fg));
    }

    pill.child(
        div()
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg)
            .child(label.into()),
    )
}

/// Low-noise keyboard shortcut chip.
pub fn kbd_chip(sp: Spectrum, label: impl Into<SharedString>) -> Div {
    div()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(5.0))
        .bg(sp.control_bg)
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(sp.text_muted)
        .flex_shrink_0()
        .child(label.into())
}

/// Subtle 0.5 px divider.
pub fn hairline(sp: Spectrum) -> Div {
    div().w_full().h(px(0.5)).bg(sp.border_subtle)
}
