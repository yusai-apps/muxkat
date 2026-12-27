//! The AppKit side of a frame. GPUI creates the window, and this adds the rules GPUI doesn't know.
use super::{
    drag::is_button_down,
    layout, screen,
    theme::{self, ns_color},
};
use crate::app::{
    Frame,
    events::{self, Event},
    frames, manager, with_gpui,
};
use gpui::{Window, WindowKind, WindowOptions};
use muxkat_shared::{
    ui::{
        geometry::{Point, Rect, Size},
        layout::{WindowControls, first_frame_bounds, first_tab_grip},
        theme::Palette,
        views::shell::ChromeHit,
    },
    window_manager::{Opening, ScreenPoint},
};
use objc2::{
    MainThreadMarker, MainThreadOnly, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::Cell,
    sync::OnceLock,
    time::{Duration, Instant},
};

pub type Handle = *mut NSWindow;

/// Room for the close, minimize and zoom buttons that macOS draws.
pub const CONTROLS: WindowControls = WindowControls::Native { inset_width: 72 };
const FRAME_TIME: Duration = Duration::from_nanos(1_000_000_000 / 60);

thread_local! {
    static MOVING: Cell<bool> = const { Cell::new(false) };
}

/// Whether the user is moving or resizing a frame.
pub fn is_moving_frame() -> bool {
    MOVING.get()
}

pub fn set_moving_frame(moving: bool) {
    MOVING.set(moving);
}

/// Runs `f` with the window of a frame that is still open.
pub fn with<T>(h: Handle, f: impl FnOnce(&NSWindow) -> T) -> Option<T> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let windows = app.windows();
    let window = windows.iter().find(|w| std::ptr::eq(&**w, h))?;
    Some(f(&window))
}

pub fn options() -> WindowOptions {
    WindowOptions {
        // A non-activating panel takes clicks without pulling focus from the selected window.
        kind: WindowKind::PopUp,
        // The view moves the window itself, so the system must not drag it by the title bar too.
        is_movable: false,
        app_owns_titlebar_drag: true,
        ..Default::default()
    }
}

/// The view that GPUI draws a window in.
fn view_of(window: &Window) -> Result<&NSView, String> {
    let raw = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    match raw.as_raw() {
        // SAFETY: The view lives as long as the GPUI window that is borrowed here.
        RawWindowHandle::AppKit(raw) => Ok(unsafe { raw.ns_view.cast::<NSView>().as_ref() }),
        _ => Err("GPUI did not open an AppKit window.".to_string()),
    }
}

pub fn handle(window: &mut Window, cx: &mut gpui::App) -> Result<Handle, String> {
    let view = view_of(window)?;
    let native = view.window().ok_or("GPUI's view has no window.")?;
    let h = Retained::as_ptr(&native).cast_mut();
    // SAFETY: The class only adds methods to the one that the view has.
    unsafe { AnyObject::set_class(view, frame_view_class(view.class())) };
    window.on_window_should_close(cx, move |_, _| {
        events::post(Event::CloseFrame(h));
        false
    });
    Ok(h)
}

pub fn adopt(h: Handle) -> Result<(), String> {
    with(h, |window| {
        if let Some(panel) = window.downcast_ref::<NSPanel>() {
            panel.setFloatingPanel(false);
            panel.setBecomesKeyOnlyIfNeeded(true);
        }
        window.setLevel(NSNormalWindowLevel);
        window.setHidesOnDeactivate(false);
        window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenNone);
        window.setAnimationBehavior(NSWindowAnimationBehavior::Default);
    })
    .ok_or_else(|| "The frame closed while it was opening.".into())
}

fn center(window: &NSWindow) {
    let area = screen::work_area_at(NSEvent::mouseLocation()).unwrap_or_else(|| window.frame());
    let bounds = first_frame_bounds(Rect::new(
        area.origin.x as f32,
        area.origin.y as f32,
        area.size.width as f32,
        area.size.height as f32,
    ));
    let origin = NSPoint::new(bounds.x.into(), bounds.y.into());
    let size = NSSize::new(bounds.width.into(), bounds.height.into());
    window.setFrame_display(NSRect::new(origin, size), false);
}

pub fn show_first(h: Handle, frame: &Frame) -> Result<(), String> {
    with(h, |window| match frame.opening {
        Opening::Saved(bounds) if screen::shows_top_of(screen::from_bounds(bounds)) => {
            window.setFrame_display(screen::from_bounds(bounds), false);
        }
        Opening::Centered | Opening::Saved(_) => center(window),
        Opening::Under { width, height, .. } => {
            window.setContentSize(NSSize::new(width.into(), height.into()));
        }
    });
    if let Opening::Under { point, .. } = frame.opening {
        move_under(h, point);
    }
    focus(h);
    Ok(())
}

