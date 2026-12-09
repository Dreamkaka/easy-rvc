//! Zero-overhead native Windows global hotkeys running on a dedicated Win32 message thread,
//! so hotkeys work reliably during fullscreen games and while minimized to the system tray.
//! Supports live rebinding when the user customizes shortcuts in Settings.

use crate::config::HotkeyConfig;
use gpui_kit::Keystroke;
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    /// Toggle voice changer on/off
    ToggleVoice,
    /// Stop currently playing Soundpad clip
    StopSfx,
    /// Play Soundpad clip at index 0..8
    PlaySfxIndex(usize),
}

pub const MOD_ALT_BIT: u32 = 0x0001;
pub const MOD_CONTROL_BIT: u32 = 0x0002;
pub const MOD_SHIFT_BIT: u32 = 0x0004;
pub const MOD_NOREPEAT_BIT: u32 = 0x4000;

/// Parses a modifier-only string (e.g. `"Ctrl+Alt"`, `"Ctrl+Shift"`, `"Alt+Shift"`).
/// Returns `None` if empty or invalid (disabling the group).
pub fn parse_modifier_spec(spec: &str) -> Option<u32> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut mods = 0u32;
    for part in trimmed.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        if part.eq_ignore_ascii_case("ctrl") || part.eq_ignore_ascii_case("control") {
            mods |= MOD_CONTROL_BIT;
        } else if part.eq_ignore_ascii_case("alt") {
            mods |= MOD_ALT_BIT;
        } else if part.eq_ignore_ascii_case("shift") {
            mods |= MOD_SHIFT_BIT;
        } else {
            return None;
        }
    }
    (mods != 0).then_some(mods | MOD_NOREPEAT_BIT)
}

fn parse_vk(key: &str) -> Option<(u32, bool)> {
    let upper = key.trim().to_ascii_uppercase();
    if upper.len() == 1 {
        let b = upper.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some((b as u32, false));
        }
        return match b {
            b'-' => Some((0xBD, false)),
            b'=' => Some((0xBB, false)),
            b'[' => Some((0xDB, false)),
            b']' => Some((0xDD, false)),
            b';' => Some((0xBA, false)),
            b'\'' => Some((0xDE, false)),
            b',' => Some((0xBC, false)),
            b'.' => Some((0xBE, false)),
            b'/' => Some((0xBF, false)),
            b'`' => Some((0xC0, false)),
            _ => None,
        };
    }
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(num) = rest.parse::<u32>() {
            if (1..=12).contains(&num) {
                return Some((0x70 + (num - 1), true));
            }
        }
    }
    if let Some(rest) = upper.strip_prefix("NUM") {
        if let Ok(num) = rest.parse::<u32>() {
            if num <= 9 {
                return Some((0x60 + num, false));
            }
        }
    }
    match upper.as_str() {
        "SPACE" => Some((0x20, false)),
        "INSERT" | "INS" => Some((0x2D, true)),
        "DELETE" | "DEL" => Some((0x2E, true)),
        "HOME" => Some((0x24, true)),
        "END" => Some((0x23, true)),
        "PAGEUP" | "PGUP" => Some((0x21, true)),
        "PAGEDOWN" | "PGDN" => Some((0x22, true)),
        "PAUSE" => Some((0x13, true)),
        _ => None,
    }
}

/// Parses a full hotkey specification such as `"Ctrl+Alt+M"` or `"F9"` into `(win32_mods, vk)`.
/// Non-function keys require at least one modifier so typing never gets hijacked globally.
pub fn parse_hotkey_spec(spec: &str) -> Option<(u32, u32)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut mods = 0u32;
    let mut key_token: Option<&str> = None;
    for part in parts {
        if part.eq_ignore_ascii_case("ctrl") || part.eq_ignore_ascii_case("control") {
            mods |= MOD_CONTROL_BIT;
        } else if part.eq_ignore_ascii_case("alt") {
            mods |= MOD_ALT_BIT;
        } else if part.eq_ignore_ascii_case("shift") {
            mods |= MOD_SHIFT_BIT;
        } else if key_token.is_none() {
            key_token = Some(part);
        } else {
            return None;
        }
    }
    let (vk, allow_bare) = parse_vk(key_token?)?;
    if mods == 0 && !allow_bare {
        return None;
    }
    Some((mods | MOD_NOREPEAT_BIT, vk))
}

