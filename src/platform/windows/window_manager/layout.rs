use super::{focus, needs_restore};
use crate::{
    app::Frame,
    platform::windows::{
        frame_window::content_rect_physical,
        win32::{check, last_error},
    },
};
use muxkat_shared::ui::{geometry::Rect, layout::first_frame_bounds};
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

pub fn area(h: HWND) -> Result<RECT, String> {
    unsafe {
        let mut p = POINT::default();
        check(ClientToScreen(h, &mut p))?;
        let mut r = content_rect_physical(h);
        OffsetRect(&mut r, p.x, p.y);
        Ok(r)
    }
}

pub fn center(h: HWND) -> Result<(), String> {
    unsafe {
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        check(GetMonitorInfoW(monitor, &mut m))?;
        let r = m.rcWork;
        // Entering a monitor with another DPI resizes the window, so arrive before setting the size.
        SetWindowPos(
            h,
            null_mut(),
            r.left,
            r.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let bounds = first_frame_bounds(Rect::from_ltrb(
            r.left as f32,
            r.top as f32,
            r.right as f32,
            r.bottom as f32,
        ));
        check(SetWindowPos(
            h,
            null_mut(),
            bounds.x as i32,
            bounds.y as i32,
            bounds.width as i32,
            bounds.height as i32,
            SWP_NOZORDER | SWP_NOACTIVATE,
        ))
    }
}

pub fn sync(h: HWND, frame: &Frame) -> Result<(), String> {
    unsafe {
        if needs_restore(h) {
            return Ok(());
        }
        let area = area(h)?;
        if area.right <= area.left || area.bottom <= area.top {
            return Ok(());
        }
        if frame
            .visibility
            .take_minimize_request(|| frame.has_minimized_member())
        {
            ShowWindow(h, SW_MINIMIZE);
            return Ok(());
        }
        let positions = frame
            .live_windows()
            .map(|t| t.restore_and_measure(area))
            .collect::<Result<Vec<_>, _>>()?;
        if positions.is_empty() {
            return Ok(());
        }
        let mut group = BeginDeferWindowPos(positions.len() as _);
        if group.is_null() {
            return Err(last_error());
        }
        // Deferred positions take effect only at EndDeferWindowPos. Keep transitions off until then.
        for placement in &positions {
            let r = placement.bounds;
            // When overlapping windows grow in one batch, Windows keeps their old pixels and never
            // asks the front one to paint the new area. Discarding the pixels forces a repaint.
            let repaint = if placement.moves { SWP_NOCOPYBITS } else { 0 };
            group = DeferWindowPos(
                group,
                placement.window.handle,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | repaint,
            );
            if group.is_null() {
                return Err(last_error());
            }
        }
        check(EndDeferWindowPos(group))?;
        focus::sync_stack(h, frame)
    }
}
