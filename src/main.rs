#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod brand;
mod color_picker;
mod config;
mod edge_scrollbar;
mod editor_tab;
mod fs_util;
mod ipc;
mod markdown;
mod session;
mod setting_slider;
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

#[derive(Debug, Default, PartialEq, Eq)]
struct CliArgs {
    paths: Vec<std::path::PathBuf>,
    open_about: bool,
    no_session: bool,
    show_version: bool,
    show_help: bool,
}

fn parse_cli_args<I, S>(args: I) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut parsed = CliArgs::default();
    let mut after_double_dash = false;
    for raw in args {
        let arg = raw.as_ref();
        if after_double_dash {
            parsed.paths.push(arg.into());
            continue;
        }
        match arg {
            "--" => after_double_dash = true,
            "-v" | "-V" | "--version" => {
                parsed.show_version = true;
                return parsed;
            }
            "-h" | "--help" => {
                parsed.show_help = true;
                return parsed;
            }
            "--about" => parsed.open_about = true,
            "--no-session" => parsed.no_session = true,
            _ => parsed.paths.push(arg.into()),
        }
    }
    parsed
}

#[cfg(any(target_os = "windows", test))]
fn encode_utf16_nul(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn set_windows_app_user_model_id(app_id: &str) {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
    }
    let wide = encode_utf16_nul(app_id);
    // SAFETY: `wide` is NUL-terminated UTF-16 and lives for the duration of the call.
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
    }
}

#[cfg(not(target_os = "windows"))]
fn set_windows_app_user_model_id(_app_id: &str) {}

fn main() {
    let cli = parse_cli_args(std::env::args().skip(1));
    if cli.show_version {
        println!(
            "{} {} ({}, {})",
            brand::APP_NAME,
            brand::APP_VERSION,
            brand::APP_CATEGORY,
            brand::APP_TYPE
        );
        return;
    }
    if cli.show_help {
        println!(
            "{} ({}) v{}\n{}\n\nUsage: {} [OPTIONS] [FILES...]\n\nOptions:\n  --no-session  Open without restoring or modifying the saved session\n  --about       Open Settings to the About view\n  -v, --version Print version information and exit\n  -h, --help    Print this help message and exit",
            brand::APP_NAME,
            brand::APP_SYMBOL,
            brand::APP_VERSION,
            brand::APP_DESCRIPTION,
            brand::APP_SLUG
        );
        return;
    }

    set_windows_app_user_model_id(brand::APP_ID);

    let cwd = std::env::current_dir().ok();
    let cli_paths = ipc::resolve_cli_paths(&cli.paths, cwd.as_deref());
    let open_about = cli.open_about;
    let no_session = cli.no_session;

    let (ipc_server, ipc_rx) = if no_session {
        (None, None)
    } else {
        let socket_path = ipc::default_socket_path();
        let msg = ipc::IpcMessage {
            paths: cli_paths.clone(),
            open_about,
        };
        if ipc::try_send(&socket_path, &msg) {
            return;
        }
        let (tx, rx) = async_channel::unbounded();
        let server = ipc::IpcServer::bind(socket_path, tx).ok();
        (server, Some(rx))
    };

    let initial_window_state = if no_session {
        config::SavedWindowState::default()
    } else {
        config::AppConfig::load().window_state
    };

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

            let (win_w, win_h) = initial_window_state.sanitized_size();
            let normal_bounds =
                WindowBounds::centered(None, size(px(win_w), px(win_h)), cx).get_bounds();
            let bounds = if initial_window_state.maximized {
                WindowBounds::Maximized(normal_bounds)
            } else {
                WindowBounds::Windowed(normal_bounds)
            };
            let mut titlebar = TitleBar::title_bar_options();
            titlebar.title = Some(brand::APP_NAME.into());
            let options = WindowOptions {
                window_bounds: Some(bounds),
                window_min_size: Some(size(
                    px(config::SavedWindowState::MIN_WIDTH),
                    px(config::SavedWindowState::MIN_HEIGHT),
                )),
                window_decorations: if cfg!(target_os = "windows") {
                    None
                } else {
                    Some(WindowDecorations::Client)
                },
                titlebar: Some(titlebar),
                app_id: Some(brand::APP_ID.to_string()),
                app_owns_titlebar_drag: true,
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| {
                    AksharamApp::new(cli_paths, open_about, no_session, ipc_server, ipc_rx, window, cx)
                })
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_utf16_nul_terminates_app_id() {
        let encoded = encode_utf16_nul(brand::APP_ID);
        assert_eq!(encoded.last(), Some(&0));
        assert_eq!(
            String::from_utf16(&encoded[..encoded.len() - 1]).unwrap(),
            brand::APP_ID
        );
    }

    #[test]
    fn parse_cli_args_handles_no_session_and_double_dash() {
        let parsed = parse_cli_args(["--no-session", "a.txt", "--about", "--", "--weird.md"]);
        assert!(parsed.no_session);
        assert!(parsed.open_about);
        assert!(!parsed.show_help);
        assert!(!parsed.show_version);
        assert_eq!(
            parsed.paths,
            vec![
                std::path::PathBuf::from("a.txt"),
                std::path::PathBuf::from("--weird.md"),
            ]
        );

        let default = parse_cli_args(["file.txt"]);
        assert!(!default.no_session);
        assert_eq!(default.paths, vec![std::path::PathBuf::from("file.txt")]);
    }
}
