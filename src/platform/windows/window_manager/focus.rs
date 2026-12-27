use super::ManagedWindow;
use crate::{app::Frame, platform::windows::win32::check};
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

impl ManagedWindow {
    pub fn activate(self, frame_hwnd: HWND, area: RECT) -> Result<(), String> {
        let h = self.handle;
        let placement = self.restore_and_measure(area)?;
        let r = placement.bounds;
        unsafe {
            // Omit SWP_SHOWWINDOW: forcing WS_VISIBLE from outside an Electron/Chromium
            // process bypasses BrowserWindow.show(), leaving Aura/compositor hidden and frozen.
            check(SetWindowPos(
                h,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            ))?;
            drop(placement);
            // Foreground activation across threads can finish after SetForegroundWindow returns.
            restack(frame_hwnd, h)?;
            if SetForegroundWindow(h) == 0 && GetForegroundWindow() != h {
                return Err("Windows blocked focus. Click the application to activate it.".into());
            }
        }
        Ok(())
    }
}

/// Changes only the stacking order: puts a window right behind another one or at `HWND_TOP`.
pub fn restack(h: HWND, after: HWND) -> Result<(), String> {
    let flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    check(unsafe { SetWindowPos(h, after, 0, 0, 0, 0, flags) })
}

fn covers(frame: HWND, app: HWND) -> bool {
    let next = |h: &HWND| Some(unsafe { GetWindow(*h, GW_HWNDNEXT) }).filter(|h| !h.is_null());
    std::iter::successors(Some(frame), next).any(|h| h == app)
}

/// When the frame is about to be activated, raises the selected app instead and puts the frame
/// right behind it.
pub fn activate_behind_selected(frame: &Frame, position: &mut WINDOWPOS) -> Result<(), String> {
    if position.flags & (SWP_NOZORDER | SWP_NOACTIVATE) != 0 {
        return Ok(());
    }
    if let Some(app) = frame.live_selected()
        && app.handle != position.hwndInsertAfter
        && unsafe { IsIconic(app.handle) } == 0
    {
        // Not `position.hwndInsertAfter`: Windows can name a window that it hasn't raised yet, and
        // following it would put the app behind the frame until the activation completes.
        restack(app.handle, HWND_TOP)?;
        position.hwndInsertAfter = app.handle;
    }
    Ok(())
}

pub fn sync_stack(h: HWND, frame: &Frame) -> Result<(), String> {
    let Some(app) = frame.live_selected().map(|t| t.handle) else {
        return Ok(());
    };
    let (foreground, in_front) = unsafe { (GetForegroundWindow(), GetWindow(h, GW_HWNDPREV)) };
    if foreground == h || foreground == app {
        if in_front != app {
            if foreground == h {
                restack(app, HWND_TOP)?;
            }
            restack(h, app)?;
        }
    } else if covers(h, app) {
        // The group in front of this app left while another window was in use.
        restack(app, in_front)?;
    }
    Ok(())
}
