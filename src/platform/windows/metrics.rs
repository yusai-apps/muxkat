use super::win32::last_error;
use muxkat_shared::ui::{
    geometry::{Rect, ScaleFactor, Size},
    theme::Color,
};
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            GetClientRect, GetSystemMetrics, HICON, IMAGE_ICON, LR_SHARED, LoadImageW,
            SYSTEM_METRICS_INDEX,
        },
    },
};

/// Resource IDs of the icons, from `assets/muxkat.rc`.
pub const LARGE_ICON: u16 = 1;
pub const SMALL_ICON: u16 = 2;

pub fn color_to_colorref(c: Color) -> u32 {
    (u32::from(c.b) << 16) | (u32::from(c.g) << 8) | u32::from(c.r)
}

pub fn window_dpi(h: HWND) -> u32 {
    let d = unsafe { GetDpiForWindow(h) };
    if d == 0 { 96 } else { d }
}

pub fn window_scale(h: HWND) -> ScaleFactor {
    ScaleFactor::from_dpi(window_dpi(h))
}

pub fn client_rect_physical(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(h, &mut r);
    }
    r
}

pub fn client_size_logical(h: HWND) -> Size {
    let r = client_rect_physical(h);
    let scale = window_scale(h);
    Size::new(
        scale.from_physical_i32((r.right - r.left).max(0)),
        scale.from_physical_i32((r.bottom - r.top).max(0)),
    )
}

pub fn rect_to_win32(rect: Rect, scale: ScaleFactor) -> RECT {
    let (left, top, right, bottom) = scale.to_physical_ltrb(rect);
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

pub fn load_resource_icon(resource: u16, metric: SYSTEM_METRICS_INDEX) -> Result<HICON, String> {
    unsafe {
        let size = GetSystemMetrics(metric);
        let icon = LoadImageW(
            GetModuleHandleW(null()),
            resource as usize as _,
            IMAGE_ICON,
            size,
            size,
            LR_SHARED,
        );
        if icon.is_null() {
            return Err(last_error());
        }
        Ok(icon)
    }
}
