use gpui::{rgb, rgba, Rgba};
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
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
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

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg_canvas: Rgba,
    pub bg_sidebar: Rgba,
    pub bg_card: Rgba,
    pub bg_input: Rgba,
    pub bg_subtle: Rgba,
    pub bg_hover: Rgba,
    pub bg_pill: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub accent_soft: Rgba,
    pub accent_fg: Rgba,
    pub success: Rgba,
    pub success_text: Rgba,
    pub success_soft: Rgba,
    pub amber: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
    pub danger_text: Rgba,
    pub danger_soft: Rgba,
    pub modal_backdrop: Rgba,
}

impl Palette {
    pub fn from_mode(mode: ThemeMode) -> Self {
        if mode.is_dark() {
            Self::dark()
        } else {
            Self::light()
        }
    }

    // Radix Colors 3.0.0 Slate, Indigo, Green, Amber, Red and Black Alpha.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_canvas: rgb(0x111113),
            bg_sidebar: rgb(0x18191B),
            bg_card: rgb(0x18191B),
            bg_input: rgb(0x212225),
            bg_subtle: rgb(0x212225),
            bg_hover: rgb(0x272A2D),
            bg_pill: rgb(0x212225),
            border: rgb(0x363A3F),
            border_strong: rgb(0x5A6169),
            text_primary: rgb(0xEDEEF0),
            text_secondary: rgb(0xB0B4BA),
            text_muted: rgb(0xB0B4BA),
            accent: rgb(0x3E63DD),
            accent_text: rgb(0x9EB1FF),
            accent_soft: rgb(0x253974),
            accent_fg: rgb(0xFCFCFD),
            success: rgb(0x30A46C),
            success_text: rgb(0x3DD68C),
            success_soft: rgb(0x132D21),
            amber: rgb(0xFFCA16),
            warning: rgb(0xFFCA16),
            danger: rgb(0xE5484D),
            danger_text: rgb(0xFF9592),
            danger_soft: rgb(0x3B1219),
            modal_backdrop: rgba(0x000000B3),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: rgb(0xF9F9FB),
            bg_sidebar: rgb(0xF9F9FB),
            bg_card: rgb(0xFCFCFD),
            bg_input: rgb(0xF0F0F3),
            bg_subtle: rgb(0xF0F0F3),
            bg_hover: rgb(0xE8E8EC),
            bg_pill: rgb(0xF0F0F3),
            border: rgb(0xD9D9E0),
            border_strong: rgb(0xB9BBC6),
            text_primary: rgb(0x1C2024),
            text_secondary: rgb(0x60646C),
            text_muted: rgb(0x60646C),
            accent: rgb(0x3E63DD),
            accent_text: rgb(0x3A5BC7),
            accent_soft: rgb(0xD2DEFF),
            accent_fg: rgb(0xFCFCFD),
            success: rgb(0x30A46C),
            success_text: rgb(0x218358),
            success_soft: rgb(0xE6F6EB),
            amber: rgb(0xAB6400),
            warning: rgb(0xAB6400),
            danger: rgb(0xE5484D),
            danger_text: rgb(0xCE2C31),
            danger_soft: rgb(0xFEEBEC),
            modal_backdrop: rgba(0x00000080),
        }
    }

}
