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
    pub accent_soft: Rgba,
    pub accent_fg: Rgba,
    pub success: Rgba,
    pub success_soft: Rgba,
    pub amber: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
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

    pub fn dark() -> Self {
        // High-contrast Studio Dark: distinct layer steps + vivid blue active highlight
        Self {
            is_dark: true,
            bg_canvas: rgb(0x0E1117),
            bg_sidebar: rgb(0x141923),
            bg_card: rgb(0x1B2230),
            bg_input: rgb(0x111620),
            bg_subtle: rgb(0x252E40),
            bg_hover: rgb(0x2F3B52),
            bg_pill: rgb(0x232C3D),
            border: rgb(0x2D374A),
            border_strong: rgb(0x41506B),
            text_primary: rgb(0xF8FAFC),
            text_secondary: rgb(0xB4C0D3),
            text_muted: rgb(0x7F8EA6),
            accent: rgb(0x3B82F6),        // Crisp Studio Blue active block
            accent_soft: rgb(0x1C3254),
            accent_fg: rgb(0xFFFFFF),
            success: rgb(0x22C55E),
            success_soft: rgb(0x133425),
            amber: rgb(0xF59E0B),
            warning: rgb(0xF59E0B),
            danger: rgb(0xEF4444),
            danger_soft: rgb(0x3E1B20),
            modal_backdrop: rgba(0x000000BF),
        }
    }

    pub fn light() -> Self {
        // High-contrast Daylight Slate: unmistakable card separation + crisp blue active blocks
        Self {
            is_dark: false,
            bg_canvas: rgb(0xE8EDF4),     // Distinct cool slate backdrop so white cards pop
            bg_sidebar: rgb(0xDCE3EE),    // Grounded sidebar surface
            bg_card: rgb(0xFFFFFF),       // Crisp white elevated cards
            bg_input: rgb(0xE2E8F0),      // Clearly visible input & meter track
            bg_subtle: rgb(0xE2E8F0),     // Clearly visible segmented track & buttons
            bg_hover: rgb(0xCBD5E1),      // Clear hover feedback
            bg_pill: rgb(0xE2E8F0),       // Distinct telemetry capsule
            border: rgb(0xCBD5E1),        // Crisp visible card & control borders
            border_strong: rgb(0x94A3B8),
            text_primary: rgb(0x0F172A),
            text_secondary: rgb(0x334155),
            text_muted: rgb(0x64748B),
            accent: rgb(0x2563EB),        // Vivid Royal Blue for unmistakable active state
            accent_soft: rgb(0xDBEAFE),   // Soft Sky Blue for selected row/sidebar
            accent_fg: rgb(0xFFFFFF),
            success: rgb(0x16A34A),
            success_soft: rgb(0xDCFCE7),
            amber: rgb(0xB45309),
            warning: rgb(0xD97706),
            danger: rgb(0xDC2626),
            danger_soft: rgb(0xFEE2E2),
            modal_backdrop: rgba(0x0F172A80),
        }
    }
}
