//! Window Zones' platform-neutral placement/runtime logic and native adapters.
//!
//! Geometry, actions, configuration, and history are independent of OS handles.
//! Platform adapters provide identified windows, usable areas, moves, and hotkeys.

pub mod actions;
pub mod config;
#[cfg(target_os = "linux")]
pub mod cosmic_integration;
pub mod dispatcher;
pub mod display_movement;
pub mod executor;
pub mod geometry;
#[cfg(target_os = "linux")]
pub mod gnome_integration;
pub mod hotkey_system;
#[cfg(target_os = "linux")]
pub mod kwin_integration;
pub mod logging;
#[cfg(target_os = "macos")]
pub mod macos_window_system;
pub mod runtime;
#[cfg(target_os = "linux")]
pub mod wayland_window_system;
pub mod window_system;
#[cfg(any(target_os = "windows", test))]
pub mod windows_window_system;
#[cfg(target_os = "linux")]
pub mod x11_window_system;
pub mod zones;

pub use actions::{Action, Binding, Direction};
pub use config::{
    AppConfig, BindingValidationError, ConfigError, parse_config, read_config_file,
    replace_config_file, starter_config, validate_and_normalize_app_config,
    validate_and_normalize_bindings,
};
#[cfg(target_os = "linux")]
pub use cosmic_integration::{
    COSMIC_INTERFACE, COSMIC_OBJECT_PATH, COSMIC_SERVICE_NAME, CosmicWindowSystem,
};
pub use dispatcher::{DispatchHotkeyError, dispatch_hotkey};
pub use display_movement::move_window_to_display;
pub use executor::{ExecuteActionError, WindowHistory, execute_action};
pub use geometry::{DisplayGeometry, Rect};
#[cfg(target_os = "linux")]
pub use gnome_integration::{
    GNOME_INTERFACE, GNOME_OBJECT_PATH, GNOME_SERVICE_NAME, GnomeHotkeySystem,
    GnomeIntegrationError, GnomeWindowSystem,
};
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub use hotkey_system::NativeHotkeySystem;
pub use hotkey_system::{HotkeyEvent, HotkeySystem, HotkeySystemError};
#[cfg(target_os = "linux")]
pub use kwin_integration::{
    KWIN_INTERFACE, KWIN_OBJECT_PATH, KWIN_PROTOCOL_MAJOR, KWIN_SERVICE_NAME, KwinHotkeySystem,
    KwinIntegrationError, KwinWindowSystem, run_kwin_companion_service,
};
#[cfg(target_os = "macos")]
pub use macos_window_system::MacOSWindowSystem;
pub use runtime::{
    App, ConfigLoadError, ConfigPathError, ConfigState, DispatchState, HOTKEY_RETRY_INTERVAL,
    HotkeyRegistrationState, RuntimeEvent, default_config_path,
};
#[cfg(target_os = "linux")]
pub use wayland_window_system::{
    ScriptedCompositor, WaylandBackend, WaylandWindowSystem, resolve_wayland_backend,
};
pub use window_system::{FocusedWindow, WindowId, WindowMove, WindowSystem, WindowSystemError};
#[cfg(target_os = "windows")]
pub use windows_window_system::WindowsWindowSystem;
#[cfg(target_os = "linux")]
pub use x11_window_system::{X11HotkeySystem, X11WindowSystem};
pub use zones::{
    BuiltInZone, ZoneDefinition, built_in_zone_from_name, rect_for_built_in_zone, rect_for_zone,
};
