mod app;
mod brand;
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

use app::{AksharamApp, register_keybindings};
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
        if path == "icons/aksharam.png" {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/aksharam-128.png"
            ))));
        }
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
    let mut cli_paths: Vec<std::path::PathBuf> = Vec::new();
    let mut open_about = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "-v" | "-V" | "--version" => {
                println!(
                    "{} {} ({}, {})",
                    brand::APP_NAME,
                    brand::APP_VERSION,
                    brand::APP_CATEGORY,
                    brand::APP_TYPE
                );
                return;
            }
            "-h" | "--help" => {
                println!(
                    "{} ({}) v{}\n{}\n\nUsage: {} [OPTIONS] [FILES...]\n\nOptions:\n  --about       Open Settings to the About view\n  -v, --version Print version information and exit\n  -h, --help    Print this help message and exit",
                    brand::APP_NAME,
                    brand::APP_SYMBOL,
                    brand::APP_VERSION,
                    brand::APP_DESCRIPTION,
                    brand::APP_SLUG
                );
                return;
            }
            "--about" => open_about = true,
            _ => cli_paths.push(arg.into()),
        }
    }

    gpui_kit::application()
        .with_assets(ThemeAwareAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_app_identity(brand::APP_ID, brand::APP_NAME);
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
            titlebar.title = Some(brand::APP_NAME.into());
            let options = WindowOptions {
                window_bounds: Some(bounds),
                window_min_size: Some(size(px(640.), px(460.))),
                window_decorations: Some(WindowDecorations::Client),
                titlebar: Some(titlebar),
                app_id: Some(brand::APP_ID.to_string()),
                app_owns_titlebar_drag: true,
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| AksharamApp::new(cli_paths, open_about, window, cx))
            })
            .detach_and_log_err(cx);
        });
}
