use crate::ui::spectrum::Spectrum;
use gpui_kit::component::{Theme, ThemeMode as KitThemeMode};
use gpui_kit::{App, Window, px};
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

/// Apply the app's typography and Radix color tokens to GPUI Kit.
pub fn init_app_theme(cx: &mut App) {
    let config = crate::config::AppConfig::load();
    apply_theme(config.theme_mode, None, cx);
}

pub fn apply_theme(mode: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
    let is_dark = mode.is_dark();
    let kit_mode = if is_dark {
        KitThemeMode::Dark
    } else {
        KitThemeMode::Light
    };
    Theme::change(kit_mode, window, cx);

    let sp = Spectrum::of(is_dark);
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
        theme.danger_foreground = sp.on_accent;
        theme.button_danger = sp.negative_button;
        theme.button_danger_hover = sp.negative_hover;
        theme.button_danger_active = sp.negative_hover;
        theme.button_danger_foreground = sp.on_accent;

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
