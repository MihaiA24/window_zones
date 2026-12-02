//! Settings window for Window Zones: edits the hotkey bindings and custom zones
//! in the config file. A running App picks up saved changes on its own.

mod document;
mod forms;
mod present;
mod settings;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use gpui::{AppContext as _, QuitMode, WindowBounds, WindowDecorations, WindowOptions, px, size};
use gpui_component::{Root, Theme, TitleBar};

use crate::settings::SettingsWindow;

const USAGE: &str = "\
Usage: window_zones_settings [--config PATH]

Opens a window that edits the hotkey bindings and custom zones in the Window
Zones config. A running Window Zones picks up saved changes on its own.

Options:
  --config PATH  Edit this config instead of the default one
  -h, --help     Show this help
";

fn main() -> ExitCode {
    let path = match config_path(std::env::args_os().skip(1)) {
        Ok(Some(path)) => path,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("window_zones_settings: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if !has_display() {
        eprintln!(
            "window_zones_settings: cannot open the window: no display; set WAYLAND_DISPLAY or DISPLAY"
        );
        return ExitCode::FAILURE;
    }

    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            gpui_component::init(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(980.), px(720.)), cx)),
                window_min_size: Some(size(px(640.), px(480.))),
                window_decorations: Some(WindowDecorations::Client),
                app_id: Some("window-zones-settings".to_string()),
                ..TitleBar::window_options()
            };
            let opened = cx.open_window(options, |window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
                window
                    .observe_window_appearance(|window, cx| {
                        Theme::sync_system_appearance(Some(window), cx);
                    })
                    .detach();
                let view = cx.new(|_| SettingsWindow::new(path));
                let settings = view.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    settings
                        .update(cx, |settings, cx| settings.may_close(window, cx))
                        .unwrap_or(true)
                });
                cx.new(|cx| Root::new(view, window, cx))
            });
            if let Err(error) = opened {
                eprintln!("window_zones_settings: cannot open the window: {error:#}");
                // Quitting through GPUI would end with status 0.
                std::process::exit(1);
            }
        });
    ExitCode::SUCCESS
}

/// Whether a window can be shown. Without a display server GPUI runs headless
/// on Linux: the window opens but is never shown, and the process keeps running.
fn has_display() -> bool {
    !cfg!(any(target_os = "linux", target_os = "freebsd"))
        || ["WAYLAND_DISPLAY", "DISPLAY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// The config path from the arguments, or `None` when help was asked for.
fn config_path(arguments: impl Iterator<Item = OsString>) -> Result<Option<PathBuf>, String> {
    let mut arguments = arguments;
    let mut path = None;
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(None),
            Some("--config") => {
                let value = arguments.next().ok_or("--config needs a path")?;
                path = Some(PathBuf::from(value));
            }
            _ => return Err(format!("unknown argument {}", argument.to_string_lossy())),
        }
    }
    match path {
        Some(path) => Ok(Some(path)),
        None => window_zones::default_config_path()
            .map(Some)
            .map_err(|error| error.to_string()),
    }
}
