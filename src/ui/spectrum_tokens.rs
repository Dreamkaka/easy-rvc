use crate::ui::theme::ColorScheme;
use gpui_kit::{Hsla, rgb, rgba};

/// Named sRGB hex specification for a single theme × light/dark variant.
/// Eliminates positional tuple mistakes when adding or tuning tokens.
#[derive(Debug, Clone, Copy)]
struct PaletteSpec {
    layer_0: u32,
    layer_1: u32,
    layer_2: u32,
    layer_2_hover: u32,
    control_bg: u32,
    control_hover: u32,
    control_active: u32,
    border_subtle: u32,
    border_strong: u32,
    text_primary: u32,
    text_secondary: u32,
    text_muted: u32,
    accent: u32,
    accent_hover: u32,
    accent_active: u32,
    accent_soft: u32,
    accent_soft_hover: u32,
    accent_text: u32,
    on_accent: u32,
    inverse_bg: u32,
    inverse_hover: u32,
    inverse_fg: u32,
}

/// Light and dark sRGB design tokens for Easy-RVC's curated studio themes.
/// Separated from UI widget helpers in `spectrum.rs` for clean layering.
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

    // Theme accent ramp
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_active: Hsla,
    pub accent_soft: Hsla,
    pub accent_soft_hover: Hsla,
    pub accent_text: Hsla,
    pub on_accent: Hsla,
    pub on_danger: Hsla,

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
    pub fn of(is_dark: bool, scheme: ColorScheme) -> Self {
        let p = match (scheme, is_dark) {
            (ColorScheme::Terracotta, false) => PaletteSpec {
                layer_0: 0xefeae2,
                layer_1: 0xf7f4ee,
                layer_2: 0xffffff,
                layer_2_hover: 0xf3eee6,
                control_bg: 0xebe5dc,
                control_hover: 0xe2dad0,
                control_active: 0xd8cec2,
                border_subtle: 0xdad1c5,
                border_strong: 0xbeb3a4,
                text_primary: 0x1f1a17,
                text_secondary: 0x5c5249,
                text_muted: 0x766b61,
                accent: 0xc2552d,
                accent_hover: 0xa94622,
                accent_active: 0x8e3819,
                accent_soft: 0xf0d9cc,
                accent_soft_hover: 0xe8ccbb,
                accent_text: 0x8c3414,
                on_accent: 0xffffff,
                inverse_bg: 0x241e1a,
                inverse_hover: 0x372f29,
                inverse_fg: 0xfbf8f4,
            },
            (ColorScheme::Terracotta, true) => PaletteSpec {
                layer_0: 0x131110,
                layer_1: 0x1a1715,
                layer_2: 0x231f1c,
                layer_2_hover: 0x2b2622,
                control_bg: 0x2d2824,
                control_hover: 0x37312c,
                control_active: 0x423b35,
                border_subtle: 0x36302b,
                border_strong: 0x5c524b,
                text_primary: 0xf4efe8,
                text_secondary: 0xc0b6ac,
                text_muted: 0x9e9489,
                accent: 0xbc4e28,
                accent_hover: 0xa8421f,
                accent_active: 0x923718,
                accent_soft: 0x43261b,
                accent_soft_hover: 0x4f2e21,
                accent_text: 0xffcbb3,
                on_accent: 0xffffff,
                inverse_bg: 0xf0ebe4,
                inverse_hover: 0xffffff,
                inverse_fg: 0x1c1815,
            },
            (ColorScheme::Sage, false) => PaletteSpec {
                layer_0: 0xe9efeb,
                layer_1: 0xf4f7f5,
                layer_2: 0xffffff,
                layer_2_hover: 0xedf2ef,
                control_bg: 0xe5ece7,
                control_hover: 0xdbe5de,
                control_active: 0xcfdcd3,
                border_subtle: 0xd4dfd7,
                border_strong: 0xadbeb3,
                text_primary: 0x19211d,
                text_secondary: 0x4d5d54,
                text_muted: 0x66786e,
                accent: 0x277558,
                accent_hover: 0x1f6249,
                accent_active: 0x18503b,
                accent_soft: 0xe3f2ec,
                accent_soft_hover: 0xd6eae0,
                accent_text: 0x1a5941,
                on_accent: 0xffffff,
                inverse_bg: 0x1c2621,
                inverse_hover: 0x2c3a33,
                inverse_fg: 0xf7faf8,
            },
            (ColorScheme::Sage, true) => PaletteSpec {
                layer_0: 0x0f1412,
                layer_1: 0x161d1a,
                layer_2: 0x1e2723,
                layer_2_hover: 0x26312c,
                control_bg: 0x27322d,
                control_hover: 0x313e38,
                control_active: 0x3b4a43,
                border_subtle: 0x2f3c36,
                border_strong: 0x51665d,
                text_primary: 0xecf3ef,
                text_secondary: 0xb1c2b9,
                text_muted: 0x8fa399,
                accent: 0x287c5c,
                accent_hover: 0x21694e,
                accent_active: 0x1a5640,
                accent_soft: 0x1f4536,
                accent_soft_hover: 0x265242,
                accent_text: 0xa8f2d3,
                on_accent: 0xffffff,
                inverse_bg: 0xe7f0eb,
                inverse_hover: 0xffffff,
                inverse_fg: 0x141b18,
            },
            (ColorScheme::Amber, false) => PaletteSpec {
                layer_0: 0xf0ebe0,
                layer_1: 0xf8f5ed,
                layer_2: 0xffffff,
                layer_2_hover: 0xf2ede1,
                control_bg: 0xebe4d6,
                control_hover: 0xe2d9c8,
                control_active: 0xd6cbb6,
                border_subtle: 0xded5c4,
                border_strong: 0xbfb39d,
                text_primary: 0x211d15,
                text_secondary: 0x5f5544,
                text_muted: 0x796e5b,
                accent: 0xa25f06,
                accent_hover: 0x8a4f04,
                accent_active: 0x724003,
                accent_soft: 0xf9eed7,
                accent_soft_hover: 0xf0e1c3,
                accent_text: 0x804903,
                on_accent: 0xffffff,
                inverse_bg: 0x262118,
                inverse_hover: 0x383124,
                inverse_fg: 0xfbf9f3,
            },
            (ColorScheme::Amber, true) => PaletteSpec {
                layer_0: 0x14120e,
                layer_1: 0x1c1913,
                layer_2: 0x252119,
                layer_2_hover: 0x2e291f,
                control_bg: 0x302b21,
                control_hover: 0x3b3428,
                control_active: 0x463e30,
                border_subtle: 0x3a3327,
                border_strong: 0x605543,
                text_primary: 0xf5f0e6,
                text_secondary: 0xc4b9a6,
                text_muted: 0xa39784,
                accent: 0xe6a132,
                accent_hover: 0xf2b249,
                accent_active: 0xc88820,
                accent_soft: 0x3f2f14,
                accent_soft_hover: 0x4b381a,
                accent_text: 0xfcd58b,
                on_accent: 0x18130a,
                inverse_bg: 0xf1ece1,
                inverse_hover: 0xffffff,
                inverse_fg: 0x1c1811,
            },
            (ColorScheme::Graphite, false) => PaletteSpec {
                layer_0: 0xebebea,
                layer_1: 0xf6f6f5,
                layer_2: 0xffffff,
                layer_2_hover: 0xefefee,
                control_bg: 0xe8e8e7,
                control_hover: 0xdfdfde,
                control_active: 0xd4d4d3,
                border_subtle: 0xd8d8d6,
                border_strong: 0xb5b5b2,
                text_primary: 0x18181a,
                text_secondary: 0x555558,
                text_muted: 0x707074,
                accent: 0x222225,
                accent_hover: 0x36363a,
                accent_active: 0x141416,
                accent_soft: 0xe8e8ea,
                accent_soft_hover: 0xdcdcde,
                accent_text: 0x18181a,
                on_accent: 0xffffff,
                inverse_bg: 0x1e1e20,
                inverse_hover: 0x323236,
                inverse_fg: 0xffffff,
            },
            (ColorScheme::Graphite, true) => PaletteSpec {
                layer_0: 0x0e0e10,
                layer_1: 0x161618,
                layer_2: 0x1f1f22,
                layer_2_hover: 0x27272b,
                control_bg: 0x29292d,
                control_hover: 0x333338,
                control_active: 0x3e3e44,
                border_subtle: 0x343439,
                border_strong: 0x5a5a62,
                text_primary: 0xf3f3f5,
                text_secondary: 0xc4c4cc,
                text_muted: 0xb0b0b8,
                accent: 0xe4e4e7,
                accent_hover: 0xf4f4f6,
                accent_active: 0xcbd0d6,
                accent_soft: 0x42424c,
                accent_soft_hover: 0x4e4e59,
                accent_text: 0xffffff,
                on_accent: 0x141416,
                inverse_bg: 0xededf0,
                inverse_hover: 0xffffff,
                inverse_fg: 0x151517,
            },
            (ColorScheme::Cobalt, false) => PaletteSpec {
                layer_0: 0xe9edf4,
                layer_1: 0xf4f6fa,
                layer_2: 0xffffff,
                layer_2_hover: 0xedf0f7,
                control_bg: 0xe5eaf2,
                control_hover: 0xdbe2ee,
                control_active: 0xcfd8e8,
                border_subtle: 0xd4dce9,
                border_strong: 0xadb9cf,
                text_primary: 0x171d28,
                text_secondary: 0x4c586e,
                text_muted: 0x66738c,
                accent: 0x2b54a8,
                accent_hover: 0x22448c,
                accent_active: 0x1b3773,
                accent_soft: 0xe5ecf9,
                accent_soft_hover: 0xd8e4f5,
                accent_text: 0x1e4085,
                on_accent: 0xffffff,
                inverse_bg: 0x1b2230,
                inverse_hover: 0x2b354a,
                inverse_fg: 0xf7f9fc,
            },
            (ColorScheme::Cobalt, true) => PaletteSpec {
                layer_0: 0x0f1218,
                layer_1: 0x151a22,
                layer_2: 0x1e2430,
                layer_2_hover: 0x262e3d,
                control_bg: 0x28303f,
                control_hover: 0x313c4f,
                control_active: 0x3b485e,
                border_subtle: 0x303a4c,
                border_strong: 0x52627e,
                text_primary: 0xedf1f8,
                text_secondary: 0xb2bdd1,
                text_muted: 0x909db5,
                accent: 0x3c6cd0,
                accent_hover: 0x4d7de0,
                accent_active: 0x2f59b0,
                accent_soft: 0x1f3152,
                accent_soft_hover: 0x253a60,
                accent_text: 0xb3ceff,
                on_accent: 0xffffff,
                inverse_bg: 0xe8eef8,
                inverse_hover: 0xffffff,
                inverse_fg: 0x141922,
            },
            (ColorScheme::Crimson, false) => PaletteSpec {
                layer_0: 0xf1ebeb,
                layer_1: 0xf8f5f5,
                layer_2: 0xffffff,
                layer_2_hover: 0xf3eded,
                control_bg: 0xede5e6,
                control_hover: 0xe4dadc,
                control_active: 0xd9cdd0,
                border_subtle: 0xdfd4d6,
                border_strong: 0xc0aeb2,
                text_primary: 0x22191b,
                text_secondary: 0x5f4e52,
                text_muted: 0x79676b,
                accent: 0xb83245,
                accent_hover: 0x9d2738,
                accent_active: 0x821e2d,
                accent_soft: 0xf9e6e9,
                accent_soft_hover: 0xf0d9dc,
                accent_text: 0x922333,
                on_accent: 0xffffff,
                inverse_bg: 0x261b1d,
                inverse_hover: 0x38292c,
                inverse_fg: 0xfbf8f8,
            },
            (ColorScheme::Crimson, true) => PaletteSpec {
                layer_0: 0x151011,
                layer_1: 0x1d1618,
                layer_2: 0x271e21,
                layer_2_hover: 0x302529,
                control_bg: 0x31262a,
                control_hover: 0x3d2f34,
                control_active: 0x48383e,
                border_subtle: 0x3c2e33,
                border_strong: 0x624d54,
                text_primary: 0xf5eef0,
                text_secondary: 0xc3b3b7,
                text_muted: 0xa18f94,
                accent: 0xc83c50,
                accent_hover: 0xda4c60,
                accent_active: 0xa62d3f,
                accent_soft: 0x441f28,
                accent_soft_hover: 0x512330,
                accent_text: 0xffb8c2,
                on_accent: 0xffffff,
                inverse_bg: 0xf2eaec,
                inverse_hover: 0xffffff,
                inverse_fg: 0x1c1416,
            },
            (ColorScheme::Plum, false) => PaletteSpec {
                layer_0: 0xeeebf3,
                layer_1: 0xf7f5fa,
                layer_2: 0xffffff,
                layer_2_hover: 0xf1edf7,
                control_bg: 0xeae5f2,
                control_hover: 0xe1daec,
                control_active: 0xd6cde5,
                border_subtle: 0xdcd4e8,
                border_strong: 0xbab0cc,
                text_primary: 0x1e1926,
                text_secondary: 0x574e66,
                text_muted: 0x716782,
                accent: 0x74489c,
                accent_hover: 0x603a84,
                accent_active: 0x4f2e6e,
                accent_soft: 0xefe7f7,
                accent_soft_hover: 0xe5dcf1,
                accent_text: 0x57327a,
                on_accent: 0xffffff,
                inverse_bg: 0x221c2b,
                inverse_hover: 0x332b40,
                inverse_fg: 0xf9f7fc,
            },
            (ColorScheme::Plum, true) => PaletteSpec {
                layer_0: 0x131017,
                layer_1: 0x1a1620,
                layer_2: 0x241e2c,
                layer_2_hover: 0x2d2637,
                control_bg: 0x2e2738,
                control_hover: 0x393045,
                control_active: 0x443a52,
                border_subtle: 0x393045,
                border_strong: 0x5d4f70,
                text_primary: 0xf2eef7,
                text_secondary: 0xbdb4cb,
                text_muted: 0x9c92ad,
                accent: 0x8454b0,
                accent_hover: 0x9665c2,
                accent_active: 0x6c4294,
                accent_soft: 0x36244a,
                accent_soft_hover: 0x402b57,
                accent_text: 0xdfc4fb,
                on_accent: 0xffffff,
                inverse_bg: 0xeeeaf5,
                inverse_hover: 0xffffff,
                inverse_fg: 0x191520,
            },
        };

        // Shift notice color away from warm amber when the active theme is Amber so
        // status dots, badges, and latency alerts stay unmistakably distinct from accent.
        let (notice_hex, notice_soft_hex) = match (scheme, is_dark) {
            (ColorScheme::Amber, true) => (0x64b8ff, 0x12283d),
            (ColorScheme::Amber, false) => (0x1463a6, 0xe6f1fb),
            (_, true) => (0xf5c445, 0x30230a),
            (_, false) => (0xa35d00, 0xfef3cf),
        };

        if is_dark {
            Self {
                is_dark: true,
                layer_0: rgb(p.layer_0).into(),
                layer_1: rgb(p.layer_1).into(),
                layer_2: rgb(p.layer_2).into(),
                layer_2_hover: rgb(p.layer_2_hover).into(),
                control_bg: rgb(p.control_bg).into(),
                control_hover: rgb(p.control_hover).into(),
                control_active: rgb(p.control_active).into(),
                border_subtle: rgb(p.border_subtle).into(),
                border_strong: rgb(p.border_strong).into(),
                text_primary: rgb(p.text_primary).into(),
                text_secondary: rgb(p.text_secondary).into(),
                text_muted: rgb(p.text_muted).into(),
                accent: rgb(p.accent).into(),
                accent_hover: rgb(p.accent_hover).into(),
                accent_active: rgb(p.accent_active).into(),
                accent_soft: rgb(p.accent_soft).into(),
                accent_soft_hover: rgb(p.accent_soft_hover).into(),
                accent_text: rgb(p.accent_text).into(),
                on_accent: rgb(p.on_accent).into(),
                on_danger: rgb(0xffffff).into(),
                inverse_bg: rgb(p.inverse_bg).into(),
                inverse_hover: rgb(p.inverse_hover).into(),
                inverse_fg: rgb(p.inverse_fg).into(),
                positive: rgb(0x4ade97).into(),
                positive_soft: rgb(0x132d21).into(),
                negative: rgb(0xff9996).into(),
                negative_button: rgb(0xc93138).into(),
                negative_hover: rgb(0xde4249).into(),
                negative_soft: rgb(0x3a141b).into(),
                notice: rgb(notice_hex).into(),
                notice_soft: rgb(notice_soft_hex).into(),
                track_bg: rgb(p.border_subtle).into(),
                slider_fill: rgb(p.accent).into(),
                thumb_bg: rgb(p.layer_2).into(),
                thumb_border: rgb(p.text_primary).into(),
                scrollbar_thumb: rgba(0xffffff33).into(),
                scrollbar_thumb_hover: rgba(0xffffff52).into(),
            }
        } else {
            Self {
                is_dark: false,
                layer_0: rgb(p.layer_0).into(),
                layer_1: rgb(p.layer_1).into(),
                layer_2: rgb(p.layer_2).into(),
                layer_2_hover: rgb(p.layer_2_hover).into(),
                control_bg: rgb(p.control_bg).into(),
                control_hover: rgb(p.control_hover).into(),
                control_active: rgb(p.control_active).into(),
                border_subtle: rgb(p.border_subtle).into(),
                border_strong: rgb(p.border_strong).into(),
                text_primary: rgb(p.text_primary).into(),
                text_secondary: rgb(p.text_secondary).into(),
                text_muted: rgb(p.text_muted).into(),
                accent: rgb(p.accent).into(),
                accent_hover: rgb(p.accent_hover).into(),
                accent_active: rgb(p.accent_active).into(),
                accent_soft: rgb(p.accent_soft).into(),
                accent_soft_hover: rgb(p.accent_soft_hover).into(),
                accent_text: rgb(p.accent_text).into(),
                on_accent: rgb(p.on_accent).into(),
                on_danger: rgb(0xffffff).into(),
                inverse_bg: rgb(p.inverse_bg).into(),
                inverse_hover: rgb(p.inverse_hover).into(),
                inverse_fg: rgb(p.inverse_fg).into(),
                positive: rgb(0x1f7d54).into(),
                positive_soft: rgb(0xe4f5ec).into(),
                negative: rgb(0xc42b31).into(),
                negative_button: rgb(0xc42b31).into(),
                negative_hover: rgb(0xa82127).into(),
                negative_soft: rgb(0xfdeaec).into(),
                notice: rgb(notice_hex).into(),
                notice_soft: rgb(notice_soft_hex).into(),
                track_bg: rgb(p.border_subtle).into(),
                slider_fill: rgb(p.accent).into(),
                thumb_bg: rgb(0xffffff).into(),
                thumb_border: rgb(p.text_primary).into(),
                scrollbar_thumb: rgba(0x00000024).into(),
                scrollbar_thumb_hover: rgba(0x00000047).into(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel_luminance(c: Hsla) -> f64 {
        let rgba: gpui_kit::Rgba = c.into();
        let lin = |ch: f32| {
            let v = ch.clamp(0.0, 1.0) as f64;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(rgba.r) + 0.7152 * lin(rgba.g) + 0.0722 * lin(rgba.b)
    }

    fn contrast_ratio(a: Hsla, b: Hsla) -> f64 {
        let la = rel_luminance(a);
        let lb = rel_luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn all_color_schemes_meet_wcag_aa_contrast_in_light_and_dark() {
        for scheme in ColorScheme::ALL {
            for is_dark in [false, true] {
                let sp = Spectrum::of(is_dark, scheme);
                let cta = contrast_ratio(sp.accent, sp.on_accent);
                assert!(
                    cta >= 4.5,
                    "{scheme:?} (dark={is_dark}) CTA contrast {cta:.2} < 4.5"
                );
                let selected = contrast_ratio(sp.accent_soft, sp.accent_text);
                assert!(
                    selected >= 4.5,
                    "{scheme:?} (dark={is_dark}) selected text contrast {selected:.2} < 4.5"
                );
                assert_ne!(
                    sp.accent_soft, sp.accent_soft_hover,
                    "{scheme:?} (dark={is_dark}) accent_soft_hover must differ from accent_soft"
                );
                let selected_hover = contrast_ratio(sp.accent_soft_hover, sp.accent_text);
                assert!(
                    selected_hover >= 4.5,
                    "{scheme:?} (dark={is_dark}) selected hover contrast {selected_hover:.2} < 4.5"
                );
                let selected_secondary = contrast_ratio(sp.accent_soft, sp.text_secondary);
                assert!(
                    selected_secondary >= 4.5,
                    "{scheme:?} (dark={is_dark}) selected secondary text contrast {selected_secondary:.2} < 4.5"
                );
                let notice_pill = contrast_ratio(sp.notice_soft, sp.notice);
                assert!(
                    notice_pill >= 4.5,
                    "{scheme:?} (dark={is_dark}) notice pill contrast {notice_pill:.2} < 4.5"
                );
                let body = contrast_ratio(sp.layer_2, sp.text_primary);
                assert!(
                    body >= 7.0,
                    "{scheme:?} (dark={is_dark}) body contrast {body:.2} < 7.0"
                );
                let muted = contrast_ratio(sp.layer_2, sp.text_muted);
                assert!(
                    muted >= 4.5,
                    "{scheme:?} (dark={is_dark}) muted text contrast {muted:.2} < 4.5"
                );
                assert_eq!(
                    sp.slider_fill, sp.accent,
                    "{scheme:?} (dark={is_dark}) slider_fill should follow accent"
                );
            }
        }
    }

    #[test]
    fn amber_notice_does_not_collide_with_accent_hue() {
        for is_dark in [false, true] {
            let sp = Spectrum::of(is_dark, ColorScheme::Amber);
            let hue_diff = (sp.notice.h - sp.accent.h).abs();
            let circular_diff = hue_diff.min(1.0 - hue_diff);
            assert!(
                circular_diff >= 0.25,
                "Amber (dark={is_dark}) notice hue {:.3} too close to accent hue {:.3}",
                sp.notice.h,
                sp.accent.h
            );
        }
    }

    #[test]
    fn dark_selected_surface_is_clearly_distinct_from_card_surface() {
        for scheme in ColorScheme::ALL {
            let sp = Spectrum::of(true, scheme);
            let a: gpui_kit::Rgba = sp.accent_soft.into();
            let b: gpui_kit::Rgba = sp.layer_2.into();
            let dist = ((a.r - b.r).powi(2) + (a.g - b.g).powi(2) + (a.b - b.b).powi(2)).sqrt();
            assert!(
                dist >= 0.10,
                "{scheme:?} dark accent_soft too close to layer_2 (sRGB distance {dist:.3} < 0.10)"
            );
        }
    }

    #[test]
    fn light_selected_surface_is_clearly_distinct_from_card_surface() {
        for scheme in ColorScheme::ALL {
            let sp = Spectrum::of(false, scheme);
            let a: gpui_kit::Rgba = sp.accent_soft.into();
            let b: gpui_kit::Rgba = sp.layer_2.into();
            let dist = ((a.r - b.r).powi(2) + (a.g - b.g).powi(2) + (a.b - b.b).powi(2)).sqrt();
            assert!(
                dist >= 0.08,
                "{scheme:?} light accent_soft too close to layer_2 (sRGB distance {dist:.3} < 0.08)"
            );
        }
    }
}