/// Converts a GPUI `Keystroke` captured in Settings into a canonical hotkey string
/// (or returns `None` if it is a modifier-only press or an unsafe bare typing key).
pub fn format_captured_keystroke(ks: &Keystroke) -> Option<String> {
    let raw_key = ks.key.trim();
    if raw_key.is_empty()
        || matches!(
            raw_key.to_ascii_lowercase().as_str(),
            "control" | "alt" | "shift" | "platform" | "meta" | "escape" | "enter" | "backspace" | "tab"
        )
    {
        return None;
    }
    let canonical_key = match raw_key.to_ascii_lowercase().as_str() {
        "space" => "Space".to_string(),
        "insert" => "Insert".to_string(),
        "delete" => "Delete".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        other if other.len() == 1 => other.to_ascii_uppercase(),
        other if other.starts_with('f') && other[1..].parse::<u32>().is_ok_and(|n| (1..=12).contains(&n)) => {
            other.to_ascii_uppercase()
        }
        _ => return None,
    };

    let mut parts: Vec<String> = Vec::new();
    if ks.modifiers.control {
        parts.push("Ctrl".into());
    }
    if ks.modifiers.alt {
        parts.push("Alt".into());
    }
    if ks.modifiers.shift {
        parts.push("Shift".into());
    }
    parts.push(canonical_key);
    let candidate = parts.join("+");
    parse_hotkey_spec(&candidate).map(|_| candidate)
}

pub struct GlobalHotkeyListener {
    rx: Receiver<HotkeyAction>,
    #[cfg(windows)]
    thread_id: Option<u32>,
    worker: Option<JoinHandle<()>>,
    pub voice_available: bool,
    pub stop_available: bool,
    pub sound_available: [bool; 9],
}

impl GlobalHotkeyListener {
    pub fn start(config: &HotkeyConfig) -> Self {
        let mut listener = Self {
            rx: mpsc::channel().1,
            #[cfg(windows)]
            thread_id: None,
            worker: None,
            voice_available: false,
            stop_available: false,
            sound_available: [false; 9],
        };
        listener.rebind(config);
        listener
    }

