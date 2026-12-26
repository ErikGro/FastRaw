#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod features;
mod ui;

use gpui_kit::component::Theme;
use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use app::menu;
use app::shell::Shell;
use features::browser;
use ui::zoom;

fn main() {
    gpui_kit::application()
        // The smaller `Assets` bundle draws most of `IconName` as blank space, without an error.
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            zoom::init(cx);
            menu::init(cx);
            browser::init(cx);
            Theme::sync_system_appearance(None, cx);

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(960.), px(640.)),
                    cx,
                ))),
                window_min_size: Some(size(px(800.), px(500.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("FastRaw".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |_window, cx| {
                #[cfg(feature = "performance")]
                features::performance::init(_window.window_handle(), cx);
                cx.new(Shell::new)
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
