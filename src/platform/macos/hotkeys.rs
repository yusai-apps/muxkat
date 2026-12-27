//! Global shortcuts through Carbon, which needs no input-monitoring permission.
use crate::app::events::{self, Event};
use muxkat_shared::core::{
    group::{ShortcutRegistration, WantedShortcuts},
    settings::ShortcutModifier,
};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::null_mut,
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: HotKeyId,
        target: *mut c_void,
        options: u32,
        out: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> i32;
}

const HOT_KEY_PRESSED: u32 = 5;
const SHIFT: u32 = 0x200;
const OPTION: u32 = 0x800;
const CONTROL: u32 = 0x1000;
const SIGNATURE: u32 = u32::from_be_bytes(*b"MUXK");
const ESCAPE: u32 = 53;
/// The identifier reported when Escape is pressed. Digits report their index.
const ESCAPE_ID: usize = DIGITS.len();
// Virtual key codes for the 1 to 9 number row.
const DIGITS: [u32; ShortcutRegistration::SLOT_COUNT] = [18, 19, 20, 21, 23, 22, 26, 28, 25];

thread_local! {
    static KEYS: RefCell<[Option<*mut c_void>; DIGITS.len()]> =
        const { RefCell::new([None; DIGITS.len()]) };
    static REGISTERED: Cell<ShortcutRegistration> = Cell::default();
    static ESCAPE_KEY: Cell<Option<*mut c_void>> = const { Cell::new(None) };
    static ESCAPE_PRESSED: Cell<bool> = const { Cell::new(false) };
}

pub fn install() -> Result<(), String> {
    let pressed = EventType {
        class: u32::from_be_bytes(*b"keyb"),
        kind: HOT_KEY_PRESSED,
    };
    let status = unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            handle,
            1,
            &pressed,
            null_mut(),
            null_mut(),
        )
    };
    if status != 0 {
        return Err(format!("Could not listen for shortcuts ({status})."));
    }
    Ok(())
}

unsafe extern "C" fn handle(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
    let mut id = HotKeyId::default();
    let status = unsafe {
        GetEventParameter(
            event,
            u32::from_be_bytes(*b"----"),
            u32::from_be_bytes(*b"hkid"),
            null_mut(),
            size_of::<HotKeyId>(),
            null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status == 0 && id.signature == SIGNATURE {
        match id.id as usize {
            ESCAPE_ID => ESCAPE_PRESSED.set(true),
            digit => events::post(Event::Shortcut(digit)),
        }
    }
    status
}

fn add(code: u32, modifiers: u32, id: usize) -> Option<*mut c_void> {
    let mut key = null_mut();
    let id = HotKeyId {
        signature: SIGNATURE,
        id: id as u32,
    };
    let status = unsafe {
        RegisterEventHotKey(
            code,
            modifiers,
            id,
            GetApplicationEventTarget(),
            0,
            &mut key,
        )
    };
    (status == 0).then_some(key)
}

/// Takes Escape from the focused app, which keeps keyboard focus while the frame is clicked.
pub fn capture_escape(on: bool) {
    ESCAPE_PRESSED.set(false);
    match ESCAPE_KEY.take() {
        Some(key) if !on => {
            unsafe { UnregisterEventHotKey(key) };
        }
        None if on => ESCAPE_KEY.set(add(ESCAPE, 0, ESCAPE_ID)),
        unchanged => ESCAPE_KEY.set(unchanged),
    }
}

pub fn escape_pressed() -> bool {
    ESCAPE_PRESSED.get()
}

/// Returns which shortcuts work. Another app can already own one.
pub fn update(wanted: WantedShortcuts) -> ShortcutRegistration {
    let modifiers = match wanted.modifier {
        ShortcutModifier::Alt => OPTION,
        ShortcutModifier::CtrlAlt => CONTROL | OPTION,
        ShortcutModifier::CtrlShift => CONTROL | SHIFT,
    };
    let mut shortcuts = ShortcutRegistration::default();
    shortcuts.set_modifier(wanted.modifier);
    KEYS.with_borrow_mut(|keys| {
        for (i, slot) in keys.iter_mut().enumerate() {
            if let Some(key) = slot.take() {
                unsafe { UnregisterEventHotKey(key) };
            }
            if i < wanted.count {
                *slot = add(DIGITS[i], modifiers, i);
            }
            shortcuts.set_slot(i, slot.is_some());
        }
    });
    REGISTERED.set(shortcuts);
    shortcuts
}

pub fn registered() -> ShortcutRegistration {
    REGISTERED.get()
}
