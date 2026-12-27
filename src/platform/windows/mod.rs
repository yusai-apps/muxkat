mod app;
mod app_windows;
pub mod catalog;
pub mod dialogs;
pub mod drag;
pub mod frame_window;
pub mod hotkeys;
pub mod icons;
pub mod menus;
mod metrics;
pub mod theme;
mod tray;
mod win32;
mod window_manager;

pub use app::{app_data, catalog_notifier, prepare, start, stop, stop_listening, wake};
pub use app_windows::window_title;
pub use window_manager::{
    Win32Desktop as Desktop, dragging_any_frame as is_moving_frame, taskbar::update_taskbar,
};

/// Ending the app this way means signing out, which closes the apps in its groups too.
pub const APPS_OUTLIVE_EXIT: bool = false;
