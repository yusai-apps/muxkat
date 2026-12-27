use super::frame_window;
use muxkat_shared::{
    core::settings::ThemeMode,
    ui::theme::{Color, Palette},
};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::*;

pub fn ns_color(c: Color) -> Retained<NSColor> {
    let part = |value: u8| f64::from(value) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(c.r), part(c.g), part(c.b), part(c.a))
}

pub fn animations_enabled() -> bool {
    !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

fn system_prefers_light_theme() -> bool {
    MainThreadMarker::new().is_some_and(|mtm| {
        let appearance = NSApplication::sharedApplication(mtm).effectiveAppearance();
        !appearance.name().to_string().contains("Dark")
    })
}

pub fn palette(mode: ThemeMode) -> Palette {
    Palette::resolve(mode, system_prefers_light_theme())
}

pub fn appearance(palette: Palette) -> Option<Retained<NSAppearance>> {
    let name = if palette.is_dark {
        unsafe { NSAppearanceNameDarkAqua }
    } else {
        unsafe { NSAppearanceNameAqua }
    };
    NSAppearance::appearanceNamed(name)
}

pub fn apply(h: frame_window::Handle, mode: ThemeMode) {
    frame_window::apply_theme(h, palette(mode), mode == ThemeMode::System);
}