    pub fn rebind(&mut self, config: &HotkeyConfig) {
        self.stop_worker();

        let voice_spec = parse_hotkey_spec(&config.toggle_voice);
        let stop_spec = parse_hotkey_spec(&config.stop_sfx);
        let sfx_mod = parse_modifier_spec(&config.soundpad_modifier);

        let (tx, rx) = mpsc::channel();
        let (init_tx, init_rx) = mpsc::channel();

        #[cfg(windows)]
        let worker = Some(std::thread::spawn(move || {
            use windows::Win32::System::Threading::GetCurrentThreadId;
            use windows::Win32::UI::Input::KeyboardAndMouse::{
                HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
            };
            use windows::Win32::UI::WindowsAndMessaging::{
                GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_HOTKEY,
            };

            const ID_TOGGLE_VOICE: i32 = 100;
            const ID_STOP_SFX: i32 = 101;
            const ID_SFX_BASE: i32 = 200; // 200..208 => 1..9

            unsafe {
                // Force creation of this thread's message queue before publishing thread_id.
                let mut init_msg = MSG::default();
                let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);
                let tid = GetCurrentThreadId();

                let voice_available = match voice_spec {
                    Some((mods, vk)) => {
                        RegisterHotKey(None, ID_TOGGLE_VOICE, HOT_KEY_MODIFIERS(mods), vk).is_ok()
                    }
                    None => true,
                };
                let stop_available = match stop_spec {
                    Some((mods, vk)) => {
                        RegisterHotKey(None, ID_STOP_SFX, HOT_KEY_MODIFIERS(mods), vk).is_ok()
                    }
                    None => true,
                };
                let sound_available = std::array::from_fn(|idx| match sfx_mod {
                    Some(mods) => RegisterHotKey(
                        None,
                        ID_SFX_BASE + idx as i32,
                        HOT_KEY_MODIFIERS(mods),
                        0x31 + idx as u32,
                    )
                    .is_ok(),
                    None => true,
                });
                let _ = init_tx.send((tid, voice_available, stop_available, sound_available));

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_HOTKEY {
                        let id = msg.wParam.0 as i32;
                        let action = if id == ID_TOGGLE_VOICE {
                            Some(HotkeyAction::ToggleVoice)
                        } else if id == ID_STOP_SFX {
                            Some(HotkeyAction::StopSfx)
                        } else if (ID_SFX_BASE..ID_SFX_BASE + 9).contains(&id) {
                            Some(HotkeyAction::PlaySfxIndex((id - ID_SFX_BASE) as usize))
                        } else {
                            None
                        };
                        if let Some(act) = action {
                            if tx.send(act).is_err() {
                                break;
                            }
                        }
                    }
                }

                if voice_spec.is_some() {
                    let _ = UnregisterHotKey(None, ID_TOGGLE_VOICE);
                }
                if stop_spec.is_some() {
                    let _ = UnregisterHotKey(None, ID_STOP_SFX);
                }
                if sfx_mod.is_some() {
                    for idx in 0..9i32 {
                        let _ = UnregisterHotKey(None, ID_SFX_BASE + idx);
                    }
                }
            }
        }));

        #[cfg(not(windows))]
        let worker: Option<JoinHandle<()>> = {
            drop((tx, init_tx));
            None
        };

        self.rx = rx;
        self.worker = worker;
        if let Ok((tid, voice_available, stop_available, sound_available)) = init_rx.recv() {
            #[cfg(windows)]
            {
                self.thread_id = Some(tid);
            }
            #[cfg(not(windows))]
            let _ = tid;
            self.voice_available = voice_available;
            self.stop_available = stop_available;
            self.sound_available = sound_available;
        }
    }

    fn stop_worker(&mut self) {
        #[cfg(windows)]
        if let Some(tid) = self.thread_id.take() {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }

    pub fn poll_actions(&self) -> Vec<HotkeyAction> {
        let mut out = Vec::new();
        while let Ok(act) = self.rx.try_recv() {
            out.push(act);
        }
        out
    }
}

impl Drop for GlobalHotkeyListener {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_custom_hotkeys_and_rejects_bare_typing_keys() {
        assert_eq!(
            parse_hotkey_spec("Ctrl+Alt+M"),
            Some((MOD_CONTROL_BIT | MOD_ALT_BIT | MOD_NOREPEAT_BIT, 0x4D))
        );
        assert_eq!(
            parse_hotkey_spec("F9"),
            Some((MOD_NOREPEAT_BIT, 0x78))
        );
        assert_eq!(
            parse_hotkey_spec("Ctrl+Shift+0"),
            Some((MOD_CONTROL_BIT | MOD_SHIFT_BIT | MOD_NOREPEAT_BIT, 0x30))
        );
        // Bare letter without modifier must be rejected
        assert_eq!(parse_hotkey_spec("M"), None);
        assert_eq!(parse_hotkey_spec(""), None);
    }

    #[test]
    fn parses_modifier_presets() {
        assert_eq!(
            parse_modifier_spec("Ctrl+Alt"),
            Some(MOD_CONTROL_BIT | MOD_ALT_BIT | MOD_NOREPEAT_BIT)
        );
        assert_eq!(
            parse_modifier_spec("Ctrl+Shift"),
            Some(MOD_CONTROL_BIT | MOD_SHIFT_BIT | MOD_NOREPEAT_BIT)
        );
        assert_eq!(parse_modifier_spec(""), None);
    }
}
