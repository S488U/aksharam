mod app;
mod config;
mod editor_tab;
mod fs_util;
mod session;
mod shortcuts;
mod stats;
mod themes;
mod vault;

use app::{NotePadApp, register_keybindings};
use gpui_kit::component::TitleBar;
use gpui_kit::{AppContext as _, TaskExt as _, WindowBounds, WindowDecorations, WindowOptions, px, size};

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            register_keybindings(cx);

            let bounds = WindowBounds::centered(None, size(px(1160.), px(760.)), cx);
            let mut titlebar = TitleBar::title_bar_options();
            titlebar.title = Some("NotePad".into());
            let options = WindowOptions {
                window_bounds: Some(bounds),
                window_min_size: Some(size(px(640.), px(460.))),
                window_decorations: Some(WindowDecorations::Client),
                titlebar: Some(titlebar),
                app_owns_titlebar_drag: true,
                ..Default::default()
            };

            let cli_paths: Vec<std::path::PathBuf> =
                std::env::args_os().skip(1).map(Into::into).collect();

            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| NotePadApp::new(cli_paths, window, cx))
            })
            .detach_and_log_err(cx);
        });
}
