#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_audio;
mod config;
mod engine_bridge;
mod gpu_monitor;
mod i18n;
mod scanner;
mod ui;
mod win_audio;

use gpui::{
    px, size, App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions,
};
use ui::app_view::EasyRvcApp;

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--capture-app-audio") {
        let ids = args.next().and_then(|pid| pid.parse().ok())
            .zip(args.next().and_then(|pid| pid.parse().ok()));
        let result = ids.ok_or_else(|| "Expected audio source and parent process IDs".to_owned())
            .and_then(|(pid, parent)| app_audio::capture(pid, parent));
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    // Elevated helper mode: hide confusing `CABLE In 16ch` and rename VB-CABLE endpoints cleanly
    if std::env::args().any(|a| a == "--optimize-vbcable") {
        let _ = win_audio::apply_vbcable_friendly_names_elevated();
        return;
    }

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
