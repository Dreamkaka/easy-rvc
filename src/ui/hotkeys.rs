//! Zero-overhead native Windows global hotkeys running on a dedicated Win32 message thread,
//! so hotkeys work reliably during fullscreen games and while minimized to the system tray.

use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    /// Ctrl + Alt + M: Toggle voice changer on/off
    ToggleVoice,
    /// Ctrl + Alt + 0: Stop currently playing Soundpad clip
    StopSfx,
    /// Ctrl + Alt + 1..9: Play Soundpad clip at index 0..8
    PlaySfxIndex(usize),
}

pub struct GlobalHotkeyListener {
    rx: Receiver<HotkeyAction>,
    pub voice_available: bool,
    pub stop_available: bool,
    pub sound_available: [bool; 9],
}

impl GlobalHotkeyListener {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let (availability_tx, availability_rx) = mpsc::channel();

        #[cfg(windows)]
        std::thread::spawn(move || {
            use windows::Win32::UI::Input::KeyboardAndMouse::{
                RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
            };
            use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

            let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
            const ID_TOGGLE_VOICE: i32 = 100;
            const ID_STOP_SFX: i32 = 101;
            const ID_SFX_BASE: i32 = 200; // 200..208 => Ctrl+Alt+1..9

            unsafe {
                // 'M' = 0x4D, '0' = 0x30, '1'..'9' = 0x31..0x39
                let voice_available = RegisterHotKey(None, ID_TOGGLE_VOICE, mods, 0x4D).is_ok();
                let stop_available = RegisterHotKey(None, ID_STOP_SFX, mods, 0x30).is_ok();
                let sound_available = std::array::from_fn(|idx| {
                    RegisterHotKey(None, ID_SFX_BASE + idx as i32, mods, 0x31 + idx as u32).is_ok()
                });
                let _ = availability_tx.send((voice_available, stop_available, sound_available));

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

                let _ = UnregisterHotKey(None, ID_TOGGLE_VOICE);
                let _ = UnregisterHotKey(None, ID_STOP_SFX);
                for idx in 0..9i32 {
                    let _ = UnregisterHotKey(None, ID_SFX_BASE + idx);
                }
            }
        });

        #[cfg(not(windows))]
        drop((tx, availability_tx));

        let (voice_available, stop_available, sound_available) = availability_rx.recv().unwrap_or_default();
        Self { rx, voice_available, stop_available, sound_available }
    }

    pub fn poll_actions(&self) -> Vec<HotkeyAction> {
        let mut out = Vec::new();
        while let Ok(act) = self.rx.try_recv() {
            out.push(act);
        }
        out
    }
}
