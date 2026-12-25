#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
#[cfg(debug_assertions)]
mod debug_menu;
mod develop;
mod editor;
mod folder;
mod menu;
mod raw;
#[cfg(test)]
mod sample_tests;
mod selection;
mod settings;
mod shell;
mod zoom;

use gpui_kit::component::Theme;
use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use shell::Shell;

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
            gpui_kit::open_window(options, cx, |_, cx| cx.new(Shell::new)).detach_and_log_err(cx);
            cx.activate(true);
        });
}
