use crate::ui::theme::ColorScheme;
use gpui_kit::{Hsla, hsla, rgb, rgba};

/// Light and dark sRGB design tokens for Easy-RVC's curated studio themes.
#[derive(Debug, Clone, Copy)]
pub struct Spectrum {
    pub is_dark: bool,
    pub layer_0: Hsla,
    pub layer_1: Hsla,
    pub layer_2: Hsla,
    pub layer_2_hover: Hsla,
    pub control_bg: Hsla,
    pub control_hover: Hsla,
    pub control_active: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_active: Hsla,
    pub accent_soft: Hsla,
    pub accent_soft_hover: Hsla,
    pub accent_text: Hsla,
    pub on_accent: Hsla,
    pub on_danger: Hsla,
    pub inverse_bg: Hsla,
    pub inverse_hover: Hsla,
    pub inverse_fg: Hsla,
    pub positive: Hsla,
    pub positive_soft: Hsla,
    pub negative: Hsla,
    pub negative_button: Hsla,
    pub negative_hover: Hsla,
    pub negative_soft: Hsla,
    pub notice: Hsla,
    pub notice_soft: Hsla,
    pub track_bg: Hsla,
    pub slider_fill: Hsla,
    pub thumb_bg: Hsla,
    pub thumb_border: Hsla,
    pub scrollbar_thumb: Hsla,
    pub scrollbar_thumb_hover: Hsla,
}

#[derive(Clone, Copy)]
struct SchemeSeed {
    /// Hue in degrees (0..360)
    hue: f32,
    /// Subtle neutral tint saturation (0.0 for pure monochrome Graphite)
    neutral_s: f32,
    /// Accent saturation in light / dark
    accent_s: (f32, f32),
    /// Accent lightness in light / dark (tuned for >= 4.5:1 WCAG AA button contrast)
    accent_l: (f32, f32),
    /// Soft selected background saturation & lightness (light / dark)
    soft_s: (f32, f32),
    soft_l: (f32, f32),
    /// Whether dark primary CTA uses dark ink (`true` for light/bright dark-mode accents)
    dark_on_accent_ink: bool,
}

