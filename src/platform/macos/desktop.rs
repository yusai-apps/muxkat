use super::{
    MacPlatform, ax, catalog, frame_window, layout,
    managed_window::{ManagedWindow, Window, is_managed},
    screen,
};
use crate::app::{WindowManager, manager};
use muxkat_shared::{
    core::{app::Identity, settings::FrameBounds},
    window_manager::{Desktop, Front, ScreenPoint},
};
use muxkat_ui::Handle;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSWindow, NSWorkspace};

#[derive(Clone, Copy, Default)]
pub struct MacDesktop;

pub fn frontmost_pid() -> Option<i32> {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
}

/// The focused window of the active app, or `None` while that is Muxkat.
pub fn focused_window() -> Option<Window> {
    let pid = frontmost_pid().filter(|&pid| pid != std::process::id() as i32)?;
    let element = ax::focused_window(pid)?;
    Some(Window { pid, element })
}

impl Desktop for MacDesktop {
    // GPUI owns the window. `frame_window` looks it up before each use, so a handle that outlives
    // it is harmless.
    type Handle = *mut NSWindow;
    type Platform = MacPlatform;
    type Ui = Handle;

    fn platform(&self, frame: Option<Self::Handle>) -> MacPlatform {
        MacPlatform(frame.unwrap_or(std::ptr::null_mut()))
    }

    fn store(&self, manager: WindowManager) {
        manager::store(manager);
    }

    fn front(&self, frames: &[Self::Handle]) -> Front<Self::Handle, Window> {
        // A frame can have the keyboard while another app is the active one.
        let key = MainThreadMarker::new()
            .and_then(|mtm| NSApplication::sharedApplication(mtm).keyWindow())
            .map(|window| Retained::as_ptr(&window).cast_mut());
        if let Some(key) = key {
            return if frames.contains(&key) {
                Front::Frame(key)
            } else {
                Front::Nothing
            };
        }
        let Some(window) = focused_window().filter(|w| !w.element.flag("AXMinimized")) else {
            return Front::Nothing;
        };
        let owner = window.element.sheet_owner();
        Front::Window {
            owner: Window {
                pid: window.pid,
                element: owner.unwrap_or_else(|| window.element.clone()),
            },
            window,
        }
    }

    fn is_groupable(&self, window: &Window) -> bool {
        !is_managed(&window.element) && ax::windows(window.pid).contains(&window.element)
    }

    fn identity(&self, window: &Window) -> Option<Identity> {
        catalog::identity_of(window.pid)
    }

    fn ungrouped(
        &self,
        wanted: impl Fn(&Identity) -> bool,
    ) -> Result<Vec<(Window, Identity)>, String> {
        Ok(catalog::ungrouped(wanted))
    }

    fn window(&self, managed: &ManagedWindow) -> Window {
        managed.window.clone()
    }

    fn is_minimized(&self, managed: &ManagedWindow) -> bool {
        managed.is_minimized()
    }

    fn minimize(&self, managed: &ManagedWindow) {
        managed.minimize();
    }

    fn hide(&self, frame: Self::Handle) {
        frame_window::hide(frame);
    }

    fn raise(&self, frame: Self::Handle) -> Result<(), String> {
        layout::raise(frame);
        Ok(())
    }

    fn bounds(&self, frame: Self::Handle) -> Option<FrameBounds> {
        frame_window::with(frame, |window| screen::to_bounds(window.frame()))
    }

    fn move_under(&self, frame: Self::Handle, point: ScreenPoint) -> Result<(), String> {
        frame_window::move_under(frame, point);
        Ok(())
    }
}
