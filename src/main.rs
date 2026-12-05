#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod engine_bridge;
mod gpu_monitor;
mod i18n;
mod scanner;
mod ui;
mod win_audio;

use config::AppConfig;
use gpui::{
    px, size, App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions,
};
use ui::app_view::EasyRvcApp;

fn recover_mic_if_crashed() {
    let mut cfg = AppConfig::load();
    if let Some(orig_id) = cfg.saved_original_mic_id.take() {
        let _ = win_audio::set_default_audio_endpoint(&orig_id);
        cfg.save();
    }
}

fn main() {
    // Elevated helper mode: hide confusing `CABLE In 16ch` and rename VB-CABLE endpoints cleanly
    if std::env::args().any(|a| a == "--optimize-vbcable") {
        let _ = win_audio::apply_vbcable_friendly_names_elevated();
        return;
    }

    recover_mic_if_crashed();

    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(940.0), px(690.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Easy-RVC".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_min_size: Some(size(px(820.0), px(580.0))),
            ..Default::default()
        };

        let _ = cx.open_window(options, |window, cx| {
            cx.new(|cx| EasyRvcApp::new(window, cx))
        });
    });
}
