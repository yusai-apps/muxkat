//! How the parts of a frame look, wherever they are drawn. Sizes that place them are in `layout`.
use crate::ui::{
    rendering::{FontWeight, TextAlign, TextStyle},
    theme::Palette,
};

pub const ADD_APP_LABEL: &str = "Add an app";
/// The rounding of a button in the title bar.
pub const BUTTON_RADIUS: f32 = 8.0;
pub const ROW_RADIUS: f32 = 8.0;
pub const PANEL_RADIUS: f32 = 12.0;
pub const CLOSED_ICON_OPACITY: f32 = 0.4;
pub const MENU_SYMBOL_SIZE: f32 = 15.0;
pub const ADD_APP_SYMBOL_SIZE: f32 = 13.0;
pub const SETTINGS_SYMBOL_SIZE: f32 = 18.0;
/// Of the symbol in place of an app icon that is missing or not loaded yet.
pub const DEFAULT_APP_SYMBOL_SIZE: f32 = 20.0;

pub fn row_name(is_open: bool, pal: Palette) -> TextStyle {
    let color = if is_open { pal.text } else { pal.muted };
    TextStyle::ui(13.0, FontWeight::SemiBold, color, TextAlign::Left)
}

/// The smaller line under the name.
pub fn row_detail(pal: Palette) -> TextStyle {
    TextStyle::ui(11.0, FontWeight::Regular, pal.muted, TextAlign::Left)
}

pub fn row_shortcut(pal: Palette) -> TextStyle {
    TextStyle::ui(11.0, FontWeight::Regular, pal.muted, TextAlign::Right)
}

pub fn empty_title(pal: Palette) -> TextStyle {
    TextStyle::ui(22.0, FontWeight::SemiBold, pal.text, TextAlign::Center)
}

pub fn empty_hint(pal: Palette) -> TextStyle {
    TextStyle::ui(13.0, FontWeight::Regular, pal.muted, TextAlign::Center)
}
