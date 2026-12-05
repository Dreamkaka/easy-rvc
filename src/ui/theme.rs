use gpui_kit::component::{Theme, ThemeMode as KitThemeMode};
use gpui_kit::{App, Window, rgb};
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

/// Apply app-wide typography and Indigo accent colors on top of `gpui-kit`'s default theme.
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
    Theme::update(cx, |theme| {
        theme.font_family = "Microsoft YaHei UI".into();
        let primary = rgb(0x3E63DD).into();
        let primary_fg = rgb(0xFCFCFD).into();
        let (primary_hover, primary_active, ring) = if is_dark {
            (
                rgb(0x4E73EB).into(),
                rgb(0x3451B2).into(),
                rgb(0x5B7CFA).into(),
            )
        } else {
            (
                rgb(0x3451B2).into(),
                rgb(0x2B4499).into(),
                rgb(0x3E63DD).into(),
            )
        };
        theme.primary = primary;
        theme.primary_hover = primary_hover;
        theme.primary_active = primary_active;
        theme.primary_foreground = primary_fg;
        theme.button_primary = primary;
        theme.button_primary_hover = primary_hover;
        theme.button_primary_active = primary_active;
        theme.button_primary_foreground = primary_fg;
        theme.slider_bar = primary;
        theme.ring = ring;
    });
}
