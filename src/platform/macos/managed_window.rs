//! Windows of other apps, and what a group does with the ones it has taken in.
use super::ax::{Element, INVALID_ELEMENT, ScreenWindow};
use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSPoint, NSRect};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Mutex, MutexGuard, PoisonError},
};

/// A window of another app.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub pid: i32,
    pub element: Element,
}

struct Member {
    window: Element,
    title: String,
}

/// The windows in all groups. Any thread may need to know them, such as the one that looks for
/// apps to add.
static MEMBERS: Mutex<Vec<Member>> = Mutex::new(Vec::new());

fn members() -> MutexGuard<'static, Vec<Member>> {
    MEMBERS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn is_managed(window: &Element) -> bool {
    members().iter().any(|member| member.window == *window)
}

/// The title of a member is the one `update_title` found. Frames read titles whenever they draw,
/// and an app that is busy takes long to answer.
pub fn title(window: &Window) -> String {
    let known = members()
        .iter()
        .find(|member| member.window == window.element)
        .map(|member| member.title.clone());
    known.unwrap_or_else(|| window.element.title())
}

/// Asks the app for the title of a member. Returns it if it is new.
pub fn update_title(window: &Window) -> Option<String> {
    let title = window.element.title();
    let mut members = members();
    let member = members
        .iter_mut()
        .find(|member| member.window == window.element)?;
    (member.title != title).then(|| {
        member.title.clone_from(&title);
        title
    })
}

fn forget(window: &Element) {
    members().retain(|member| member.window != *window);
}

#[derive(Debug, Clone)]
pub struct ManagedWindow {
    pub window: Window,
    original: NSRect,
    /// The last requested frame and what the application settled on, which differ
    /// when the application enforces a minimum size.
    settled: Rc<Cell<Option<(NSRect, NSRect)>>>,
    /// Whether it should be minimized, until the app reports the same. macOS animates the change
    /// and reports the old state until that is over.
    wants_minimized: Rc<Cell<Option<bool>>>,
    /// Whether Muxkat minimized it along with the frame, and nothing restored it since.
    put_away: Rc<Cell<bool>>,
}

impl ManagedWindow {
    pub fn bind(window: Window) -> Result<Self, String> {
        let original = window
            .element
            .frame()
            .ok_or("macOS did not report that window's position.")?;
        let title = window.element.title();
        let mut members = members();
        if members.iter().any(|m| m.window == window.element) {
            return Err("This window is already assigned.".into());
        }
        members.push(Member {
            window: window.element.clone(),
            title,
        });
        Ok(Self {
            window,
            original,
            settled: Rc::default(),
            wants_minimized: Rc::default(),
            put_away: Rc::default(),
        })
    }

    fn app(&self) -> Option<Retained<NSRunningApplication>> {
        NSRunningApplication::runningApplicationWithProcessIdentifier(self.window.pid)
    }

    pub fn live(&self) -> bool {
        self.app().is_some() && !self.window.element.is_closed()
    }

    /// Closing a window often hides it, leaving an element that can no longer be raised. A
    /// minimized window can be, although macOS does not call it a standard window.
    pub fn openable(&self) -> bool {
        let window = &self.window.element;
        super::ax::all_windows(self.window.pid).contains(window)
            && (window.flag("AXMinimized") || window.is_standard())
    }

    /// Hiding an app takes its windows off the screen like minimizing them does.
    pub fn is_minimized(&self) -> bool {
        let minimized =
            self.window.element.flag("AXMinimized") || self.app().is_some_and(|app| app.isHidden());
        match self.wants_minimized.get() {
            Some(wanted) if wanted != minimized => wanted,
            _ => {
                self.wants_minimized.set(None);
                minimized
            }
        }
    }

    pub fn is_put_away(&self) -> bool {
        self.put_away.get()
    }

    pub fn minimize(&self) {
        self.put_away.set(true);
        self.set_minimized(true);
    }