impl Spectrum {
    pub fn of(is_dark: bool, scheme: ColorScheme) -> Self {
        let seed = match scheme {
            ColorScheme::Terracotta => SchemeSeed {
                hue: 16.0,
                neutral_s: 0.16,
                accent_s: (0.62, 0.72),
                accent_l: (0.44, 0.57),
                soft_s: (0.50, 0.42),
                soft_l: (0.87, 0.25),
                dark_on_accent_ink: true,
            },
            ColorScheme::Sage => SchemeSeed {
                hue: 158.0,
                neutral_s: 0.10,
                accent_s: (0.50, 0.50),
                accent_l: (0.31, 0.46),
                soft_s: (0.38, 0.36),
                soft_l: (0.87, 0.24),
                dark_on_accent_ink: true,
            },
            ColorScheme::Amber => SchemeSeed {
                hue: 35.0,
                neutral_s: 0.14,
                accent_s: (0.88, 0.76),
                accent_l: (0.32, 0.52),
                soft_s: (0.60, 0.46),
                soft_l: (0.87, 0.24),
                dark_on_accent_ink: true,
            },
            ColorScheme::Graphite => SchemeSeed {
                hue: 240.0,
                neutral_s: 0.02,
                accent_s: (0.04, 0.06),
                accent_l: (0.16, 0.84),
                soft_s: (0.04, 0.06),
                soft_l: (0.88, 0.28),
                dark_on_accent_ink: true,
            },
            ColorScheme::Cobalt => SchemeSeed {
                hue: 220.0,
                neutral_s: 0.12,
                accent_s: (0.59, 0.74),
                accent_l: (0.41, 0.62),
                soft_s: (0.52, 0.42),
                soft_l: (0.88, 0.26),
                dark_on_accent_ink: true,
            },
            ColorScheme::Crimson => SchemeSeed {
                hue: 351.0,
                neutral_s: 0.10,
                accent_s: (0.58, 0.66),
                accent_l: (0.45, 0.60),
                soft_s: (0.50, 0.40),
                soft_l: (0.89, 0.25),
                dark_on_accent_ink: true,
            },
            ColorScheme::Plum => SchemeSeed {
                hue: 271.0,
                neutral_s: 0.11,
                accent_s: (0.37, 0.50),
                accent_l: (0.44, 0.63),
                soft_s: (0.42, 0.36),
                soft_l: (0.89, 0.26),
                dark_on_accent_ink: true,
            },
        };

        let h = seed.hue / 360.0;
        let ns = seed.neutral_s;
        let notice_amber = scheme == ColorScheme::Amber;

        if is_dark {
            let accent = hsla(h, seed.accent_s.1, seed.accent_l.1, 1.0);
            let accent_hover = hsla(h, seed.accent_s.1, (seed.accent_l.1 + 0.06).min(0.92), 1.0);
            let accent_active = hsla(h, seed.accent_s.1, (seed.accent_l.1 - 0.06).max(0.18), 1.0);
            let accent_soft = hsla(h, seed.soft_s.1, seed.soft_l.1, 1.0);
            let accent_soft_hover = hsla(h, seed.soft_s.1, seed.soft_l.1 + 0.05, 1.0);
            let accent_text = hsla(h, (seed.accent_s.1 + 0.05).min(0.85), 0.84, 1.0);
            let on_accent = if seed.dark_on_accent_ink {
                hsla(h, ns, 0.08, 1.0)
            } else {
                rgb(0xffffff).into()
            };
            let border_subtle = hsla(h, ns, 0.22, 1.0);
            let (notice, notice_soft) = if notice_amber {
                (rgb(0x6ec3ff).into(), rgb(0x162b3d).into())
            } else {
                (rgb(0xf2b94b).into(), rgb(0x362a14).into())
            };
            Self {
                is_dark: true,
                layer_0: hsla(h, ns, 0.08, 1.0),
                layer_1: hsla(h, ns, 0.105, 1.0),
                layer_2: hsla(h, ns, 0.145, 1.0),
                layer_2_hover: hsla(h, ns, 0.185, 1.0),
                control_bg: hsla(h, ns, 0.18, 1.0),
                control_hover: hsla(h, ns, 0.23, 1.0),
                control_active: hsla(h, ns, 0.27, 1.0),
                border_subtle,
                border_strong: hsla(h, ns, 0.30, 1.0),
                text_primary: hsla(h, ns * 0.4, 0.94, 1.0),
                text_secondary: hsla(h, ns * 0.4, 0.78, 1.0),
                text_muted: hsla(h, ns * 0.4, 0.62, 1.0),
                accent,
                accent_hover,
                accent_active,
                accent_soft,
                accent_soft_hover,
                accent_text,
                on_accent,
                on_danger: rgb(0xffffff).into(),
                inverse_bg: hsla(h, ns * 0.3, 0.93, 1.0),
                inverse_hover: hsla(h, ns * 0.3, 0.86, 1.0),
                inverse_fg: hsla(h, ns, 0.10, 1.0),
                positive: rgb(0x3dc98d).into(),
                positive_soft: rgb(0x143326).into(),
                negative: rgb(0xf0656a).into(),
                negative_button: rgb(0xc9383e).into(),
                negative_hover: rgb(0xdc4a50).into(),
                negative_soft: rgb(0x3b1a1d).into(),
                notice,
                notice_soft,
                track_bg: border_subtle,
                slider_fill: accent,
                thumb_bg: hsla(h, ns * 0.3, 0.95, 1.0),
                thumb_border: hsla(h, ns, 0.35, 1.0),
                scrollbar_thumb: rgba(0xffffff29).into(),
                scrollbar_thumb_hover: rgba(0xffffff4d).into(),
            }
        } else {
            let accent = hsla(h, seed.accent_s.0, seed.accent_l.0, 1.0);
            let accent_hover = hsla(h, seed.accent_s.0, (seed.accent_l.0 - 0.05).max(0.10), 1.0);
            let accent_active = hsla(h, seed.accent_s.0, (seed.accent_l.0 - 0.10).max(0.08), 1.0);
            let accent_soft = hsla(h, seed.soft_s.0, seed.soft_l.0, 1.0);
            let accent_soft_hover = hsla(h, seed.soft_s.0, seed.soft_l.0 - 0.04, 1.0);
            let accent_text = hsla(h, (seed.accent_s.0 + 0.06).min(0.85), 0.27, 1.0);
            let border_subtle = hsla(h, ns, 0.82, 1.0);
            let text_primary = hsla(h, ns, 0.12, 1.0);
            let (notice, notice_soft) = if notice_amber {
                (rgb(0x1262a8).into(), rgb(0xe3f1fc).into())
            } else {
                (rgb(0x9a5c04).into(), rgb(0xfdf2de).into())
            };
            Self {
                is_dark: false,
                layer_0: hsla(h, ns, 0.91, 1.0),
                layer_1: hsla(h, ns, 0.955, 1.0),
                layer_2: rgb(0xffffff).into(),
                layer_2_hover: hsla(h, ns, 0.935, 1.0),
                control_bg: hsla(h, ns, 0.90, 1.0),
                control_hover: hsla(h, ns, 0.855, 1.0),
                control_active: hsla(h, ns, 0.81, 1.0),
                border_subtle,
                border_strong: hsla(h, ns, 0.70, 1.0),
                text_primary,
                text_secondary: hsla(h, ns, 0.28, 1.0),
                text_muted: hsla(h, ns, 0.38, 1.0),
                accent,
                accent_hover,
                accent_active,
                accent_soft,
                accent_soft_hover,
                accent_text,
                on_accent: rgb(0xffffff).into(),
                on_danger: rgb(0xffffff).into(),
                inverse_bg: hsla(h, ns, 0.13, 1.0),
                inverse_hover: hsla(h, ns, 0.21, 1.0),
                inverse_fg: hsla(h, ns, 0.97, 1.0),
                positive: rgb(0x1f7d54).into(),
                positive_soft: rgb(0xe4f5ec).into(),
                negative: rgb(0xc42b31).into(),
                negative_button: rgb(0xc42b31).into(),
                negative_hover: rgb(0xa82127).into(),
                negative_soft: rgb(0xfdeaec).into(),
                notice,
                notice_soft,
                track_bg: border_subtle,
                slider_fill: accent,
                thumb_bg: rgb(0xffffff).into(),
                thumb_border: text_primary,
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
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(rgba.r) + 0.7152 * lin(rgba.g) + 0.0722 * lin(rgba.b)
    }

    fn contrast_ratio(a: Hsla, b: Hsla) -> f64 {
        let (la, lb) = (rel_luminance(a), rel_luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn all_color_schemes_meet_wcag_aa_contrast_in_light_and_dark() {
        for scheme in ColorScheme::ALL {
            for is_dark in [false, true] {
                let sp = Spectrum::of(is_dark, scheme);
                assert!(contrast_ratio(sp.accent, sp.on_accent) >= 4.5, "{scheme:?} (dark={is_dark}) CTA");
                assert!(contrast_ratio(sp.accent_soft, sp.accent_text) >= 4.5, "{scheme:?} (dark={is_dark}) selected");
                assert_ne!(sp.accent_soft, sp.accent_soft_hover);
                assert!(contrast_ratio(sp.accent_soft_hover, sp.accent_text) >= 4.5, "{scheme:?} (dark={is_dark}) selected hover");
                assert!(contrast_ratio(sp.accent_soft, sp.text_secondary) >= 4.5, "{scheme:?} (dark={is_dark}) selected secondary");
                assert!(contrast_ratio(sp.notice_soft, sp.notice) >= 4.5, "{scheme:?} (dark={is_dark}) notice");
                assert!(contrast_ratio(sp.layer_2, sp.text_primary) >= 7.0, "{scheme:?} (dark={is_dark}) body");
                assert!(contrast_ratio(sp.layer_2, sp.text_muted) >= 4.5, "{scheme:?} (dark={is_dark}) muted");
                assert_eq!(sp.slider_fill, sp.accent);
            }
        }
    }

    #[test]
    fn amber_notice_does_not_collide_with_accent_hue() {
        for is_dark in [false, true] {
            let sp = Spectrum::of(is_dark, ColorScheme::Amber);
            let hue_diff = (sp.notice.h - sp.accent.h).abs();
            assert!(hue_diff.min(1.0 - hue_diff) >= 0.25);
        }
    }

    #[test]
    fn dark_selected_surface_is_clearly_distinct_from_card_surface() {
        for scheme in ColorScheme::ALL {
            let sp = Spectrum::of(true, scheme);
            let (a, b): (gpui_kit::Rgba, gpui_kit::Rgba) = (sp.accent_soft.into(), sp.layer_2.into());
            let dist = ((a.r - b.r).powi(2) + (a.g - b.g).powi(2) + (a.b - b.b).powi(2)).sqrt();
            assert!(dist >= 0.10, "{scheme:?} dark dist {dist:.3}");
        }
    }

    #[test]
    fn light_selected_surface_is_clearly_distinct_from_card_surface() {
        for scheme in ColorScheme::ALL {
            let sp = Spectrum::of(false, scheme);
            let (a, b): (gpui_kit::Rgba, gpui_kit::Rgba) = (sp.accent_soft.into(), sp.layer_2.into());
            let dist = ((a.r - b.r).powi(2) + (a.g - b.g).powi(2) + (a.b - b.b).powi(2)).sqrt();
            assert!(dist >= 0.08, "{scheme:?} light dist {dist:.3}");
        }
    }
}
