use crate::ui::spectrum::Spectrum;
use gpui_kit::{MouseButton, Rgba, StatefulInteractiveElement, rgba};

pub(super) const BACKDROP_DARK: u32 = 0x0000_00B8;
pub(super) const BACKDROP_LIGHT: u32 = 0x0000_005E;

pub(super) fn modal_backdrop(sp: Spectrum) -> Rgba {
    if sp.is_dark {
        rgba(BACKDROP_DARK)
    } else {
        rgba(BACKDROP_LIGHT)
    }
}

/// Prevents pointer events from leaking through modal backdrops or dialog surfaces.
pub(super) fn block_mouse_events<E: StatefulInteractiveElement>(el: E) -> E {
    el.on_mouse_down(MouseButton::Left, |_, _, cx| {
        cx.stop_propagation();
    })
    .on_mouse_up(MouseButton::Left, |_, _, cx| {
        cx.stop_propagation();
    })
    .on_click(|_, _, cx| {
        cx.stop_propagation();
    })
}
