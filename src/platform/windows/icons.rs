use super::{catalog::app_destination, win32::wide};
use gpui::RenderImage;
use muxkat_shared::core::app::App;
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::Com::CoTaskMemFree,
    UI::{Shell as shell, WindowsAndMessaging::*},
};

fn extract_icon_handle(app: &App) -> HICON {
    unsafe {
        let mut info = shell::SHFILEINFOW::default();
        let mut pidl = null_mut();
        if shell::SHParseDisplayName(
            wide(&app_destination(app)).as_ptr(),
            null_mut(),
            &mut pidl,
            0,
            null_mut(),
        ) >= 0
        {
            shell::SHGetFileInfoW(
                pidl.cast(),
                0,
                &mut info,
                size_of::<shell::SHFILEINFOW>() as _,
                shell::SHGFI_ICON | shell::SHGFI_PIDL,
            );
            CoTaskMemFree(pidl.cast());
        }
        if info.hIcon.is_null()
            && let Some(path) = &app.identity.path
        {
            shell::ExtractIconExW(wide(path).as_ptr(), 0, &mut info.hIcon, null_mut(), 1);
        }
        info.hIcon
    }
}

fn icon_pixels(icon: HICON) -> Option<RenderImage> {
    unsafe {
        let mut info = ICONINFO::default();
        if GetIconInfo(icon, &mut info) == 0 {
            return None;
        }
        let read = |bitmap: HBITMAP| {
            let mut shape = BITMAP::default();
            GetObjectW(
                bitmap,
                size_of::<BITMAP>() as _,
                (&raw mut shape).cast::<c_void>(),
            );
            let (width, height) = (shape.bmWidth, shape.bmHeight);
            if width <= 0 || height <= 0 {
                return None;
            }
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as _,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bgra = vec![0u8; (width * height * 4) as usize];
            let dc = GetDC(null_mut());
            let rows = GetDIBits(
                dc,
                bitmap,
                0,
                height as _,
                bgra.as_mut_ptr().cast(),
                &mut header,
                DIB_RGB_COLORS,
            );
            ReleaseDC(null_mut(), dc);
            (rows == height).then_some((width as u32, height as u32, bgra))
        };
        let color = read(info.hbmColor);
        let mask = read(info.hbmMask);
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        let (width, height, mut bgra) = color?;
        // Icons without an alpha channel leave it zero and mark transparent pixels in the mask.
        if bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
            let transparent = mask.map(|(_, _, m)| m).unwrap_or_default();
            for (i, pixel) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let hidden = transparent.get(i * 4).is_some_and(|&m| m != 0);
                pixel[3] = if hidden { 0 } else { 255 };
            }
        }
        let frame = image::Frame::new(image::RgbaImage::from_raw(width, height, bgra)?);
        Some(RenderImage::new(vec![frame]))
    }
}

pub fn load(app: &App) -> Option<RenderImage> {
    let handle = extract_icon_handle(app);
    if handle.is_null() {
        return None;
    }
    let image = icon_pixels(handle);
    unsafe {
        DestroyIcon(handle);
    }
    image
}
