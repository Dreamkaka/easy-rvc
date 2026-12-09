use crate::i18n::Strings;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    ShowWindow,
    ToggleVoice,
    Quit,
}

pub struct TrayController {
    tray: Option<TrayIcon>,
    item_show: MenuItem,
    item_toggle: MenuItem,
    item_quit: MenuItem,
    id_show: MenuId,
    id_toggle: MenuId,
    id_quit: MenuId,
}

const APP_ICON_ICO: &[u8] = include_bytes!("../../assets/icon.ico");

fn decode_ico_dib_rgba(ico: &[u8], preferred_size: u32) -> Option<(Vec<u8>, u32, u32)> {
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if ico.len() < 6 + count * 16 {
        return None;
    }

    let mut best: Option<(u32, usize, usize, u32, u32)> = None;
    for i in 0..count {
        let base = 6 + i * 16;
        let w = if ico[base] == 0 { 256 } else { ico[base] as u32 };
        let h = if ico[base + 1] == 0 { 256 } else { ico[base + 1] as u32 };
        let size = u32::from_le_bytes(ico[base + 8..base + 12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(ico[base + 12..base + 16].try_into().ok()?) as usize;
        if offset + size > ico.len() || size < 40 {
            continue;
        }
        // Skip PNG-encoded frames (magic 0x89 'P' 'N' 'G'); pick 32-bit uncompressed DIB.
        if &ico[offset..offset + 4] == b"\x89PNG" {
            continue;
        }
        let header_size = u32::from_le_bytes(ico[offset..offset + 4].try_into().ok()?) as usize;
        let bpp = u16::from_le_bytes(ico[offset + 14..offset + 16].try_into().ok()?);
        let compression = u32::from_le_bytes(ico[offset + 16..offset + 20].try_into().ok()?);
        if header_size < 40 || bpp != 32 || compression != 0 {
            continue;
        }
        let score = w.abs_diff(preferred_size);
        if best.map(|b| score < b.0).unwrap_or(true) {
            best = Some((score, offset + header_size, size - header_size, w, h));
        }
    }

    let (_, pixel_offset, avail, w, h) = best?;
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    if avail < pixel_bytes || pixel_offset + pixel_bytes > ico.len() {
        return None;
    }

    // ICO DIBs store 32-bit BGRA bottom-up; convert to top-down RGBA.
    let src = &ico[pixel_offset..pixel_offset + pixel_bytes];
    let mut rgba = vec![0u8; pixel_bytes];
    let row_len = (w as usize) * 4;
    for y in 0..(h as usize) {
        let src_row = &src[((h as usize) - 1 - y) * row_len..((h as usize) - y) * row_len];
        let dst_row = &mut rgba[y * row_len..(y + 1) * row_len];
        for x in 0..(w as usize) {
            let o = x * 4;
            dst_row[o] = src_row[o + 2];
            dst_row[o + 1] = src_row[o + 1];
            dst_row[o + 2] = src_row[o];
            dst_row[o + 3] = src_row[o + 3];
        }
    }
    Some((rgba, w, h))
}

fn load_app_tray_icon() -> Option<Icon> {
    #[cfg(windows)]
    if let Ok(icon) = Icon::from_resource(1, None) {
        return Some(icon);
    }
    let (rgba, w, h) = decode_ico_dib_rgba(APP_ICON_ICO, 32)?;
    Icon::from_rgba(rgba, w, h).ok()
}

impl TrayController {
    pub fn new(s: Strings) -> Self {
        let menu = Menu::new();
        let item_show = MenuItem::new(
            s.t("显示 Easy-RVC 主界面", "Show Easy-RVC"),
            true,
            None,
        );
        let item_toggle = MenuItem::new(
            s.t("开启 / 关闭变声", "Toggle Voice Changer"),
            true,
            None,
        );
        let item_quit = MenuItem::new(
            s.t("退出（并恢复原麦克风）", "Exit (Restore Microphone)"),
            true,
            None,
        );

        let id_show = item_show.id().clone();
        let id_toggle = item_toggle.id().clone();
        let id_quit = item_quit.id().clone();

        let _ = menu.append(&item_show);
        let _ = menu.append(&item_toggle);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&item_quit);

        let tray = load_app_tray_icon().and_then(|icon| {
            TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip(s.t("Easy-RVC 实时变声器", "Easy-RVC Voice Changer"))
                .with_icon(icon)
                .build()
                .ok()
        });

        Self {
            tray,
            item_show,
            item_toggle,
            item_quit,
            id_show,
            id_toggle,
            id_quit,
        }
    }

    pub fn set_language(&self, s: Strings) {
        self.item_show
            .set_text(s.t("显示 Easy-RVC 主界面", "Show Easy-RVC"));
        self.item_toggle
            .set_text(s.t("开启 / 关闭变声", "Toggle Voice Changer"));
        self.item_quit
            .set_text(s.t("退出（并恢复原麦克风）", "Exit (Restore Microphone)"));
        if let Some(tray) = &self.tray {
            let _ = tray.set_tooltip(Some(s.t("Easy-RVC 实时变声器", "Easy-RVC Voice Changer")));
        }
    }

    pub fn set_model_status(&self, status: &str) {
        if let Some(tray) = &self.tray {
            let _ = tray.set_tooltip(Some(format!("Easy-RVC — {status}")));
        }
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            match ev {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    actions.push(TrayAction::ShowWindow);
                }
                _ => {}
            }
        }

        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.id_show {
                actions.push(TrayAction::ShowWindow);
            } else if ev.id == self.id_toggle {
                actions.push(TrayAction::ToggleVoice);
            } else if ev.id == self.id_quit {
                actions.push(TrayAction::Quit);
            }
        }

        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ico_decodes_32px_rgba_with_alpha() {
        let (rgba, w, h) = decode_ico_dib_rgba(APP_ICON_ICO, 32).expect("decode 32px ico frame");
        assert_eq!((w, h), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
        // Corner should be transparent, center should be opaque.
        assert_eq!(rgba[3], 0);
        assert_eq!(rgba[((16 * 32 + 16) * 4) + 3], 255);
    }
}
