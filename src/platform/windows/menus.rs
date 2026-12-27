use super::win32::{check, last_error, wide};
use muxkat_shared::core::menu::MenuItem;
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::*,
};

struct Menu(HMENU);

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}

/// Shows a menu at the pointer. Returns the chosen action, or `None` if the user dismissed it.
pub fn show<A: Clone>(owner: HWND, items: &[MenuItem<A>]) -> Result<Option<A>, String> {
    let menu = Menu(unsafe { CreatePopupMenu() });
    if menu.0.is_null() {
        return Err(last_error());
    }
    for (i, item) in items.iter().enumerate() {
        if item.starts_group {
            check(unsafe { AppendMenuW(menu.0, MF_SEPARATOR, 0, null()) })?;
        }
        let state = if item.enabled { 0 } else { MF_GRAYED };
        let label = wide(item.label);
        check(unsafe { AppendMenuW(menu.0, MF_STRING | state, i + 1, label.as_ptr()) })?;
    }
    let mut at = POINT::default();
    let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
    let chosen = unsafe {
        check(GetCursorPos(&mut at))?;
        TrackPopupMenu(menu.0, flags, at.x, at.y, 0, owner, null())
    };
    let index = usize::try_from(chosen)
        .ok()
        .and_then(|id| id.checked_sub(1));
    Ok(index
        .and_then(|i| items.get(i))
        .map(|item| item.action.clone()))
}
