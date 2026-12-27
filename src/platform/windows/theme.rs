use super::metrics::color_to_colorref;
use muxkat_shared::{core::settings::ThemeMode, ui::theme::Palette};
use std::ptr::null_mut;
use windows_sys::{
    Win32::{
        Foundation::HWND,
        Graphics::Dwm::*,
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        UI::{
            Controls::{
                MARGINS, SetWindowThemeAttribute, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWCAPTION,
                WTNCA_NODRAWICON,
            },
            WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
                SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, SystemParametersInfoW,
            },
        },
    },
    core::w,
};

fn system_prefers_light_theme() -> bool {
    let mut value: u32 = 0;
    let mut size: u32 = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    // Windows uses the light theme until the user has chosen one.
    status != 0 || value != 0
}

pub fn animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0);
    }
    enabled != 0
}

pub fn palette(mode: ThemeMode) -> Palette {
    Palette::resolve(mode, system_prefers_light_theme())
}

pub fn apply(h: HWND, mode: ThemeMode) {
    let pal = palette(mode);
    unsafe {
        // The shell uses the window text and icon for taskbar previews and Alt+Tab.
        let flags = WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON;
        let options = WTA_OPTIONS {
            dwFlags: flags,
            dwMask: flags,
        };
        SetWindowThemeAttribute(
            h,
            WTA_NONCLIENT,
            (&raw const options).cast(),
            size_of::<WTA_OPTIONS>() as _,
        );
        for (attr, value) in [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(pal.is_dark)),
            (DWMWA_CAPTION_COLOR, color_to_colorref(pal.title_bar)),
            (DWMWA_TEXT_COLOR, color_to_colorref(pal.text)),
            (DWMWA_BORDER_COLOR, color_to_colorref(pal.border)),
        ] {
            DwmSetWindowAttribute(h, attr as _, (&raw const value).cast(), 4);
        }
        // Keep a 1px DWM frame margin so Windows preserves native shadows and rounded corners
        // after WM_NCCALCSIZE removes the standard caption bar.
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 1,
            cyBottomHeight: 0,
        };
        DwmExtendFrameIntoClientArea(h, &margins);
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
