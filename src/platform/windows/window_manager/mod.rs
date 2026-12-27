mod desktop;
pub mod events;
pub mod focus;
pub mod frame;
pub mod layout;
pub mod managed_window;
pub mod platform;
pub mod taskbar;
#[cfg(test)]
mod tests;

pub use desktop::Win32Desktop;
pub use events::Hooks;
pub use managed_window::ManagedWindow;
pub use platform::Win32Platform;

use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND, System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*,
};

pub fn needs_restore(h: HWND) -> bool {
    unsafe { IsWindowVisible(h) == 0 || IsIconic(h) != 0 }
}

/// The window of a thread that Windows is moving or resizing, or null.
fn moving_window(thread: u32) -> HWND {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetGUIThreadInfo(thread, &mut info);
    }
    info.hwndMoveSize
}

pub fn dragging(h: HWND) -> bool {
    moving_window(unsafe { GetWindowThreadProcessId(h, null_mut()) }) == h
}

pub fn dragging_any_frame() -> bool {
    !moving_window(unsafe { GetCurrentThreadId() }).is_null()
}

pub fn show(h: HWND) {
    unsafe {
        if IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOW);
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
    }
}
