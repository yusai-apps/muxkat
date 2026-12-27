//! Accessibility API access to windows owned by other applications.
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_foundation::{
    NSArray, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString, ns_string,
};
use std::ffi::c_void;

pub type AxError = i32;
/// The window is closed.
pub const INVALID_ELEMENT: AxError = -25202;
const POINT: u32 = 1;
const SIZE: u32 = 2;

// Accessibility and CF objects are Objective-C compatible, so `Retained` manages their lifetime.
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const AnyObject) -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> *mut AnyObject;
    fn AXUIElementCreateSystemWide() -> *mut AnyObject;
    fn AXUIElementSetMessagingTimeout(element: *const AnyObject, seconds: f32) -> AxError;
    fn AXUIElementCopyAttributeValue(
        element: *const AnyObject,
        attribute: *const NSString,
        value: *mut *mut AnyObject,
    ) -> AxError;
    fn AXUIElementSetAttributeValue(
        element: *const AnyObject,
        attribute: *const NSString,
        value: *const AnyObject,
    ) -> AxError;
    fn AXUIElementPerformAction(element: *const AnyObject, action: *const NSString) -> AxError;
    fn AXValueCreate(kind: u32, value: *const c_void) -> *mut AnyObject;
    fn AXValueGetValue(value: *const AnyObject, kind: u32, out: *mut c_void) -> u8;
    fn CGWindowListCopyWindowInfo(options: u32, relative_to: u32) -> *mut NSArray<AnyObject>;
    fn CFEqual(a: *const AnyObject, b: *const AnyObject) -> u8;
}

pub fn trusted(prompt: bool) -> bool {
    let options = NSDictionary::from_slices(
        &[ns_string!("AXTrustedCheckOptionPrompt")],
        &[&*NSNumber::new_bool(prompt)],
    );
    unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast()) != 0 }
}

/// Bounds how long an unresponsive application can block the main thread per request.
pub fn limit_response_time() {
    unsafe {
        if let Some(system) = Retained::from_raw(AXUIElementCreateSystemWide()) {
            AXUIElementSetMessagingTimeout(&*system, 0.5);
        }
    }
}

#[derive(Debug, Clone)]
pub struct Element(Retained<AnyObject>);

// SAFETY: An element is an immutable reference to a window of another process. Core Foundation
// counts references atomically, and the Accessibility API takes requests from any thread.
unsafe impl Send for Element {}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        unsafe { CFEqual(&*self.0, &*other.0) != 0 }
    }
}

impl Element {
    pub fn application(pid: i32) -> Option<Self> {
        unsafe { Retained::from_raw(AXUIElementCreateApplication(pid)) }.map(Self)
    }

    fn get(&self, name: &str) -> Result<Retained<AnyObject>, AxError> {
        let mut value = std::ptr::null_mut();
        let name = NSString::from_str(name);
        let status = unsafe { AXUIElementCopyAttributeValue(&*self.0, &*name, &mut value) };
        if status != 0 {
            return Err(status);
        }
        unsafe { Retained::from_raw(value) }.ok_or(INVALID_ELEMENT)
    }

    fn string(&self, name: &str) -> Option<String> {
        self.get(name)
            .ok()?
            .downcast::<NSString>()
            .ok()
            .map(|s| s.to_string())
    }

    pub fn flag(&self, name: &str) -> bool {
        self.get(name)
            .ok()
            .and_then(|v| v.downcast::<NSNumber>().ok())
            .is_some_and(|n| n.as_bool())
    }

    fn set(&self, name: &str, value: &AnyObject) -> AxError {
        let name = NSString::from_str(name);
        unsafe { AXUIElementSetAttributeValue(&*self.0, &*name, value) }
    }

    pub fn set_flag(&self, name: &str, value: bool) -> AxError {
        self.set(name, &NSNumber::new_bool(value))
    }

    pub fn frame(&self) -> Option<NSRect> {
        let position = self.get("AXPosition").ok()?;
        let size = self.get("AXSize").ok()?;
        let mut frame = NSRect::default();
        unsafe {
            (AXValueGetValue(&*position, POINT, (&raw mut frame.origin).cast()) != 0
                && AXValueGetValue(&*size, SIZE, (&raw mut frame.size).cast()) != 0)
                .then_some(frame)
        }
    }

