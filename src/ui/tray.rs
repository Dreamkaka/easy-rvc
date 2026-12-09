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

fn build_procedural_icon() -> Option<Icon> {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();

            if dist <= 14.5 {
                // Dark navy circle background
                let mut r = 20u8;
                let mut g = 27u8;
                let mut b = 45u8;

                // Subtle cyan ring
                if dist >= 12.2 {
                    r = 56;
                    g = 189;
                    b = 248;
                } else {
                    // 3 clean audio equalizer bars in emerald/cyan
                    let in_bar_1 = (8..=10).contains(&x) && (12..=20).contains(&y);
                    let in_bar_2 = (14..=17).contains(&x) && (8..=24).contains(&y);
                    let in_bar_3 = (21..=23).contains(&x) && (13..=19).contains(&y);
                    if in_bar_1 || in_bar_2 || in_bar_3 {
                        r = 34;
                        g = 197;
                        b = 94;
                    }
                }
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = 255;
            }
        }
    }

    Icon::from_rgba(rgba, size, size).ok()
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

        let tray = build_procedural_icon().and_then(|icon| {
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
