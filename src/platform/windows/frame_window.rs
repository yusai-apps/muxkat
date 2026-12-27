//! The Win32 side of a frame. GPUI creates the window, and this adds the rules GPUI doesn't know.
use super::{
    metrics::{
        LARGE_ICON, SMALL_ICON, client_size_logical, load_resource_icon, rect_to_win32,
        window_scale,
    },
    theme,
    win32::{check, wide},
    window_manager::{focus, frame::place, layout},
};
use crate::app::{
    Frame,
    events::{self, Event},
    frames, manager,
};
use gpui::{Window, WindowOptions};
use muxkat_shared::ui::{geometry::Size, layout::WindowControls, views::shell::ChromeHit};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::ScreenToClient,
    UI::{
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const SUBCLASS_ID: usize = 1;

pub const CONTROLS: WindowControls = WindowControls::Drawn;

pub fn options() -> WindowOptions {
    WindowOptions::default()
}

pub fn handle(window: &mut Window, _: &mut gpui::App) -> Result<HWND, String> {
    let raw = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    match raw.as_raw() {
        RawWindowHandle::Win32(raw) => Ok(raw.hwnd.get() as HWND),
        _ => Err("GPUI did not open a Win32 window.".to_string()),
    }
}

pub fn adopt(h: HWND) -> Result<(), String> {
    unsafe {
        check(SetWindowSubclass(h, Some(frame_subclass), SUBCLASS_ID, 0))?;
        let icons = [
            (ICON_BIG, LARGE_ICON, SM_CXICON),
            (ICON_SMALL, SMALL_ICON, SM_CXSMICON),
        ];
        for (kind, resource, metric) in icons {
            let icon = load_resource_icon(resource, metric)?;
            SendMessageW(h, WM_SETICON, kind as _, icon as _);
        }
    }
    Ok(())
}

pub fn show_first(h: HWND, frame: &Frame) -> Result<(), String> {
    let command = place(h, frame)?;
    unsafe {
        ShowWindow(h, command);
    }
    Ok(())
}

/// Lets GPUI close a window that no longer belongs to a frame.
pub fn close(h: HWND) {
    hide(h);
    unsafe {
        RemoveWindowSubclass(h, Some(frame_subclass), SUBCLASS_ID);
        PostMessageW(h, WM_CLOSE, 0, 0);
    }
}

pub fn hide(h: HWND) {
    unsafe {
        ShowWindow(h, SW_HIDE);
    }
}

pub fn focus(h: HWND) {
    unsafe {
        SetForegroundWindow(h);
    }
}

pub fn minimize(h: HWND) {
    unsafe {
        ShowWindow(h, SW_MINIMIZE);
    }
}

pub fn is_maximized(h: HWND) -> bool {
    unsafe { IsZoomed(h) != 0 }
}

pub fn toggle_maximized(h: HWND) {
    let command = if is_maximized(h) {
        SW_RESTORE
    } else {
        SW_MAXIMIZE
    };
    unsafe {
        ShowWindow(h, command);
    }
}

pub fn set_title(h: HWND, title: &str) {
    unsafe {
        SetWindowTextW(h, wide(title).as_ptr());
    }
}

pub fn size(h: HWND) -> Size {
    client_size_logical(h)
}

pub fn lay_out(h: HWND, frame: &Frame) -> Result<(), String> {
    layout::sync(h, frame)
}

pub fn content_rect_physical(h: HWND) -> RECT {
    rect_to_win32(frames::layout(h).content, window_scale(h))
}

fn hit_test(h: HWND, screen: LPARAM) -> LRESULT {
    let mut point = POINT {
        x: screen as i16 as i32,
        y: (screen >> 16) as i16 as i32,
    };
    unsafe {
        ScreenToClient(h, &mut point);
    }
    let point = window_scale(h).from_physical_point(point.x, point.y);
    (match frames::hit_test(h, point) {
        ChromeHit::TopLeft => HTTOPLEFT,
        ChromeHit::TopRight => HTTOPRIGHT,
        ChromeHit::Top => HTTOP,
        ChromeHit::Caption => HTCAPTION,
        ChromeHit::Client => HTCLIENT,
    }) as LRESULT
}

/// Whether a `WM_SETTINGCHANGE` is about the named setting.
///
/// # Safety
/// `l` is the parameter of a `WM_SETTINGCHANGE` that is being handled.
unsafe fn names_setting(l: LPARAM, name: &str) -> bool {
    let changed = windows::core::PCWSTR(l as *const u16);
    !changed.is_null() && unsafe { changed.as_wide() } == name.encode_utf16().collect::<Vec<_>>()
}

fn shows_app(h: HWND) -> bool {
    manager::read(|manager| {
        manager
            .frame(h)
            .is_some_and(|w| w.live_selected().is_some())
    })
}

/// `next` is GPUI's own window procedure.
///
/// # Safety
/// The arguments are those of a message that Windows is sending to `h`.
pub unsafe fn frame_proc(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    next: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let hit = DefWindowProcW(h, msg, w, l);
                if hit != HTCLIENT as LRESULT {
                    return hit;
                }
                return hit_test(h, l);
            }
            WM_MOUSEACTIVATE => {
                let hit = l as u16 as u32;
                if shows_app(h)
                    && matches!(
                        (hit, (l >> 16) as u32),
                        (HTCLIENT | HTCAPTION, WM_LBUTTONDOWN) | (HTCLIENT, WM_RBUTTONDOWN)
                    )
                {
                    // Activating the frame covers the app and flashes the frame's shadow.
                    return MA_NOACTIVATE as LRESULT;
                }
                return next(h, msg, w, l);
            }
            WM_NCLBUTTONDOWN if w == HTCAPTION as usize && shows_app(h) => {
                // Windows activates the frame on caption down even with MA_NOACTIVATE.
                // Only a real drag needs the native move loop.
                let start = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                if DragDetect(h, start) != 0 {
                    return DefWindowProcW(h, msg, w, l);
                }
                events::post(Event::FrameClicked(h));
            }
            WM_WINDOWPOSCHANGING => {
                // Windows raises a window it activates. Correcting the order afterwards
                // would let the frame cover the app for a moment.
                let position = &mut *(l as *mut WINDOWPOS);
                let result = manager::read(|manager| manager.frame(h).cloned())
                    .map_or(Ok(()), |frame| {
                        focus::activate_behind_selected(&frame, position)
                    });
                if let Err(error) = result {
                    frames::report_layout_error(error);
                }
                return next(h, msg, w, l);
            }
            WM_CLOSE => events::post(Event::CloseFrame(h)),
            WM_SIZE if w == SIZE_MINIMIZED as usize => {
                if let Some(frame) = manager::read(|manager| manager.frame(h).cloned()) {
                    frame.minimize_apps();
                }
                return next(h, msg, w, l);
            }
            WM_SIZE | WM_MOVE | WM_DISPLAYCHANGE => {
                frames::relayout(h);
                return next(h, msg, w, l);
            }
            WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => return next(h, msg, w, l),
            WM_ACTIVATE => {
                let result = next(h, msg, w, l);
                // Stacking settles after activation.
                events::post(Event::FocusChanged);
                return result;
            }
            WM_SETTINGCHANGE if names_setting(l, "ImmersiveColorSet") => {
                let result = next(h, msg, w, l);
                let mode = manager::read(|manager| manager.settings().map(|s| s.theme));
                theme::apply(h, mode.unwrap_or_default());
                return result;
            }
            WM_EXITSIZEMOVE => {
                let result = next(h, msg, w, l);
                events::deliver_held();
                return result;
            }
            _ => return next(h, msg, w, l),
        }
        0
    }
}

unsafe extern "system" fn frame_subclass(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe { frame_proc(h, msg, w, l, DefSubclassProc) }
}
