use crate::{
    app::frames::report_layout_error,
    platform::windows::win32::{check, wide},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::EqualRect},
    UI::WindowsAndMessaging::*,
};

// Windows can reuse an HWND after destruction, but the replacement won't inherit this property.
pub fn tag() -> *const u16 {
    static NAME: std::sync::LazyLock<Vec<u16>> = std::sync::LazyLock::new(|| {
        wide(&format!(
            "Muxkat.Assigned.{}.{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    });
    NAME.as_ptr()
}

#[derive(Clone, Copy)]
pub struct ManagedWindow {
    pub handle: HWND,
    original: WINDOWPLACEMENT,
}

pub struct Placement {
    pub bounds: RECT,
    pub moves: bool,
    pub window: ManagedWindow,
    reset_transitions: bool,
}

impl Drop for Placement {
    fn drop(&mut self) {
        // DWM exposes no getter for this flag. Return to Windows defaults even on placement errors.
        if self.reset_transitions
            && self.window.live()
            && let Err(error) = self.window.disable_transitions(false)
        {
            report_layout_error(error);
        }
    }
}

fn visible_bounds(handle: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe {
        (DwmGetWindowAttribute(
            handle,
            DWMWA_EXTENDED_FRAME_BOUNDS as _,
            (&raw mut rect).cast(),
            size_of::<RECT>() as _,
        ) == 0)
            .then_some(rect)
    }
}

// GetWindowRect includes invisible resize borders that DWM excludes from the visible frame.
pub fn aligned(area: RECT, outer: RECT, visible: RECT) -> RECT {
    RECT {
        left: area.left + outer.left - visible.left,
        top: area.top + outer.top - visible.top,
        right: area.right + outer.right - visible.right,
        bottom: area.bottom + outer.bottom - visible.bottom,
    }
}

impl ManagedWindow {
    pub fn bind(handle: HWND) -> Result<Self, String> {
        let mut original = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as _,
            ..Default::default()
        };
        unsafe {
            if !GetPropW(handle, tag()).is_null() {
                return Err("This window is already assigned.".into());
            }
            check(GetWindowPlacement(handle, &mut original))?;
            check(SetPropW(handle, tag(), handle))?;
        }
        Ok(Self { handle, original })
    }

    pub fn live(self) -> bool {
        // Close-to-tray Electron apps hide their HWND instead of destroying it.
        // Treating a hidden window as live lets Muxkat re-show it externally via Win32,
        // which desynchronizes Win32 WS_VISIBLE from Chromium's hidden Aura/compositor state.
        unsafe { GetPropW(self.handle, tag()) == self.handle && IsWindowVisible(self.handle) != 0 }
    }

    pub fn detach(self) {
        // Remove the assignment property without calling SetWindowPlacement, which would
        // re-show a hidden close-to-tray Electron window outside its own show() path.
        unsafe {
            RemovePropW(self.handle, tag());
        }
    }

    pub fn release(self) -> Result<(), String> {
        let restored = if self.live() {
            check(unsafe { SetWindowPlacement(self.handle, &self.original) })
        } else {
            Ok(())
        };
        self.detach();
        restored
    }

    fn disable_transitions(self, disabled: bool) -> Result<(), String> {
        let value = i32::from(disabled);
        let status = unsafe {
            DwmSetWindowAttribute(
                self.handle,
                DWMWA_TRANSITIONS_FORCEDISABLED as _,
                (&raw const value).cast(),
                size_of::<i32>() as _,
            )
        };
        if status < 0 {
            return Err(format!(
                "Windows could not update window transitions (0x{status:08X})."
            ));
        }
        Ok(())
    }

    pub fn restore_and_measure(self, area: RECT) -> Result<Placement, String> {
        let h = self.handle;
        if !self.live() {
            return Err("Window closed. Choose another window.".into());
        }
        unsafe {
            let minimized = IsIconic(h) != 0;
            let mut placement = Placement {
                bounds: RECT::default(),
                moves: false,
                window: self,
                reset_transitions: false,
            };
            // DWM starts the restore animation before the final window bounds are applied.
            if minimized || IsZoomed(h) != 0 {
                self.disable_transitions(true)?;
                placement.reset_transitions = true;
            }
            if minimized {
                ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            // A minimized window may restore maximized, so check its new state before measuring.
            if IsZoomed(h) != 0 {
                ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            let mut outer = RECT::default();
            check(GetWindowRect(h, &mut outer))?;
            placement.bounds = aligned(area, outer, visible_bounds(h).unwrap_or(outer));
            placement.moves = EqualRect(&outer, &placement.bounds) == 0;
            Ok(placement)
        }
    }
}
