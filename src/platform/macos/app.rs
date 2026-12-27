//! Muxkat's part that belongs to no frame: wake-ups, notifications from macOS, the menu bar and a
//! regular look at the apps in groups.
use super::{
    ax, catalog,
    desktop::focused_window,
    frame_window, hotkeys, layout,
    managed_window::{self, ManagedWindow, Window},
    menus,
};
use crate::app::{
    Session, WindowManager, controller,
    events::{self, Event},
    frames, manager, status_menu,
};
use muxkat_shared::core::app::Identity;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_core_foundation::{
    CFRetained, CFRunLoop, CFRunLoopSource, CFRunLoopSourceContext, kCFRunLoopCommonModes,
};
use objc2_foundation::*;
use std::{
    cell::RefCell,
    ffi::c_void,
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

struct Wake {
    source: CFRetained<CFRunLoopSource>,
    run_loop: CFRetained<CFRunLoop>,
}

// SAFETY: Core Foundation lets any thread signal a source and wake a run loop.
unsafe impl Send for Wake {}
// SAFETY: See `Send`.
unsafe impl Sync for Wake {}

static WAKE: OnceLock<Wake> = OnceLock::new();
static CATALOG_CHANGED: AtomicBool = AtomicBool::new(false);

/// Stops waking the event loop when it is dropped.
pub struct WakeUps;

impl Drop for WakeUps {
    fn drop(&mut self) {
        if let Some(wake) = WAKE.get() {
            wake.source.invalidate();
        }
    }
}

unsafe extern "C-unwind" fn woken(_: *mut c_void) {
    if CATALOG_CHANGED.swap(false, Ordering::AcqRel) {
        events::receive(Event::CatalogChanged);
    }
    events::deliver();
}

/// GPUI's own queue stands still while a menu or a dialog that was opened from it is up. A run
/// loop source doesn't.
pub fn prepare() -> Result<WakeUps, String> {
    let mut context = CFRunLoopSourceContext {
        version: 0,
        info: std::ptr::null_mut(),
        retain: None,
        release: None,
        copyDescription: None,
        equal: None,
        hash: None,
        schedule: None,
        cancel: None,
        perform: Some(woken),
    };
    // SAFETY: `woken` ignores the context's empty `info`.
    let source = unsafe { CFRunLoopSource::new(None, 0, &mut context) };
    let (Some(source), Some(run_loop)) = (source, CFRunLoop::main()) else {
        return Err("macOS did not provide an event loop.".into());
    };
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    WAKE.get_or_init(|| Wake { source, run_loop });
    Ok(WakeUps)
}

pub fn wake() {
    if let Some(wake) = WAKE.get() {
        wake.source.signal();
        wake.run_loop.wake_up();
    }
}

/// Returns what the discovery thread calls when it has found something.
pub fn catalog_notifier() -> impl Fn() + Send + 'static {
    || {
        CATALOG_CHANGED.store(true, Ordering::Release);
        wake();
    }
}

pub fn app_data() -> Result<PathBuf, String> {
    let home = std::env::home_dir().ok_or("Could not find your home folder.")?;
    Ok(home.join("Library/Application Support"))
}

struct Running {
    observer: Retained<Observer>,
    timer: Retained<NSTimer>,
    status: Retained<NSStatusItem>,
}

