//! What `app` needs from the operating system. Every system has to provide all of these names.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
use self::macos as system;
#[cfg(windows)]
use self::windows as system;

pub use system::{
    Desktop, app_data, apps_outlive_exit, catalog, catalog_notifier, dialogs, drag, frame_window,
    hotkeys, icons, is_moving_frame, menus, prepare, start, stop, stop_listening, theme,
    update_taskbar, wake, window_title,
};
