//! What following the mouse takes on macOS.
use super::{
    frame_window::Handle,
    hotkeys, screen,
    theme::{appearance, ns_color},
};
use muxkat_shared::{
    ui::{geometry::Point, theme::Palette},
    window_manager::ScreenPoint,
};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSPoint, NSRect, NSSize, NSString};

pub use super::screen::pointer;

/// How far the mouse has to move before a press becomes a drag.
pub fn threshold() -> ScreenPoint {
    ScreenPoint { x: 4, y: 4 }
}

pub fn is_button_down() -> bool {
    NSEvent::pressedMouseButtons() & 1 != 0
}

pub fn is_escape_down() -> bool {
    hotkeys::escape_pressed()
}

/// Lets every frame handle its events, so both title bars redraw during the drag. Returns whether
/// the app keeps running.
pub fn handle_events() -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let app = NSApplication::sharedApplication(mtm);
    let mut until = NSDate::dateWithTimeIntervalSinceNow(0.01);
    while let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
        NSEventMask::Any,
        Some(&until),
        unsafe { NSEventTrackingRunLoopMode },
        true,
    ) {
        app.sendEvent(&event);
        until = NSDate::distantPast();
    }
    true
}

/// The window under a point of the screen, and that point inside it.
pub fn window_at(at: ScreenPoint) -> Option<(Handle, Point)> {
    let mtm = MainThreadMarker::new()?;
    let at = screen::to_cocoa(at);
    let number = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, mtm);
    let window = NSApplication::sharedApplication(mtm).windowWithWindowNumber(number)?;
    let frame = window.frame();
    let point = Point::new(
        (at.x - frame.origin.x) as f32,
        (frame.origin.y + frame.size.height - at.y) as f32,
    );
    Some((Retained::as_ptr(&window).cast_mut(), point))
}

/// The group's name next to the pointer. Apps cover the frame, so the frame can't draw it.
pub struct Label(Option<Retained<NSPanel>>);

impl Label {
    pub fn show(_: Handle, name: &str, palette: Palette) -> Self {
        // The focused app keeps the keyboard while its frame is clicked.
        hotkeys::capture_escape(true);
        Self(MainThreadMarker::new().map(|mtm| label_window(name, palette, mtm)))
    }

    pub fn follow(&self, at: ScreenPoint) {
        const OFFSET: f64 = 14.0;
        let at = screen::to_cocoa(at);
        if let Some(window) = &self.0 {
            window.setFrameTopLeftPoint(NSPoint::new(at.x + OFFSET, at.y - OFFSET));
            window.orderFrontRegardless();
        }
    }
}

impl Drop for Label {
    fn drop(&mut self) {
        hotkeys::capture_escape(false);
        if let Some(window) = &self.0 {
            window.close();
        }
    }
}

fn label_window(name: &str, palette: Palette, mtm: MainThreadMarker) -> Retained<NSPanel> {
    let bounds = NSRect::new(NSPoint::ZERO, NSSize::new(160.0, 32.0));
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        bounds,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: `Retained` keeps the count that closing the window would release.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setLevel(NSPopUpMenuWindowLevel);
    window.setHidesOnDeactivate(false);
    window.setIgnoresMouseEvents(true);
    window.setOpaque(false);
    window.setAlphaValue(0.9);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setAppearance(appearance(palette).as_deref());

    let background = NSBox::initWithFrame(NSBox::alloc(mtm), bounds);
    background.setBoxType(NSBoxType::Custom);
    background.setTitlePosition(NSTitlePosition::NoTitle);
    background.setBorderWidth(0.0);
    background.setCornerRadius(8.0);
    background.setFillColor(&ns_color(palette.card_hover));

    let text = NSTextField::labelWithString(&NSString::from_str(name), mtm);
    text.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, unsafe {
        NSFontWeightSemibold
    })));
    text.setTextColor(Some(&ns_color(palette.text)));
    text.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    text.setFrame(NSRect::new(
        NSPoint::new(12.0, 8.0),
        NSSize::new(136.0, 16.0),
    ));

    let content = NSView::initWithFrame(NSView::alloc(mtm), bounds);
    content.addSubview(&background);
    content.addSubview(&text);
    window.setContentView(Some(&content));
    window
}
