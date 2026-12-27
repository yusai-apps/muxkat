//! What following the mouse takes on Windows.
use super::{
    metrics::{color_to_colorref, window_scale},
    win32::wide,
};
use muxkat_shared::{
    ui::{geometry::Point, theme::Palette},
    window_manager::ScreenPoint,
};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

thread_local! {
    static LABEL: RefCell<Option<(Vec<u16>, Palette)>> = const { RefCell::new(None) };
}

pub fn pointer() -> ScreenPoint {
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point);
    }
    ScreenPoint {
        x: point.x,
        y: point.y,
    }
}

/// How far the mouse has to move before a press becomes a drag.
pub fn threshold() -> ScreenPoint {
    unsafe {
        ScreenPoint {
            x: GetSystemMetrics(SM_CXDRAG),
            y: GetSystemMetrics(SM_CYDRAG),
        }
    }
}

fn pressed(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

pub fn is_button_down() -> bool {
    // The key state follows the physical button, not the one Windows treats as primary.
    pressed(if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    })
}

pub fn is_escape_down() -> bool {
    pressed(VK_ESCAPE)
}

/// Lets every frame handle its messages, so both title bars redraw during the drag. Returns whether
/// the app keeps running.
pub fn handle_events() -> bool {
    unsafe {
        MsgWaitForMultipleObjectsEx(0, null(), 10, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                PostQuitMessage(msg.wParam as i32);
                return false;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

/// The window under a point of the screen, and that point inside it.
pub fn window_at(at: ScreenPoint) -> Option<(HWND, Point)> {
    let mut point = POINT { x: at.x, y: at.y };
    let window = unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) };
    if window.is_null() {
        return None;
    }
    unsafe {
        ScreenToClient(window, &mut point);
    }
    let point = window_scale(window).from_physical_point(point.x, point.y);
    Some((window, point))
}

/// The group's name next to the pointer. Apps cover the frame, so the frame can't draw it.
pub struct Label {
    window: HWND,
    offset: i32,
}

impl Label {
    pub fn show(frame: HWND, name: &str, palette: Palette) -> Self {
        let scale = window_scale(frame);
        let (width, height) = (scale.to_physical_i32(160.0), scale.to_physical_i32(32.0));
        LABEL.set(Some((wide(name), palette)));
        let class_name = w!("Muxkat group label");
        let window = unsafe {
            let instance = GetModuleHandleW(null());
            // Registering again fails harmlessly.
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: class_name,
                lpfnWndProc: Some(label_proc),
                ..Default::default()
            });
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                class_name,
                null(),
                WS_POPUP,
                0,
                0,
                width,
                height,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            SetLayeredWindowAttributes(window, 0, 230, LWA_ALPHA);
            let radius = scale.to_physical_i32(16.0);
            SetWindowRgn(
                window,
                CreateRoundRectRgn(0, 0, width + 1, height + 1, radius, radius),
                0,
            );
            window
        };
        Self {
            window,
            offset: scale.to_physical_i32(14.0),
        }
    }

    pub fn follow(&self, at: ScreenPoint) {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        unsafe {
            SetWindowPos(
                self.window,
                null_mut(),
                at.x + self.offset,
                at.y + self.offset,
                0,
                0,
                flags,
            );
        }
    }
}

impl Drop for Label {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
        }
        LABEL.take();
    }
}

unsafe extern "system" fn label_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg != WM_PAINT {
        return unsafe { DefWindowProcW(h, msg, w, l) };
    }
    LABEL.with_borrow(|label| unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut paint);
        if let Some((name, palette)) = label {
            let mut area = RECT::default();
            GetClientRect(h, &mut area);
            let background = CreateSolidBrush(color_to_colorref(palette.card_hover));
            FillRect(dc, &area, background);
            DeleteObject(background);
            let font = CreateFontW(
                -window_scale(h).to_physical_i32(12.0),
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Segoe UI"),
            );
            let previous = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, color_to_colorref(palette.text));
            InflateRect(&mut area, -window_scale(h).to_physical_i32(12.0), 0);
            DrawTextW(
                dc,
                name.as_ptr(),
                -1,
                &mut area,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(dc, previous);
            DeleteObject(font);
        }
        EndPaint(h, &paint);
    });
    0
}