    fn set_minimized(&self, minimized: bool) {
        if self.window.element.set_flag("AXMinimized", minimized) == 0 {
            self.wants_minimized.set(Some(minimized));
        }
    }

    pub fn restore(&self) {
        self.put_away.set(false);
        if !self.is_minimized() {
            return;
        }
        if let Some(app) = self.app().filter(|app| app.isHidden()) {
            app.unhide();
        }
        self.set_minimized(false);
    }

    /// Whether the user or the app moved the window since it was placed. An app that is too busy to
    /// answer has not.
    pub fn has_moved(&self) -> bool {
        self.settled
            .get()
            .zip(self.window.element.frame())
            .is_some_and(|((_, settled), actual)| settled != actual)
    }

    pub fn place(&self, wanted: NSRect) -> Result<(), String> {
        let element = &self.window.element;
        let current = element.frame().ok_or("The window did not respond.")?;
        if current == wanted || self.settled.get() == Some((wanted, current)) {
            self.settled.set(Some((wanted, current)));
            return Ok(());
        }
        // macOS clamps size to the window's current display, so move, resize, then move again.
        element.set_position(wanted.origin);
        element.set_size(wanted.size);
        // Some windows have a fixed size or a minimum one. Center those that stay smaller.
        let size = element.frame().map_or(wanted.size, |f| f.size);
        let moved = element.set_position(NSPoint::new(
            wanted.origin.x + ((wanted.size.width - size.width) * 0.5).max(0.0).floor(),
            wanted.origin.y + ((wanted.size.height - size.height) * 0.5).max(0.0).floor(),
        ));
        let actual = element.frame().ok_or("The window did not respond.")?;
        self.settled.set(Some((wanted, actual)));
        if moved != 0 {
            return Err(format!("macOS could not move the window ({moved})."));
        }
        Ok(())
    }

    /// Keeps up with a moving frame. Every request waits for the application, so this sends
    /// only the position and leaves checking the result to the next `place`.
    pub fn follow(&self, wanted: NSRect) {
        let Some((from, mut frame)) = self.settled.get().filter(|(f, _)| f.size == wanted.size)
        else {
            if !self.is_minimized() {
                let _ = self.place(wanted);
            }
            return;
        };
        frame.origin.x += wanted.origin.x - from.origin.x;
        frame.origin.y += wanted.origin.y - from.origin.y;
        if self.window.element.set_position(frame.origin) == 0 {
            self.settled.set(Some((wanted, frame)));
        }
    }

    pub fn activate(&self, wanted: NSRect) -> Result<(), String> {
        self.restore();
        self.place(wanted)?;
        self.window.element.set_flag("AXMain", true);
        self.window.element.raise();
        // NSRunningApplication.activate is ignored unless the caller is already active.
        let status = Element::application(self.window.pid)
            .map_or(INVALID_ELEMENT, |app| app.set_flag("AXFrontmost", true));
        if status != 0 {
            return Err(format!("macOS could not bring the app forward ({status})."));
        }
        Ok(())
    }

    /// Gives the window back and puts it where it was before `bind`.
    pub fn release(self) {
        if self.live() {
            // macOS limits the size to the display the window is on, so it has to get there first.
            self.window.element.set_position(self.original.origin);
            self.window.element.set_size(self.original.size);
            self.window.element.set_position(self.original.origin);
            // It was not in the Dock before `bind`, and nothing would take it out later.
            self.restore();
        }
        self.detach();
    }

    pub fn detach(self) {
        forget(&self.window.element);
    }

    /// macOS gives no public way to get the number of another app's window, so this compares the
    /// position. It can't tell apart two windows of one app in the same place.
    pub fn is_on_screen_as(&self, window: &ScreenWindow) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= 1.0;
        self.window.pid == window.pid
            && self.settled.get().is_some_and(|(_, f)| {
                near(f.origin.x, window.frame.origin.x)
                    && near(f.origin.y, window.frame.origin.y)
                    && near(f.size.width, window.frame.size.width)
                    && near(f.size.height, window.frame.size.height)
            })
    }
}
