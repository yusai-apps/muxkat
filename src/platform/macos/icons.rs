use super::catalog::location;
use gpui::RenderImage;
use muxkat_shared::core::app::App;
use objc2::AnyThread;
use objc2_app_kit::*;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::ptr::null_mut;

const SIZE: usize = 64;

pub fn load(app: &App) -> Option<RenderImage> {
    let path = NSString::from_str(&location(app)?);
    let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
    // SAFETY: Null planes make the bitmap allocate its own.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            null_mut(),
            SIZE as isize,
            SIZE as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (SIZE * 4) as isize,
            32,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let side = SIZE as f64;
    icon.drawInRect(NSRect::new(NSPoint::ZERO, NSSize::new(side, side)));
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();

    let data = bitmap.bitmapData();
    if data.is_null() {
        return None;
    }
    // SAFETY: The bitmap was created with this many bytes and is not written any more.
    let rgba = unsafe { std::slice::from_raw_parts(data, SIZE * SIZE * 4) };
    let frame = image::Frame::new(image::RgbaImage::from_raw(
        SIZE as u32,
        SIZE as u32,
        to_straight_bgra(rgba),
    )?);
    Some(RenderImage::new(vec![frame]))
}

/// GPUI takes colors in another order than Cocoa, and not multiplied with their opacity.
fn to_straight_bgra(rgba: &[u8]) -> Vec<u8> {
    let (pixels, _) = rgba.as_chunks::<4>();
    pixels
        .iter()
        .flat_map(|&[r, g, b, a]| {
            let straight = |c: u8| match a {
                0 => 0,
                a => (u32::from(c) * 255 / u32::from(a)).min(255) as u8,
            };
            [straight(b), straight(g), straight(r), a]
        })
        .collect()
}
