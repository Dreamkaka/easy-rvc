pub use crate::ui::spectrum_tokens::Spectrum;
use gpui_kit::assets::IconName;
use gpui_kit::base::{
    Slider as BaseSlider, SliderIndicator, SliderThumb, SliderTrack,
};
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{
    App, Axis, ClickEvent, Div, ElementId, Entity, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Toggled, Window, div, px, relative,
};
use std::rc::Rc;

/// Shared layout geometry constants so floating popovers align deterministically
/// with the sidebar and bottom telemetry bar without magic numbers.
pub const STATUS_BAR_HEIGHT: f32 = 34.0;
pub const POPOVER_SIDEBAR_GAP: f32 = 8.0;
pub const POPOVER_BOTTOM_OFFSET: f32 = STATUS_BAR_HEIGHT + 10.0;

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
    /// Harmonious accent-tinted selected state (for section tabs & light-mode anchors)
    AccentSoft,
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
        // WCAG 2.2 §2.4.11: 2px high-contrast keyboard focus ring (visible only on keyboard focus).
        .focus_visible(move |style| style.border(px(2.0)).border_color(sp.accent_text))
}

/// Accessible radio-option semantics (keyboard focusable + focus ring + RadioButton role + state).
pub fn radio_semantics(
    el: Stateful<Div>,
    sp: Spectrum,
    label: impl Into<SharedString>,
    selected: bool,
) -> Stateful<Div> {
    button_semantics(el, sp, label)
        .role(Role::RadioButton)
        .aria_toggled(if selected { Toggled::True } else { Toggled::False })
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
        PillTone::Negative => (sp.negative_button, sp.negative_hover, sp.on_danger),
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
        ActionTone::AccentSoft => (sp.accent_soft, sp.accent_soft_hover, sp.accent_text),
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
        .font_weight(if matches!(tone, ActionTone::Selected | ActionTone::AccentSoft) {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(on_click);

    if matches!(tone, ActionTone::AccentSoft) {
        el = el.border(px(0.5)).border_color(sp.accent);
    }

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

/// Horizontal slider with a visible accent track and a named accessibility node.
pub fn spectrum_slider(
    state: &Entity<SliderState>,
    focus: &FocusHandle,
    label: impl Into<SharedString>,
    sp: Spectrum,
    emphasized_thumb: bool,
    cx: &App,
) -> impl IntoElement {
    let pct = state.read(cx).percentage().end.clamp(0.0, 1.0);
    let fill_color = sp.slider_fill;
    let thumb_border = if emphasized_thumb {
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
) -> Stateful<Div> {
    let cb = Rc::new(on_select);
    let mut container = h_flex()
        .id((id_prefix, 9999usize))
        .role(Role::RadioGroup)
        .p(px(3.0))
        .rounded(px(10.0))
        .bg(sp.control_bg)
        .gap(px(2.0));

    if full_width {
        container = container.w_full();
    }

    for (idx, label) in labels.into_iter().enumerate() {
        let is_selected = selected_idx == Some(idx);
        let cb_click = Rc::clone(&cb);
        let cb_key = Rc::clone(&cb);
        let mut item = div()
            .id((id_prefix, idx))
            .px(px(10.0))
            .h(px(32.0))
            .rounded(px(7.0))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                cb_click(&idx, window, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    cb_key(&idx, window, cx);
                }
            });

        item = radio_semantics(item, sp, label.clone(), is_selected);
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

/// Compact studio-grade horizontal VU meter with -20 dB / -6 dB reference ticks,
/// segmented live peak coloration, and a crisp 1px gate threshold indicator.
pub fn studio_vu_meter(
    sp: Spectrum,
    rms_db: f32,
    threshold_db: Option<f32>,
    active: bool,
    gated: bool,
) -> Div {
    const MIN_DB: f32 = -75.0;
    const SPAN_DB: f32 = 75.0;
    let clamped = rms_db.clamp(MIN_DB, 0.0);
    let pct = if active {
        ((clamped - MIN_DB) / SPAN_DB).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_color = if !active || gated {
        sp.text_muted
    } else if rms_db >= -6.0 {
        sp.negative
    } else if rms_db >= -16.0 {
        sp.notice
    } else {
        sp.positive
    };

    let mark_20 = ((-20.0_f32 - MIN_DB) / SPAN_DB).clamp(0.0, 1.0);
    let mark_6 = ((-6.0_f32 - MIN_DB) / SPAN_DB).clamp(0.0, 1.0);
    let mark_color = sp.border_strong.alpha(0.55);

    let mut track = div()
        .relative()
        .w_full()
        .h(px(10.0))
        .rounded_full()
        .bg(sp.control_bg)
        .border(px(0.5))
        .border_color(sp.border_subtle)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(pct))
                .rounded_full()
                .bg(bar_color),
        )
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .bottom(px(2.0))
                .left(relative(mark_20))
                .w(px(0.5))
                .bg(mark_color),
        )
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .bottom(px(2.0))
                .left(relative(mark_6))
                .w(px(0.5))
                .bg(mark_color),
        );

    if let Some(th) = threshold_db {
        let th_pct = ((th.clamp(MIN_DB, 0.0) - MIN_DB) / SPAN_DB).clamp(0.01, 0.99);
        track = track.child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(th_pct))
                .w(px(1.5))
                .bg(sp.negative),
        );
    }

    track
}
