// Added for Muxkat: the vsync thread sleeps while no window needs a frame.

use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context, Result};
use gpui_util::ResultExt;
use windows::Win32::{
    Foundation::{HANDLE, HWND, WAIT_FAILED},
    System::Threading::{CreateEventW, GetCurrentProcessId, INFINITE, SetEvent},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        WindowsAndMessaging::{
            DispatchMessageW, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_HIDE, EVENT_OBJECT_SHOW,
            EVENT_OBJECT_UNCLOAKED, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
            PM_REMOVE, PeekMessageW, QS_ALLINPUT, WINEVENT_OUTOFCONTEXT,
        },
    },
};

/// Wakes the vsync thread from [`VSyncWaker::wait`]. A wake that arrives while the thread is
/// running makes its next wait return at once, so none is lost.
pub(crate) struct VSyncWaker {
    event: OwnedHandle,
}

impl VSyncWaker {
    pub(crate) fn new() -> Result<Self> {
        let event = unsafe { CreateEventW(None, false, false, None) }
            .context("creating the vsync thread's wake event")?;
        Ok(Self {
            event: unsafe { OwnedHandle::from_raw_handle(event.0) },
        })
    }

    pub(crate) fn wake(&self) {
        unsafe { SetEvent(self.handle()) }.log_err();
    }

    /// A second handle to the event, for a source that signals it directly.
    pub(crate) fn event(&self) -> Result<OwnedHandle> {
        self.event
            .try_clone()
            .context("duplicating the vsync thread's wake event")
    }

    /// Sleeps until a wake or a window event from [`watch_presentability`].
    pub(crate) fn wait(&self) {
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(&[self.handle()]),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        assert_ne!(result, WAIT_FAILED, "waiting for a frame request failed");
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.event.as_raw_handle())
    }
}

/// Makes [`VSyncWaker::wait`] return on this thread when a window of this process is shown, hidden,
/// cloaked or uncloaked. Windows removes the hooks when the thread ends.
pub(crate) fn watch_presentability() {
    // Windows sends a window no message when it is cloaked, e.g. by switching virtual desktops, and
    // sends `WM_SHOWWINDOW` before the window is visible.
    for (first, last) in [
        (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ] {
        let hook = unsafe {
            SetWinEventHook(
                first,
                last,
                None,
                Some(ignore_event),
                GetCurrentProcessId(),
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            log::error!("failed to watch for windows being shown or cloaked");
        }
    }
}

/// The event only has to end the wait, because the vsync thread checks every window afterwards.
unsafe extern "system" fn ignore_event(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
}

/// Whether a window needs a frame. A request stays until the window draws, because a minimized or
/// hidden window can't draw yet, and GPUI doesn't repeat a request for a window that is still dirty.
pub(crate) struct FrameDemand {
    requested: AtomicBool,
    waker: Arc<VSyncWaker>,
}

impl FrameDemand {
    pub(crate) fn new(waker: Arc<VSyncWaker>) -> Self {
        Self {
            requested: AtomicBool::new(false),
            waker,
        }
    }

    pub(crate) fn request(&self) {
        self.requested.store(true, Ordering::Release);
        self.waker.wake();
    }

    /// Marks the request as served. Call this before drawing, so that a request made by the draw
    /// itself is kept.
    pub(crate) fn begin_frame(&self) {
        self.requested.store(false, Ordering::Release);
    }

    pub(crate) fn is_requested(&self) -> bool {
        self.requested.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::is_window_presentable;
    use std::{sync::mpsc, time::Duration};
    use windows::{
        Win32::{
            Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, SW_SHOWNA, ShowWindow, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
        core::{BOOL, w},
    };

    #[test]
    fn a_request_made_before_the_wait_ends_it() {
        let waker = Arc::new(VSyncWaker::new().unwrap());
        let demand = FrameDemand::new(waker.clone());
        demand.request();
        let (done, waited) = mpsc::channel();
        std::thread::spawn(move || {
            waker.wait();
            done.send(()).unwrap();
            waker.wait();
            done.send(()).unwrap();
        });
        waited.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            waited.recv_timeout(Duration::from_millis(100)).is_err(),
            "one request ends one wait"
        );
        demand.request();
        waited.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn a_request_made_while_drawing_is_kept() {
        let demand = FrameDemand::new(Arc::new(VSyncWaker::new().unwrap()));
        demand.request();
        demand.begin_frame();
        assert!(!demand.is_requested());
        demand.request();
        assert!(demand.is_requested());
    }

    #[test]
    fn showing_and_cloaking_a_window_ends_the_wait() {
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let cloak = |cloaked: bool| {
            let cloaked = BOOL::from(cloaked);
            unsafe {
                DwmSetWindowAttribute(
                    window,
                    DWMWA_CLOAK,
                    (&raw const cloaked).cast(),
                    size_of::<BOOL>() as u32,
                )
            }
            .unwrap();
        };
        let raw_window = window.0 as isize;
        let (watching, ready) = mpsc::channel();
        let (sender, changes) = mpsc::channel();
        std::thread::spawn(move || {
            let window = HWND(raw_window as _);
            let waker = VSyncWaker::new().unwrap();
            watch_presentability();
            let mut last = is_window_presentable(window);
            watching.send(()).unwrap();
            loop {
                waker.wait();
                let presentable = is_window_presentable(window);
                if presentable != last && sender.send(presentable).is_err() {
                    break;
                }
                last = presentable;
            }
        });
        let next = || changes.recv_timeout(Duration::from_secs(5));
        ready.recv().unwrap();
        let _ = unsafe { ShowWindow(window, SW_SHOWNA) };
        assert_eq!(next(), Ok(true), "shown");
        cloak(true);
        assert_eq!(next(), Ok(false), "cloaked");
        cloak(false);
        assert_eq!(next(), Ok(true), "uncloaked");
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