pub fn move_under(h: Handle, point: ScreenPoint) {
    let grip = first_tab_grip(size(h), CONTROLS);
    let at = screen::to_cocoa(point);
    with(h, |window| {
        window.setFrameTopLeftPoint(NSPoint::new(
            at.x - f64::from(grip.x),
            at.y + f64::from(grip.y),
        ));
    });
}

pub fn is_shown(h: Handle) -> bool {
    with(h, |window| window.isVisible() && !window.isMiniaturized()).unwrap_or(false)
}

pub fn focus(h: Handle) {
    with(h, |window| {
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
        // Plain ordering stays behind the active app's windows.
        window.orderFrontRegardless();
        window.makeKeyWindow();
        // Activating Muxkat raises its main window too, which could be another frame.
        window.makeMainWindow();
        activate_app(window.mtm());
    });
}

/// Whether a window of Muxkat gets the keyboard. Its panels can while another app is the active one.
pub fn has_keyboard() -> bool {
    MainThreadMarker::new()
        .is_some_and(|mtm| NSApplication::sharedApplication(mtm).keyWindow().is_some())
}

/// Gives a frame the keyboard and leaves the active app in front.
pub fn take_keyboard(h: Handle) {
    with(h, |window| window.makeKeyWindow());
}

/// Lets an app that is brought forward next take the keyboard. macOS only takes it from Muxkat
/// when Muxkat stops being the active app.
pub fn give_up_keyboard() {
    if has_keyboard()
        && let Some(mtm) = MainThreadMarker::new()
    {
        activate_app(mtm);
    }
}

