use super::{
    catalog::Apartment,
    dialogs, menus, tray,
    win32::{check, last_error},
    window_manager::{Hooks, taskbar},
};
use crate::app::events::{self, Event};
use muxkat_shared::core::branding;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

/// The class of the controller. Every version uses this name, because `app_running` finds
/// another instance by it.
const CONTROLLER_CLASS: *const u16 = w!("Muxkat");

pub const TRAY_CALLBACK: u32 = WM_APP + 1;
const WAKE: u32 = WM_APP + 2;
pub const CATALOG_CHANGED: u32 = WM_APP + 3;

thread_local! {
    pub static CONTROLLER: Cell<HWND> = const { Cell::new(null_mut()) };
    static HOOKS: RefCell<Option<Hooks>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

fn app_running() -> bool {
    unsafe { !FindWindowW(CONTROLLER_CLASS, null()).is_null() }
}

pub fn prepare() -> Result<Apartment, String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if app_running() {
        return Err(format!(
            "{} is already running. Check the system tray.",
            branding::APP_NAME
        ));
    }
    let apartment = Apartment::enter()?;
    create_controller()?;
    taskbar::separate_leftovers();
    Ok(apartment)
}

fn create_controller() -> Result<(), String> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CONTROLLER_CLASS,
            lpfnWndProc: Some(controller_proc),
            ..Default::default()
        };
        check(RegisterClassW(&class).into())?;
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let controller = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CONTROLLER_CLASS,
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if controller.is_null() {
            return Err(last_error());
        }
        CONTROLLER.set(controller);
    }
    Ok(())
}

pub fn app_data() -> Result<PathBuf, String> {
    let folder = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set.")?;
    Ok(folder.into())
}

pub fn start() -> Result<(), String> {
    HOOKS.set(Some(Hooks::install()?));
    tray::install(CONTROLLER.get())
}

pub fn stop_listening() {
    HOOKS.take();
}

pub fn stop() {
    tray::remove();
}

pub fn apps_outlive_exit() -> bool {
    // Windows ends Muxkat with the same message to update it as when the user signs out, but only
    // signing out closes the other apps too.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) == 0 }
}

pub fn wake() {
    unsafe {
        PostMessageW(CONTROLLER.get(), WAKE, 0, 0);
    }
}

pub fn catalog_notifier() -> impl Fn() + Send + 'static {
    // A window handle is a raw pointer, so it crosses to the thread as an integer.
    let controller = CONTROLLER.get() as usize;
    move || unsafe {
        PostMessageW(controller as HWND, CATALOG_CHANGED, 0, 0);
    }
}

fn open_tray_menu(controller: HWND) {
    // A notification-area menu needs a foreground owner to dismiss on an outside click.
    unsafe {
        SetForegroundWindow(controller);
    }
    let quit = format!("E&xit {}", branding::APP_NAME);
    let chosen = menus::choose_at_pointer(controller, &crate::app::status_menu(&quit));
    // The shell needs a queued message after dismissal so the next menu stays open.
    unsafe {
        PostMessageW(controller, WM_NULL, 0, 0);
    }
    match chosen {
        Ok(Some(event)) => events::post(event),
        Ok(None) => {}
        Err(error) => dialogs::alert(None, &error),
    }
}

pub unsafe extern "system" fn controller_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WAKE => events::deliver(),
        CATALOG_CHANGED => events::receive(Event::CatalogChanged),
        WM_HOTKEY => events::receive(Event::Shortcut(w)),
        TRAY_CALLBACK if l as u32 == WM_LBUTTONUP => events::post(Event::ToggleVisibility),
        TRAY_CALLBACK if matches!(l as u32, WM_RBUTTONUP | WM_CONTEXTMENU) => open_tray_menu(h),
        TRAY_CALLBACK => {}
        // Explorer restarted and lost the icon.
        _ if msg == TASKBAR_CREATED.get() && msg != 0 => {
            if let Err(error) = tray::install(h) {
                dialogs::alert(None, &error);
            }
        }
        _ => return unsafe { DefWindowProcW(h, msg, w, l) },
    }
    0
}