/// What the last look found, so that only changes are reported.
#[derive(Default)]
struct Seen {
    focused: Option<Window>,
    /// `None` while no tab waits for a window.
    awaited: Option<Vec<Window>>,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
    static SEEN: RefCell<Seen> = RefCell::default();
    static STATUS_ACTIONS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

/// The frame that a notification is about.
fn frame_of(notification: &NSNotification) -> Option<frame_window::Handle> {
    let window = notification.object()?.downcast::<NSWindow>().ok()?;
    let h = Retained::as_ptr(&window).cast_mut();
    manager::read(|manager| manager.frame(h).is_some()).then_some(h)
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and this type does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MuxkatObserver"]
    struct Observer;

    unsafe impl NSObjectProtocol for Observer {}

    // GPUI may be drawing when macOS calls these, so everything that can reach GPUI is posted.
    impl Observer {
        #[unsafe(method(focusChanged:))]
        fn focus_changed(&self, _: &NSNotification) {
            events::post(Event::FocusChanged);
        }

        #[unsafe(method(frameMoved:))]
        fn frame_moved(&self, notification: &NSNotification) {
            // `move_frame` takes the app along itself.
            if !frame_window::is_moving_frame()
                && let Some(h) = frame_of(notification)
            {
                frames::relayout(h);
            }
        }

        #[unsafe(method(frameResized:))]
        fn frame_resized(&self, notification: &NSNotification) {
            if let Some(h) = frame_of(notification) {
                frames::relayout(h);
            }
        }

        #[unsafe(method(resizeStarted:))]
        fn resize_started(&self, notification: &NSNotification) {
            if frame_of(notification).is_some() {
                frame_window::set_moving_frame(true);
            }
        }

        #[unsafe(method(resizeEnded:))]
        fn resize_ended(&self, notification: &NSNotification) {
            if let Some(h) = frame_of(notification) {
                frame_window::end_moving(h);
            }
        }

        #[unsafe(method(frameMinimized:))]
        fn frame_minimized(&self, notification: &NSNotification) {
            let frame = frame_of(notification);
            let frame = frame.and_then(|h| manager::read(|manager| manager.frame(h).cloned()));
            if let Some(frame) = frame {
                frame.minimize_apps();
            }
        }

        #[unsafe(method(look:))]
        fn look(&self, _: &NSTimer) {
            look_at_apps();
        }

        #[unsafe(method(chooseStatus:))]
        fn choose_status(&self, item: &NSMenuItem) {
            let actions = STATUS_ACTIONS.take();
            if let Some(event) = usize::try_from(item.tag()).ok().and_then(|i| actions.get(i)) {
                events::post(event.clone());
            }
        }

        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _: &NSMenuItem) {
            events::post(Event::OpenSettings);
        }

        #[unsafe(method(hideGroups:))]
        fn hide_groups(&self, _: &NSMenuItem) {
            events::post(Event::ToggleVisibility);
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _: &NSMenuItem) {
            events::post(Event::Quit);
        }
    }

    unsafe impl NSMenuDelegate for Observer {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            let items = status_menu("Quit Muxkat");
            menu.removeAllItems();
            menus::fill(menu, &items, self, sel!(chooseStatus:));
            STATUS_ACTIONS.set(items.into_iter().map(|item| item.action).collect());
        }
    }
);

impl Observer {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }

    fn listen(&self) {
        let center = NSNotificationCenter::defaultCenter();
        let frames: [(Sel, &NSNotificationName); 7] = unsafe {
            [
                (sel!(focusChanged:), NSWindowDidBecomeKeyNotification),
                (sel!(frameMoved:), NSWindowDidMoveNotification),
                (sel!(frameResized:), NSWindowDidResizeNotification),
                (
                    sel!(resizeStarted:),
                    NSWindowWillStartLiveResizeNotification,
                ),
                (sel!(resizeEnded:), NSWindowDidEndLiveResizeNotification),
                (sel!(frameMinimized:), NSWindowDidMiniaturizeNotification),
                (sel!(frameResized:), NSWindowDidDeminiaturizeNotification),
            ]
        };
        // SAFETY: Each selector is a method above that takes the notification, and `stop_listening`
        // removes the observer.
        unsafe {
            for (action, name) in frames {
                center.addObserver_selector_name_object(self, action, Some(name), None);
            }
            // An app can't take the keyboard until it is done unhiding.
            for name in [
                NSWorkspaceDidActivateApplicationNotification,
                NSWorkspaceDidUnhideApplicationNotification,
            ] {
                NSWorkspace::sharedWorkspace()
                    .notificationCenter()
                    .addObserver_selector_name_object(self, sel!(focusChanged:), Some(name), None);
            }
        }
    }
}

fn main_menu(observer: &Observer) -> Retained<NSMenu> {
    let mtm = observer.mtm();
    let menu = NSMenu::new(mtm);
    for (title, action, key) in [
        ("Settings…", sel!(openSettings:), ","),
        ("Hide Muxkat", sel!(hideGroups:), "h"),
        ("Quit Muxkat", sel!(quit:), "q"),
    ] {
        menu.addItem(&menus::item(mtm, title, Some(action), Some(observer), key));
    }
    let holder = menus::item(mtm, "Muxkat", None, None, "");
    holder.setSubmenu(Some(&menu));
    let bar = NSMenu::new(mtm);
    bar.addItem(&holder);
    bar
}