pub fn activate_app(mtm: MainThreadMarker) {
    // Its replacement only asks the active app to give way, and other apps don't.
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

pub fn close(h: Handle) {
    with(h, NSWindow::close);
}

pub fn hide(h: Handle) {
    with(h, |window| window.orderOut(None));
}

pub fn minimize(h: Handle) {
    with(h, |window| window.miniaturize(None));
}

/// The zoom button of macOS only gives a window another size.
pub fn is_maximized(_: Handle) -> bool {
    false
}

pub fn toggle_maximized(h: Handle) {
    with(h, |window| window.performZoom(None));
}

/// Goes through GPUI, because macOS moves the window's buttons along with a new title and GPUI
/// puts them back.
pub fn set_title(h: Handle, title: &str) {
    let title = title.to_string();
    with_gpui(move |cx| {
        for handle in cx.windows() {
            // Fails only for a window that has closed.
            let _ = handle.update(cx, |_, window, _| {
                let native = view_of(window).ok().and_then(NSView::window);
                if native.is_some_and(|native| std::ptr::eq(&*native, h)) {
                    window.set_window_title(&title);
                }
            });
        }
    });
}

pub fn size(h: Handle) -> Size {
    with(h, |window| {
        let size = window.contentView()?.bounds().size;
        Some(Size::new(size.width as f32, size.height as f32))
    })
    .flatten()
    .unwrap_or_default()
}

pub fn lay_out(h: Handle, frame: &Frame) -> Result<(), String> {
    layout::lay_out(h, frame);
    Ok(())
}

/// The colors of what macOS draws. A frame without an appearance follows the system, and GPUI hears
/// when that changes.
pub fn apply_theme(h: Handle, palette: Palette, follows_system: bool) {
    let appearance = theme::appearance(palette).filter(|_| !follows_system);
    with(h, |window| {
        window.setAppearance(appearance.as_deref());
        // Shows for a moment where a growing frame is not drawn yet.
        window.setBackgroundColor(Some(&ns_color(palette.title_bar)));
    });
}

/// The class that GPUI gives the views of its windows.
static GPUI_VIEW: OnceLock<&'static AnyClass> = OnceLock::new();

fn frame_view_class(base: &'static AnyClass) -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let base = GPUI_VIEW.get_or_init(|| base);
    CLASS.get_or_init(|| {
        let name = c"MuxkatFrameView";
        let mut class = ClassBuilder::new(name, base).expect("the name is not taken");
        // SAFETY: The signatures are the ones that NSView declares.
        unsafe {
            class.add_method(
                sel!(shouldDelayWindowOrderingForEvent:),
                delays_ordering as extern "C-unwind" fn(_, _, _) -> _,
            );
            class.add_method(
                sel!(needsPanelToBecomeKey),
                needs_keyboard as extern "C-unwind" fn(_, _) -> _,
            );
            class.add_method(
                sel!(mouseDown:),
                mouse_down as extern "C-unwind" fn(_, _, _),
            );
        }
        class.register()
    })
}

fn shows_app(h: Handle) -> bool {
    manager::read(|manager| {
        manager
            .frame(h)
            .is_some_and(|frame| frame.live_selected().is_some())
    })
}

fn window_of(view: &NSView) -> Option<(Handle, Retained<NSWindow>)> {
    let window = view.window()?;
    Some((Retained::as_ptr(&window).cast_mut(), window))
}

// Ordering the frame forward on a click would cover the selected app for a moment.
extern "C-unwind" fn delays_ordering(_: &NSView, _: Sel, _: &NSEvent) -> Bool {
    Bool::YES
}

/// A click on a frame leaves the keyboard with the app it shows.
extern "C-unwind" fn needs_keyboard(view: &NSView, _: Sel) -> Bool {
    Bool::new(window_of(view).is_some_and(|(h, _)| !shows_app(h)))
}

extern "C-unwind" fn mouse_down(view: &NSView, _: Sel, event: &NSEvent) {
    let opens_menu = event
        .modifierFlags()
        .contains(NSEventModifierFlags::Control);
    if let Some((h, window)) = window_of(view) {
        if shows_app(h) {
            NSApplication::sharedApplication(view.mtm()).preventWindowOrdering();
        } else {
            // A panel takes the keyboard without making Muxkat the active app. macOS would then
            // have no reason to give it back when an app of the frame is brought forward.
            focus(h);
        }
        let at = view.convertPoint_fromView(event.locationInWindow(), None);
        let at = Point::new(at.x as f32, (view.bounds().size.height - at.y) as f32);
        if !opens_menu && frames::hit_test(h, at) != ChromeHit::Client {
            if event.clickCount() == 2 {
                window.performZoom(None);
            } else {
                events::post(Event::FrameClicked(h));
                if drags(view.mtm()) {
                    move_frame(h, &window, event.locationInWindow());
                }
            }
            return;
        }
    }
    if let Some(&base) = GPUI_VIEW.get() {
        // SAFETY: This is the class the view had, which handles the event.
        unsafe { msg_send![super(view, base), mouseDown: event] }
    }
}

/// Waits for the next drag or release for as long as one display frame.
fn next_drag(mtm: MainThreadMarker) -> Option<Retained<NSEvent>> {
    NSApplication::sharedApplication(mtm).nextEventMatchingMask_untilDate_inMode_dequeue(
        NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp,
        Some(&NSDate::dateWithTimeIntervalSinceNow(
            FRAME_TIME.as_secs_f64(),
        )),
        unsafe { NSEventTrackingRunLoopMode },
        true,
    )
}

/// Whether the pointer moves before the button is released.
fn drags(mtm: MainThreadMarker) -> bool {
    loop {
        match next_drag(mtm).map(|event| event.r#type()) {
            Some(NSEventType::LeftMouseDragged) => return true,
            Some(_) => return false,
            None if !is_button_down() => return false,
            None => {}
        }
    }
}

/// Moves the frame with the pointer until the button is released. The system's own window drag
/// would keep the frame over the selected app for as long as the button is down.
///
/// The app shows a move one display frame after it is asked to, so it is sent ahead and the frame
/// follows on the next event. Otherwise the two visibly drift apart.
///
/// `hold` is where the frame was pressed. The pointer has already left that point.
fn move_frame(h: Handle, window: &NSWindow, hold: NSPoint) {
    let frame = manager::read(|manager| manager.frame(h).cloned());
    let selected = frame.as_ref().and_then(Frame::live_selected);
    let mut sent: Option<(NSPoint, Instant)> = None;
    set_moving_frame(true);
    // The drag that led here moves the frame too.
    let mut event = Some(NSEventType::LeftMouseDragged);
    loop {
        let is_drag = event == Some(NSEventType::LeftMouseDragged);
        let is_over = event == Some(NSEventType::LeftMouseUp) || (!is_drag && !is_button_down());
        // The pointer may stop before another event moves the frame.
        if let Some((origin, at)) = sent
            && (is_drag || is_over || at.elapsed() >= FRAME_TIME)
        {
            window.setFrameOrigin(origin);
            sent = None;
        }
        if is_over {
            break;
        }
        if is_drag {
            let origin = held_origin(window, hold);
            match selected {
                Some(app) => {
                    app.follow(layout::area_at(h, NSRect::new(origin, window.frame().size)));
                    sent = Some((origin, Instant::now()));
                }
                None => window.setFrameOrigin(origin),
            }
        }
        if let Some(app) = selected {
            layout::stack_behind(h, app);
        }
        event = next_drag(window.mtm()).map(|event| event.r#type());
    }
    end_moving(h);
}

pub fn end_moving(h: Handle) {
    set_moving_frame(false);
    frames::relayout(h);
    events::deliver_held();
}

fn held_origin(window: &NSWindow, hold: NSPoint) -> NSPoint {
    let pointer = NSEvent::mouseLocation();
    // Keep the top bar out from under the menu bar.
    let highest = screen::work_area_at(pointer).map_or(f64::INFINITY, |area| {
        area.origin.y + area.size.height - window.frame().size.height
    });
    NSPoint::new(
        (pointer.x - hold.x).round(),
        (pointer.y - hold.y).min(highest).round(),
    )
}
