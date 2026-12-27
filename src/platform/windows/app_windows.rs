//! The windows of other apps.
use super::{win32::check, window_manager::managed_window::tag};
use muxkat_shared::core::app::Identity;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
    Storage::Packaging::Appx::GetApplicationUserModelId,
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};

pub fn window_identity(h: HWND) -> Option<Identity> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = vec![0; 32768];
        let mut len = buf.len() as u32;
        let path = (QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0)
            .then(|| String::from_utf16_lossy(&buf[..len as usize]));
        len = buf.len() as u32;
        let id = (GetApplicationUserModelId(process, &mut len, buf.as_mut_ptr()) == 0 && len > 1)
            .then(|| String::from_utf16_lossy(&buf[..len as usize - 1]));
        CloseHandle(process);
        (path.is_some() || id.is_some()).then_some(Identity { id, path })
    }
}

pub fn window_title(h: &HWND) -> String {
    let mut buf = [0; 512];
    // Windows keeps the titles of other processes' windows, so a frozen app can't block this.
    let n = unsafe { GetWindowTextW(*h, buf.as_mut_ptr(), buf.len() as _) };
    String::from_utf16_lossy(&buf[..n as usize])
}

/// Whether the window is one the user would switch to and no group has it yet.
pub fn is_groupable(h: HWND) -> bool {
    unsafe {
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, (&raw mut cloaked).cast(), 4);
        cloaked == 0
            && IsWindowVisible(h) != 0
            && GetWindow(h, GW_OWNER).is_null()
            && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
            && GetWindowTextLengthW(h) > 0
            && h != GetShellWindow()
            && GetPropW(h, tag()).is_null()
    }
}

fn is_own(window: HWND) -> bool {
    let mut process = 0;
    unsafe {
        GetWindowThreadProcessId(window, &mut process);
    }
    process == std::process::id()
}

/// Windows of other apps that no group has yet.
pub fn ungrouped(wanted: impl Fn(&Identity) -> bool) -> Result<Vec<(HWND, Identity)>, String> {
    unsafe extern "system" fn collect(h: HWND, found: LPARAM) -> i32 {
        if is_groupable(h) && !is_own(h) {
            unsafe { (*(found as *mut Vec<HWND>)).push(h) }
        }
        1
    }
    let mut found: Vec<HWND> = Vec::new();
    check(unsafe { EnumWindows(Some(collect), &raw mut found as LPARAM) })?;
    let found = found.into_iter();
    Ok(found
        .filter_map(|w| Some((w, window_identity(w)?)))
        .filter(|(_, id)| wanted(id))
        .collect())
}
