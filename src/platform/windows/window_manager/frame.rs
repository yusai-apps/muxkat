use crate::{
    app::Frame,
    platform::windows::{
        metrics::{client_size_logical, window_scale},
        win32::{check, last_error},
    },
};
use muxkat_shared::{
    core::settings::FrameBounds,
    ui::layout::{WindowControls, first_tab_grip},
    window_manager::{Opening, ScreenPoint},
};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect},
    UI::WindowsAndMessaging::*,
};

pub fn normal_bounds(hwnd: HWND) -> Option<FrameBounds> {
    let placement = placement(hwnd)?;
    let r = placement.rcNormalPosition;
    let maximized = placement.showCmd == SW_SHOWMAXIMIZED as u32
        || placement.flags & WPF_RESTORETOMAXIMIZED != 0;
    Some(FrameBounds {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
        maximized,
    })
}

/// Positions a frame before it is shown. Returns the command that shows it.
pub fn place(hwnd: HWND, frame: &Frame) -> Result<SHOW_WINDOW_CMD, String> {
    match frame.opening {
        Opening::Saved(bounds) if on_a_monitor(bounds) => {
            let mut placement = placement(hwnd).ok_or_else(last_error)?;
            placement.rcNormalPosition = RECT {
                left: bounds.left,
                top: bounds.top,
                right: bounds.right,
                bottom: bounds.bottom,
            };
            placement.showCmd = SW_HIDE as u32;
            check(unsafe { SetWindowPlacement(hwnd, &placement) })?;
            Ok(if bounds.maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOW
            })
        }
        Opening::Centered | Opening::Saved(_) => super::layout::center(hwnd).map(|()| SW_SHOW),
        Opening::Under {
            point,
            width,
            height,
        } => {
            move_under(hwnd, point)?;
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            check(unsafe { SetWindowPos(hwnd, null_mut(), 0, 0, width, height, flags) })?;
            Ok(SW_SHOW)
        }
    }
}

fn placement(hwnd: HWND) -> Option<WINDOWPLACEMENT> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as _,
        ..Default::default()
    };
    (unsafe { GetWindowPlacement(hwnd, &mut placement) } != 0).then_some(placement)
}

fn on_a_monitor(bounds: FrameBounds) -> bool {
    let title_bar = RECT {
        left: bounds.left,
        top: bounds.top,
        right: bounds.right,
        bottom: bounds.top + 1,
    };
    !unsafe { MonitorFromRect(&title_bar, MONITOR_DEFAULTTONULL) }.is_null()
}

pub fn move_under(hwnd: HWND, point: ScreenPoint) -> Result<(), String> {
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // Entering a monitor with another DPI changes the scale the offset has to use.
    for _ in 0..2 {
        let scale = window_scale(hwnd);
        let grip = first_tab_grip(client_size_logical(hwnd), WindowControls::Drawn);
        let x = point.x - scale.to_physical_i32(grip.x);
        let y = point.y - scale.to_physical_i32(grip.y);
        check(unsafe { SetWindowPos(hwnd, null_mut(), x, y, 0, 0, flags) })?;
    }
    Ok(())
}
