use super::{
    app::TRAY_CALLBACK,
    metrics::{SMALL_ICON, load_resource_icon},
    win32::wide,
};
use muxkat_shared::core::branding;
use std::cell::RefCell;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Shell::*, WindowsAndMessaging::SM_CXSMICON},
};

struct Icon(NOTIFYICONDATAW);

thread_local! {
    static ICON: RefCell<Option<Icon>> = const { RefCell::new(None) };
}

/// Adds the icon again if it is already there, because Explorer forgets it when it restarts.
pub fn install(controller: HWND) -> Result<(), String> {
    let icon = load_resource_icon(SMALL_ICON, SM_CXSMICON)?;
    // Dropping the previous icon removes whatever has its ID, so that has to happen first.
    remove();
    let mut tray = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as _,
        hWnd: controller,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        hIcon: icon,
        uCallbackMessage: TRAY_CALLBACK,
        ..Default::default()
    };
    let tip = wide(&format!(
        "{} \u{2014} click to show or hide, right-click for menu",
        branding::APP_NAME
    ));
    let len = tip.len().min(tray.szTip.len());
    tray.szTip[..len].copy_from_slice(&tip[..len]);
    // Fails while Explorer is starting. It sends TaskbarCreated once it is ready, which installs
    // the icon again.
    if unsafe { Shell_NotifyIconW(NIM_ADD, &tray) } != 0 {
        ICON.set(Some(Icon(tray)));
    }
    Ok(())
}

pub fn remove() {
    ICON.take();
}

impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.0);
        }
    }
}