    pub fn set_position(&self, point: NSPoint) -> AxError {
        match unsafe { Retained::from_raw(AXValueCreate(POINT, (&raw const point).cast())) } {
            Some(value) => self.set("AXPosition", &value),
            None => INVALID_ELEMENT,
        }
    }

    pub fn set_size(&self, size: NSSize) -> AxError {
        match unsafe { Retained::from_raw(AXValueCreate(SIZE, (&raw const size).cast())) } {
            Some(value) => self.set("AXSize", &value),
            None => INVALID_ELEMENT,
        }
    }

    pub fn title(&self) -> String {
        self.string("AXTitle").unwrap_or_default()
    }

    pub fn is_closed(&self) -> bool {
        // A timeout means the application is busy, not that its window is gone.
        self.get("AXRole").err() == Some(INVALID_ELEMENT)
    }

    pub fn is_standard(&self) -> bool {
        self.string("AXSubrole").as_deref() == Some("AXStandardWindow")
            && !self.flag("AXFullScreen")
    }

    /// Puts a window in front of the others of its app.
    pub fn raise(&self) {
        unsafe { AXUIElementPerformAction(&*self.0, ns_string!("AXRaise")) };
    }

    /// The window that a sheet belongs to.
    pub fn sheet_owner(&self) -> Option<Self> {
        (self.string("AXRole").as_deref() == Some("AXSheet"))
            .then(|| self.get("AXParent").ok().map(Self))
            .flatten()
    }
}

/// Every window of an app, also the minimized ones.
pub fn all_windows(pid: i32) -> Vec<Element> {
    let Some(list) = Element::application(pid)
        .and_then(|app| app.get("AXWindows").ok())
        .and_then(|value| value.downcast::<NSArray>().ok())
    else {
        return Vec::new();
    };
    list.iter().map(Element).collect()
}

/// Standard windows on the current desktop. Full-screen windows live on their own desktop, and
/// macOS calls a minimized window a dialog.
pub fn windows(pid: i32) -> Vec<Element> {
    all_windows(pid)
        .into_iter()
        .filter(Element::is_standard)
        .collect()
}

pub fn focused_window(pid: i32) -> Option<Element> {
    Element::application(pid)?
        .get("AXFocusedWindow")
        .ok()
        .map(Element)
}

pub fn running_apps() -> Vec<Retained<NSRunningApplication>> {
    let own = std::process::id() as i32;
    NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|a| {
            a.activationPolicy() == NSApplicationActivationPolicy::Regular
                && a.processIdentifier() != own
        })
        .collect()
}

#[derive(Debug)]
pub struct ScreenWindow {
    pub number: isize,
    pub pid: i32,
    pub frame: NSRect,
}

/// Normal-level windows currently on screen, front to back.
pub fn screen_windows() -> Vec<ScreenWindow> {
    const ON_SCREEN_EXCLUDING_DESKTOP: u32 = 1 | 1 << 4;
    let Some(list) =
        (unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(ON_SCREEN_EXCLUDING_DESKTOP, 0)) })
    else {
        return Vec::new();
    };
    fn number(dict: &NSDictionary, key: &str) -> Option<f64> {
        dict.objectForKey(&NSString::from_str(key))?
            .downcast::<NSNumber>()
            .ok()
            .map(|n| n.as_f64())
    }
    list.iter()
        .filter_map(|entry| {
            let dict = entry.downcast::<NSDictionary>().ok()?;
            if number(&dict, "kCGWindowLayer")? != 0.0 {
                return None;
            }
            let bounds = dict
                .objectForKey(ns_string!("kCGWindowBounds"))?
                .downcast::<NSDictionary>()
                .ok()?;
            Some(ScreenWindow {
                number: number(&dict, "kCGWindowNumber")? as isize,
                pid: number(&dict, "kCGWindowOwnerPID")? as i32,
                frame: NSRect::new(
                    NSPoint::new(number(&bounds, "X")?, number(&bounds, "Y")?),
                    NSSize::new(number(&bounds, "Width")?, number(&bounds, "Height")?),
                ),
            })
        })
        .collect()
}
