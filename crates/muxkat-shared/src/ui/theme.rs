use crate::core::settings::ThemeMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const WHITE: Self = Self::rgb(0xff, 0xff, 0xff);
    pub const BLACK: Self = Self::rgb(0x00, 0x00, 0x00);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 0xff }
    }

    pub fn mix(self, other: Self, amount: f32) -> Self {
        let channel = |a: u8, b: u8| {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * amount.clamp(0.0, 1.0)).round() as u8
        };
        Self {
            r: channel(self.r, other.r),
            g: channel(self.g, other.g),
            b: channel(self.b, other.b),
            a: channel(self.a, other.a),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub is_dark: bool,
    /// Behind the group tabs. The current tab has the color of `bg`, so it joins the frame below.
    pub title_bar: Color,
    pub bg: Color,
    pub panel: Color,
    pub card: Color,
    pub card_alt: Color,
    pub card_hover: Color,
    pub card_selected: Color,
    pub active_bg: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub track_off: Color,
    pub close_hover: Color,
    pub picker_search_bg: Color,
    pub picker_scrollbar: Color,
}

impl Palette {
    pub const fn dark() -> Self {
        Self {
            is_dark: true,
            title_bar: Color::rgb(0x14, 0x13, 0x13),
            bg: Color::rgb(0x23, 0x22, 0x22),
            panel: Color::rgb(0x1c, 0x1b, 0x1b),
            card: Color::rgb(0x29, 0x28, 0x28),
            card_alt: Color::rgb(0x34, 0x32, 0x32),
            card_hover: Color::rgb(0x32, 0x30, 0x30),
            card_selected: Color::rgb(0x36, 0x35, 0x37),
            active_bg: Color::rgb(0x3b, 0x39, 0x39),
            border: Color::rgb(0x42, 0x3f, 0x3f),
            text: Color::rgb(0xf7, 0xf5, 0xf4),
            muted: Color::rgb(0xae, 0xa9, 0xaa),
            accent: Color::rgb(0xef, 0xaa, 0x83),
            accent_text: Color::rgb(0x19, 0x18, 0x18),
            track_off: Color::rgb(0x52, 0x51, 0x51),
            close_hover: Color::rgb(0xe8, 0x11, 0x23),
            picker_search_bg: Color::rgb(0x35, 0x34, 0x34),
            picker_scrollbar: Color::rgb(0x64, 0x62, 0x62),
        }
    }

    pub const fn light() -> Self {
        Self {
            is_dark: false,
            title_bar: Color::rgb(0xde, 0xda, 0xd8),
            bg: Color::rgb(0xf3, 0xf3, 0xf3),
            panel: Color::rgb(0xff, 0xff, 0xff),
            card: Color::rgb(0xf8, 0xf6, 0xf6),
            card_alt: Color::rgb(0xf0, 0xed, 0xeb),
            card_hover: Color::rgb(0xec, 0xe8, 0xe6),
            card_selected: Color::rgb(0xff, 0xff, 0xff),
            active_bg: Color::rgb(0xec, 0xe2, 0xdc),
            border: Color::rgb(0xdc, 0xd6, 0xd4),
            text: Color::rgb(0x1e, 0x1c, 0x1c),
            muted: Color::rgb(0x68, 0x60, 0x5e),
            accent: Color::rgb(0x00, 0x67, 0xc0),
            accent_text: Color::rgb(0xff, 0xff, 0xff),
            track_off: Color::rgb(0xc4, 0xbc, 0xb8),
            close_hover: Color::rgb(0xe8, 0x11, 0x23),
            picker_search_bg: Color::rgb(0xf0, 0xed, 0xeb),
            picker_scrollbar: Color::rgb(0xc4, 0xbc, 0xb8),
        }
    }

    pub const fn resolve(mode: ThemeMode, system_prefers_light: bool) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
            ThemeMode::System => {
                if system_prefers_light {
                    Self::light()
                } else {
                    Self::dark()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_respects_mode_and_system_preference() {
        assert!(Palette::resolve(ThemeMode::Dark, true).is_dark);
        assert!(!Palette::resolve(ThemeMode::Light, false).is_dark);
        assert!(!Palette::resolve(ThemeMode::System, true).is_dark);
        assert!(Palette::resolve(ThemeMode::System, false).is_dark);
    }
}
