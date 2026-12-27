//! Keeps the apps of a frame inside it, and the frame right behind the selected one. The frame
//! covers the other apps that way.
use super::{ax, desktop::frontmost_pid, frame_window, managed_window::ManagedWindow, screen};
use crate::app::{Frame, frames};
use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// Where the apps of a frame go, measured from the top left of the main display.
pub fn area(h: *mut NSWindow) -> Option<NSRect> {
    let frame = frame_window::with(h, |window| window.frame())?;
    Some(area_at(h, frame))
}

/// The same once the frame is at `frame`, in Cocoa's coordinates.
pub fn area_at(h: *mut NSWindow, frame: NSRect) -> NSRect {
    let (frame, content) = (screen::flip(frame), frames::layout(h).content);
    NSRect::new(
        NSPoint::new(
            (frame.origin.x + f64::from(content.x)).round(),
            (frame.origin.y + f64::from(content.y)).round(),
        ),
        NSSize::new(
            f64::from(content.width).floor(),
            f64::from(content.height).floor(),
        ),
    )
}

pub fn lay_out(h: *mut NSWindow, frame: &Frame) {
    let Some(area) = area(h).filter(|_| frame_window::is_shown(h)) else {
        return;
    };
    let selected = frame.live_selected();
    // An app that is still in the Dock from an earlier minimize was only selected now.
    let is_minimized_by_user = || selected.is_some_and(|s| s.is_minimized() && !s.is_put_away());
    if frame.visibility.take_minimize_request(is_minimized_by_user) {
        frame_window::minimize(h);
        return;
    }
    if let Some(selected) = selected {
        selected.restore();
        // Failures are transient here. Explicit activation reports them.
        let _ = selected.place(area);
        stack_behind(h, selected);
    }
    // Moving every app is too slow to follow the pointer. The end of a resize lays out again.
    if frame_window::is_moving_frame() {
        return;
    }
    // The others stay in the Dock until they are selected, because each one animates its way out.
    let others = frame
        .live_windows()
        .filter(|managed| selected.is_none_or(|s| s.window != managed.window));
    for managed in others.filter(|managed| !managed.is_minimized()) {
        let _ = managed.place(area);
    }
}

fn order_below(h: *mut NSWindow, app: &ax::ScreenWindow) {
    frame_window::with(h, |window| {
        window.orderWindow_relativeTo(NSWindowOrderingMode::Below, app.number);
    });
}

pub fn stack_behind(h: *mut NSWindow, selected: &ManagedWindow) {
    let Some(number) = frame_window::with(h, |window| window.windowNumber()) else {
        return;
    };
    let stack = ax::screen_windows();
    let Some(app) = stack.iter().position(|w| selected.is_on_screen_as(w)) else {
        return;
    };
    let frame = stack.iter().position(|w| w.number == number);
    let is_in_use = app == 0 && frontmost_pid() == Some(selected.window.pid);
    match frame {
        Some(0) => {
            selected.window.element.raise();
            order_below(h, &stack[app]);
        }
        Some(frame) if frame < app => order_below(h, &stack[app]),
        frame if is_in_use && frame != Some(1) => order_below(h, &stack[app]),
        _ => {}
    }
}

/// Shows a frame without taking the keyboard from its app.
pub fn show_behind(h: *mut NSWindow, selected: Option<&ManagedWindow>) {
    frame_window::with(h, |window| {
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
    });
    let stack = ax::screen_windows();
    match selected.and_then(|app| stack.iter().find(|w| app.is_on_screen_as(w))) {
        Some(app) => order_below(h, app),
        None => raise(h),
    }
}

pub fn raise(h: *mut NSWindow) {
    // Plain ordering stays behind the active app's windows.
    frame_window::with(h, |window| window.orderFrontRegardless());
}
