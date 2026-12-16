mod app;
mod config;
mod edge_scrollbar;
mod editor_tab;
mod fs_util;
mod markdown;
mod session;
mod shortcuts;
mod stats;
mod themes;
mod vault;
mod window_controls;

use app::{NotePadApp, register_keybindings};
use gpui_kit::assets::AllAssets;
use gpui_kit::component::{ActiveTheme as _, TitleBar, set_icon_resolver};
use gpui_kit::{
    AppContext as _, AssetSource, Result as GpuiResult, SharedString, TaskExt as _, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};
use std::borrow::Cow;

const DARK_THIN_PREFIX: &str = "dark_thin/";

struct ThemeAwareAssets;

impl AssetSource for ThemeAwareAssets {
    fn load(&self, path: &str) -> GpuiResult<Option<Cow<'static, [u8]>>> {
        if let Some(inner_path) = path.strip_prefix(DARK_THIN_PREFIX) {
            let Some(bytes) = AllAssets.load(inner_path)? else {
                return Ok(None);
            };
            if inner_path.ends_with(".svg")
                && let Ok(svg) = std::str::from_utf8(&bytes)
            {
                let thinned = svg
                    .replace("stroke-width=\"2\"", "stroke-width=\"1.45\"")
                    .replace("stroke-width='2'", "stroke-width='1.45'");
                return Ok(Some(Cow::Owned(thinned.into_bytes())));
            }
            return Ok(Some(bytes));
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> GpuiResult<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(ThemeAwareAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            set_icon_resolver(cx, |path, cx| {
                if cx.theme().mode.is_dark() && path.ends_with(".svg") {
                    Some(format!("{DARK_THIN_PREFIX}{path}").into())
                } else {
                    None
                }
            });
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
