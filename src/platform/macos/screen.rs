//! Cocoa measures from the bottom left of the main display. The Accessibility API, `ScreenPoint`
//! and `FrameBounds` measure from its top left.
use muxkat_shared::{core::settings::FrameBounds, window_manager::ScreenPoint};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_foundation::{NSPoint, NSRect, NSSize};

fn main_height() -> f64 {
    MainThreadMarker::new()
        .and_then(|mtm| NSScreen::screens(mtm).firstObject())
        .map_or(0.0, |screen| screen.frame().size.height)
}

/// Converts a rectangle either way.
pub fn flip(rect: NSRect) -> NSRect {
    let y = main_height() - rect.origin.y - rect.size.height;
    NSRect::new(NSPoint::new(rect.origin.x, y), rect.size)
}

pub fn pointer() -> ScreenPoint {
    let at = NSEvent::mouseLocation();
    ScreenPoint {
        x: at.x.round() as i32,
        y: (main_height() - at.y).round() as i32,
    }
}

pub fn to_cocoa(at: ScreenPoint) -> NSPoint {
    NSPoint::new(at.x.into(), main_height() - f64::from(at.y))
}

pub fn to_bounds(window: NSRect) -> FrameBounds {
    let r = flip(window);
    FrameBounds {
        left: r.origin.x.round() as i32,
        top: r.origin.y.round() as i32,
        right: (r.origin.x + r.size.width).round() as i32,
        bottom: (r.origin.y + r.size.height).round() as i32,
        maximized: false,
    }
}

pub fn from_bounds(bounds: FrameBounds) -> NSRect {
    let size = NSSize::new(
        (bounds.right - bounds.left).into(),
        (bounds.bottom - bounds.top).into(),
    );
    flip(NSRect::new(
        NSPoint::new(bounds.left.into(), bounds.top.into()),
        size,
    ))
}

fn contains(rect: NSRect, at: NSPoint) -> bool {
    (rect.origin.x..=rect.origin.x + rect.size.width).contains(&at.x)
        && (rect.origin.y..=rect.origin.y + rect.size.height).contains(&at.y)
}

/// The part of the display under a point that the menu bar and the Dock leave free.
pub fn work_area_at(at: NSPoint) -> Option<NSRect> {
    let screens = NSScreen::screens(MainThreadMarker::new()?);
    let screen = screens.iter().find(|s| contains(s.frame(), at))?;
    Some(screen.visibleFrame())
}

/// Whether the top of a window is on a display, where the user can reach it.
pub fn shows_top_of(window: NSRect) -> bool {
    let top = window.origin.y + window.size.height - 1.0;
    let xs = [0.0, 0.5, 1.0].map(|part| window.origin.x + window.size.width * part);
    xs.into_iter()
        .any(|x| work_area_at(NSPoint::new(x, top)).is_some())
}
