use crate::i18n::Strings;
use crate::ui::spectrum::Spectrum;
use gpui_kit::component::{Theme, ThemeMode as KitThemeMode};
use gpui_kit::{App, Hsla, Window, px, rgb};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn is_dark(self) -> bool {
        match self {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => detect_windows_dark_mode(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorScheme {
    /// Warm studio clay & parchment / espresso dark
    #[default]
    Terracotta,
    /// Botanical studio sage & mineral paper / deep pine
    Sage,
    /// Analog vacuum-tube amber & linen / smoked walnut
    Amber,
    /// Dieter Rams monochrome ink & stone / matte obsidian
    Graphite,
    /// Architectural Prussian cobalt & gallery paper / marine ink
    Cobalt,
    /// Studio recording carmine & alabaster / dark vinyl
    Crimson,
    /// Dusk synth plum & mist paper / deep aubergine
    Plum,
}

impl ColorScheme {
    pub const ALL: [Self; 7] = [
        Self::Terracotta,
        Self::Sage,
        Self::Amber,
        Self::Graphite,
        Self::Cobalt,
        Self::Crimson,
        Self::Plum,
    ];

    pub fn label(self, s: Strings) -> &'static str {
        match self {
            Self::Terracotta => s.t("暖陶", "Terracotta"),
            Self::Sage => s.t("松烟", "Sage"),
            Self::Amber => s.t("琥珀", "Amber"),
            Self::Graphite => s.t("墨岩", "Graphite"),
            Self::Cobalt => s.t("钴蓝", "Cobalt"),
            Self::Crimson => s.t("绛红", "Crimson"),
            Self::Plum => s.t("绛紫", "Plum"),
        }
    }

    pub fn swatch(self, is_dark: bool) -> Hsla {
        match (self, is_dark) {
            (Self::Terracotta, false) => rgb(0xc2552d).into(),
            (Self::Terracotta, true) => rgb(0xdc6e45).into(),
            (Self::Sage, false) => rgb(0x277558).into(),
            (Self::Sage, true) => rgb(0x3ca37c).into(),
            (Self::Amber, false) => rgb(0xb36b09).into(),
            (Self::Amber, true) => rgb(0xd98f24).into(),
            (Self::Graphite, false) => rgb(0x242426).into(),
            (Self::Graphite, true) => rgb(0xd4d4d8).into(),
            (Self::Cobalt, false) => rgb(0x2b54a8).into(),
            (Self::Cobalt, true) => rgb(0x5282e5).into(),
            (Self::Crimson, false) => rgb(0xba3346).into(),
            (Self::Crimson, true) => rgb(0xd94e62).into(),
            (Self::Plum, false) => rgb(0x74489c).into(),
            (Self::Plum, true) => rgb(0x9a6bc7).into(),
        }
    }
}

#[cfg(windows)]
fn detect_windows_dark_mode() -> bool {
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW,
    };
    use windows_core::w;

    let mut value: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        value == 0
    } else {
        false
    }
}

#[cfg(not(windows))]
fn detect_windows_dark_mode() -> bool {
    false
}

/// Apply the app's typography and curated studio color tokens to GPUI Kit.
pub fn init_app_theme(cx: &mut App) {
    let config = crate::config::AppConfig::load();
    apply_theme(config.theme_mode, config.color_scheme, None, cx);
}

pub fn apply_theme(
    mode: ThemeMode,
    scheme: ColorScheme,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let is_dark = mode.is_dark();
    let kit_mode = if is_dark {
        KitThemeMode::Dark
    } else {
        KitThemeMode::Light
    };
    Theme::change(kit_mode, window, cx);

    let sp = Spectrum::of(is_dark, scheme);
    Theme::update(cx, |theme| {
        theme.font_family = "Microsoft YaHei UI".into();
        theme.radius = px(8.0);
        theme.radius_lg = px(12.0);

        // Surfaces & neutral hierarchy
        theme.background = sp.layer_1;
        theme.foreground = sp.text_primary;
        theme.muted = sp.control_bg;
        theme.muted_foreground = sp.text_muted;
        theme.secondary = sp.control_bg;
        theme.secondary_hover = sp.control_hover;
        theme.secondary_active = sp.control_active;
        theme.secondary_foreground = sp.text_primary;
        theme.popover = sp.layer_2;
        theme.popover_foreground = sp.text_primary;
        theme.sidebar = sp.layer_0;
        theme.sidebar_foreground = sp.text_primary;
        theme.sidebar_border = sp.border_subtle;
        theme.border = sp.border_subtle;
        theme.input = sp.border_strong;

        // List & interactive states
        theme.colors.list = sp.layer_2;
        theme.list_hover = sp.control_bg;
        theme.list_active = sp.accent_soft;
        theme.list_active_border = sp.accent;
        theme.accent = sp.control_bg;
        theme.accent_foreground = sp.text_primary;

        // Accent and semantic colors
        theme.primary = sp.accent;
        theme.primary_hover = sp.accent_hover;
        theme.primary_active = sp.accent_active;
        theme.primary_foreground = sp.on_accent;
        theme.button_primary = sp.accent;
        theme.button_primary_hover = sp.accent_hover;
        theme.button_primary_active = sp.accent_active;
        theme.button_primary_foreground = sp.on_accent;

        theme.danger = sp.negative_button;
        theme.danger_hover = sp.negative_hover;
        theme.danger_active = sp.negative_hover;
        theme.danger_foreground = sp.on_danger;
        theme.button_danger = sp.negative_button;
        theme.button_danger_hover = sp.negative_hover;
        theme.button_danger_active = sp.negative_hover;
        theme.button_danger_foreground = sp.on_danger;

        theme.success = sp.positive;
        theme.warning = sp.notice;

        // Controls & scrollbar polish
        theme.slider_bar = sp.slider_fill;
        theme.slider_thumb = sp.layer_2;
        theme.ring = sp.accent;
        theme.caret = sp.accent;
        theme.selection = sp.accent_soft;
        theme.scrollbar = gpui_kit::transparent_black();
        theme.scrollbar_thumb = sp.scrollbar_thumb;
        theme.scrollbar_thumb_hover = sp.scrollbar_thumb_hover;
    });
}