fn status_item(observer: &Observer) -> Retained<NSStatusItem> {
    let mtm = observer.mtm();
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(mtm) {
        button.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("rectangle.stack"),
                Some(ns_string!("Muxkat")),
            )
            .as_deref(),
        );
    }
    let menu = NSMenu::new(mtm);
    menu.setDelegate(Some(ProtocolObject::from_ref(observer)));
    item.setMenu(Some(&menu));
    item
}

pub fn start() -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("Muxkat has to start on the main thread.")?;
    ax::limit_response_time();
    ax::trusted(true);
    hotkeys::install()?;
    let observer = Observer::new(mtm);
    observer.listen();
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&main_menu(&observer)));
    // SAFETY: `look:` takes the timer, and `stop_listening` ends it.
    let timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            0.5,
            &observer,
            sel!(look:),
            None,
            true,
        )
    };
    let status = status_item(&observer);
    RUNNING.set(Some(Running {
        observer,
        timer,
        status,
    }));
    Ok(())
}

pub fn stop_listening() {
    RUNNING.with_borrow(|running| {
        let Some(running) = running else {
            return;
        };
        running.timer.invalidate();
        // SAFETY: The observer is the one that `listen` added.
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(&running.observer);
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .removeObserver(&running.observer);
        }
    });
}

pub fn stop() {
    stop_listening();
    if let Some(running) = RUNNING.take() {
        NSStatusBar::systemStatusBar().removeStatusItem(&running.status);
    }
}

/// Looks for closed windows, new ones and new titles, and where the selected window is. An
/// `AXObserver` for each app could report most of this, but Muxkat doesn't use one yet.
fn look_at_apps() {
    // Leave windows alone while the user is dragging one.
    if frame_window::is_moving_frame() || NSEvent::pressedMouseButtons() != 0 {
        return;
    }
    let manager = manager::snapshot();
    let (open, closed): (Vec<_>, Vec<_>) = manager
        .sessions()
        .flat_map(Session::windows)
        .partition(|managed| managed.live());
    if !closed.is_empty() {
        events::post(Event::AppWindowGone);
    }
    for managed in open {
        if let Some(title) = managed_window::update_title(&managed.window) {
            controller::window_renamed(&managed.window, &title);
        }
    }
    report_awaited_windows(&manager);
    report_focus();
    for frame in &manager.frames {
        if let Some(h) = frame.handle.filter(|&h| frame_window::is_shown(h))
            && let Some(selected) = frame.live_selected()
        {
            check_selected(h, selected);
        }
    }
}

fn check_selected(h: frame_window::Handle, selected: &ManagedWindow) {
    if selected.is_minimized() || selected.has_moved() {
        events::post(Event::AppWindowMoved(selected.window.clone()));
    } else {
        layout::stack_behind(h, selected);
    }
}

/// Notices a switch between two windows of one app, which doesn't activate another app.
fn report_focus() {
    let focused = focused_window();
    let changed = SEEN.with_borrow_mut(|seen| {
        let changed = seen.focused != focused;
        seen.focused = focused;
        changed
    });
    if changed {
        events::post(Event::FocusChanged);
    }
}

/// Reports windows that opened since the last look. Ones that were open before a tab began to wait
/// only count if the tab launched their app.
fn report_awaited_windows(manager: &WindowManager) {
    if !manager.awaits_window() {
        SEEN.with_borrow_mut(|seen| seen.awaited = None);
        return;
    }
    let is_launching = manager.sessions().any(|s| s.group.pending_tab().is_some());
    let tabs = manager.sessions().flat_map(|s| s.group.tabs());
    let waiting: Vec<_> = tabs
        .filter(|tab| !tab.is_attached())
        .map(|tab| tab.app().identity.clone())
        .collect();
    let waits = |id: &Identity| waiting.iter().any(|app| app.matches(id));
    let found: Vec<_> = catalog::ungrouped(waits)
        .into_iter()
        .map(|(window, _)| window)
        .collect();
    let known = SEEN.with_borrow_mut(|seen| seen.awaited.replace(found.clone()));
    let known = known.unwrap_or_else(|| {
        if is_launching {
            Vec::new()
        } else {
            found.clone()
        }
    });
    for window in found {
        if !known.contains(&window) {
            events::post(Event::AppWindowShown(window));
        }
    }
}
