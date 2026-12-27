use super::{
    ManagedWindow, Win32Platform, focus,
    frame::{move_under, normal_bounds},
    needs_restore,
};
use crate::{
    app::{WindowManager, manager},
    platform::windows::app_windows::{is_groupable, ungrouped, window_identity},
};
use muxkat_shared::{
    core::{app::Identity, settings::FrameBounds},
    window_manager::{Desktop, Front, ScreenPoint},
};
use muxkat_ui::Handle;
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

#[derive(Clone, Copy, Default)]
pub struct Win32Desktop;

impl Desktop for Win32Desktop {
    type Handle = HWND;
    type Platform = Win32Platform;
    type Ui = Handle;

    fn platform(&self, frame: Option<HWND>) -> Win32Platform {
        Win32Platform(frame.unwrap_or(null_mut()))
    }

    fn store(&self, manager: WindowManager) {
        manager::store(manager);
    }

    fn front(&self, frames: &[HWND]) -> Front<HWND, HWND> {
        let front = unsafe { GetForegroundWindow() };
        if frames.contains(&front) {
            return Front::Frame(front);
        }
        if front.is_null() || needs_restore(front) {
            return Front::Nothing;
        }
        Front::Window {
            window: front,
            owner: unsafe { GetAncestor(front, GA_ROOTOWNER) },
        }
    }

    fn is_groupable(&self, window: &HWND) -> bool {
        is_groupable(*window)
    }

    fn identity(&self, window: &HWND) -> Option<Identity> {
        window_identity(*window)
    }

    fn ungrouped(
        &self,
        wanted: impl Fn(&Identity) -> bool,
    ) -> Result<Vec<(HWND, Identity)>, String> {
        ungrouped(wanted)
    }

    fn window(&self, managed: &ManagedWindow) -> HWND {
        managed.handle
    }

    fn is_minimized(&self, managed: &ManagedWindow) -> bool {
        unsafe { IsIconic(managed.handle) != 0 }
    }

    fn minimize(&self, managed: &ManagedWindow) {
        unsafe {
            ShowWindow(managed.handle, SW_SHOWMINNOACTIVE);
        }
    }

    fn hide(&self, frame: HWND) {
        unsafe {
            ShowWindow(frame, SW_HIDE);
        }
    }

    fn raise(&self, frame: HWND) -> Result<(), String> {
        focus::restack(frame, HWND_TOP)
    }

    fn bounds(&self, frame: HWND) -> Option<FrameBounds> {
        normal_bounds(frame)
    }

    fn move_under(&self, frame: HWND, point: ScreenPoint) -> Result<(), String> {
        if unsafe { IsZoomed(frame) } != 0 {
            unsafe { ShowWindow(frame, SW_RESTORE) };
        }
        move_under(frame, point)
    }
}
