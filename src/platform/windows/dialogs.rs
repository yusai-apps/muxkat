use super::win32::{until_nul, wide};
use muxkat_shared::core::branding;
use std::ptr::null_mut;
use windows_sys::{
    Win32::{
        Foundation::HWND,
        UI::{
            Controls::Dialogs::{
                CommDlgExtendedError, GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
                OFN_PATHMUSTEXIST, OPENFILENAMEW,
            },
            WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW},
        },
    },
    core::w,
};

pub fn alert(owner: Option<HWND>, s: &str) {
    unsafe {
        MessageBoxW(
            owner.unwrap_or(null_mut()),
            wide(s).as_ptr(),
            wide(branding::APP_NAME).as_ptr(),
            MB_ICONWARNING,
        );
    }
}

pub fn confirm(h: HWND, question: &str) -> bool {
    unsafe {
        MessageBoxW(
            h,
            wide(question).as_ptr(),
            wide(branding::APP_NAME).as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}

pub fn pick_executable(h: HWND) -> Result<Option<String>, String> {
    unsafe {
        let mut buf = vec![0u16; 32768];
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as _,
            hwndOwner: h,
            lpstrFilter: w!("Applications (*.exe)\0*.exe\0"),
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as _,
            Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
            ..Default::default()
        };
        if GetOpenFileNameW(&mut dialog) == 0 {
            return match CommDlgExtendedError() {
                0 => Ok(None),
                code => Err(format!("Could not open file picker ({code}).")),
            };
        }
        let path = until_nul(&buf);
        if !path.to_ascii_lowercase().ends_with(".exe") {
            return Err("Choose an .exe file.".into());
        }
        Ok(Some(path))
    }
}
