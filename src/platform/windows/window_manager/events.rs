use super::dragging;
use crate::{
    app::{
        controller,
        events::{Event, post},
        manager,
    },
    platform::windows::{app_windows::window_title, win32::last_error},
};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::*,
    },
};

pub struct Hooks {
    _foreground: Hook,
    _visibility: Hook,
    _title: Hook,
    _minimize_restore: Hook,
    _move_size: Hook,
}

struct Hook(HWINEVENTHOOK);

impl Hook {
    fn listen(first: u32, last: u32) -> Result<Self, String> {
        let hook = unsafe {
            SetWinEventHook(
                first,
                last,
                null_mut(),
                Some(window_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_null() {
            return Err(last_error());
        }
        Ok(Self(hook))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            UnhookWinEvent(self.0);
        }
    }
}

impl Hooks {
    pub fn install() -> Result<Self, String> {
        Ok(Self {
            // Close-to-tray Electron apps emit EVENT_OBJECT_HIDE instead of EVENT_OBJECT_DESTROY.
            _visibility: Hook::listen(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE)?,
            _title: Hook::listen(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE)?,
            _foreground: Hook::listen(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND)?,
            _minimize_restore: Hook::listen(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND)?,
            _move_size: Hook::listen(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND)?,
        })
    }
}

unsafe extern "system" fn window_event(
    _: HWINEVENTHOOK,
    event: u32,
    app: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if app.is_null() || object != 0 || child != 0 {
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        post(Event::FocusChanged);
    }
    let (assigned, watch_reopen, known) = manager::read(|manager| {
        (
            manager.has_live_member(&app),
            manager.awaits_window(),
            manager.has_member(&app) || manager.is_unmanaged(&app),
        )
    });
    if event == EVENT_OBJECT_NAMECHANGE && known {
        controller::window_renamed(&app, &window_title(&app));
    }
    if matches!(event, EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE) && known {
        post(Event::AppWindowGone);
    }
    if watch_reopen
        && matches!(
            event,
            EVENT_OBJECT_SHOW | EVENT_OBJECT_NAMECHANGE | EVENT_SYSTEM_FOREGROUND
        )
    {
        post(Event::AppWindowShown(app));
    }
    if !assigned || event >= EVENT_OBJECT_CREATE {
        return;
    }
    match event {
        EVENT_SYSTEM_MOVESIZESTART => {
            // Out-of-process events can arrive late. Never cancel a subsequent menu or capture.
            if dragging(app) {
                unsafe {
                    PostMessageW(app, WM_CANCELMODE, 0, 0);
                }
            }
        }
        EVENT_SYSTEM_MOVESIZEEND | EVENT_SYSTEM_MINIMIZESTART => {
            // Windows announces minimization before it completes. Check live state in the main loop.
            post(Event::AppWindowMoved(app));
        }
        EVENT_SYSTEM_MINIMIZEEND => post(Event::FocusChanged),
        _ => {}
    }
}
