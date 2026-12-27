use super::app::CONTROLLER;
use muxkat_shared::core::{
    group::{ShortcutRegistration, WantedShortcuts},
    settings::ShortcutModifier,
};
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

thread_local! {
    static REGISTERED: Cell<ShortcutRegistration> = Cell::default();
}

fn modifier_flags(modifier: ShortcutModifier) -> u32 {
    match modifier {
        ShortcutModifier::Alt => MOD_ALT | MOD_NOREPEAT,
        ShortcutModifier::CtrlAlt => MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
        ShortcutModifier::CtrlShift => MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
    }
}

/// Returns which shortcuts work. Another app can already own one.
pub fn update(wanted: WantedShortcuts) -> ShortcutRegistration {
    const DIGIT_ONE: u32 = b'1' as u32;
    let controller = CONTROLLER.get();
    let mut shortcuts = REGISTERED.get();
    let modifier_changed = shortcuts.modifier() != wanted.modifier;
    for i in 0..ShortcutRegistration::SLOT_COUNT {
        let mut registered = shortcuts.is_registered(i);
        if registered && (i >= wanted.count || modifier_changed) {
            unsafe { UnregisterHotKey(controller, i as _) };
            registered = false;
        }
        if i < wanted.count && !registered {
            let (flags, key) = (modifier_flags(wanted.modifier), DIGIT_ONE + i as u32);
            registered = unsafe { RegisterHotKey(controller, i as _, flags, key) } != 0;
        }
        shortcuts.set_slot(i, registered);
    }
    shortcuts.set_modifier(wanted.modifier);
    REGISTERED.set(shortcuts);
    shortcuts
}

pub fn registered() -> ShortcutRegistration {
    REGISTERED.get()
}
