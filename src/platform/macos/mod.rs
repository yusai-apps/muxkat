mod app;
mod ax;
pub mod catalog;
mod desktop;
pub mod dialogs;
pub mod drag;
pub mod frame_window;
pub mod hotkeys;
pub mod icons;
mod layout;
mod managed_window;
pub mod menus;
mod platform;
mod screen;
pub mod theme;

pub use app::{app_data, catalog_notifier, prepare, start, stop, stop_listening, wake};
pub use desktop::MacDesktop as Desktop;
pub use frame_window::is_moving_frame;
pub use managed_window::title as window_title;
use platform::MacPlatform;

use crate::app::WindowManager;

/// The apps in groups go on running, so they have to get their windows back first.
pub fn apps_outlive_exit() -> bool {
    true
}

/// The Dock shows one icon for each app and none for each window.
pub fn update_taskbar(_: &WindowManager, _: &WindowManager) -> Result<(), String> {
    Ok(())
}
