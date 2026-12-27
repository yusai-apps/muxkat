use super::{
    ShellView,
    elements::{place, symbol},
};
use crate::{symbols, text::color};
use gpui::{Div, InteractiveElement, ParentElement, SharedString, Styled, px};
use muxkat_shared::ui::{
    layout::{CaptionButtons, TitleBarLayout},
    rendering::Symbol,
    theme::{Color, Palette},
    views::shell::{Nav, look},
};

const CAPTION_SYMBOL_SIZE: f32 = 10.0;

impl ShellView {
    pub(super) fn title_bar(&self, layout: &TitleBarLayout, maximized: bool, pal: Palette) -> Div {
        let buttons = layout.caption_buttons.as_ref();
        place(layout.bounds)
            .bg(color(pal.title_bar))
            .child(
                place(layout.toggle_sidebar).child(
                    self.nav_button("toggle-sidebar", Nav::ToggleSidebar)
                        .size_full()
                        .rounded(px(look::BUTTON_RADIUS))
                        .hover(|s| s.bg(color(pal.card_hover)))
                        .child(symbol(Symbol::Menu, look::MENU_SYMBOL_SIZE, pal.text)),
                ),
            )
            .children(
                buttons
                    .into_iter()
                    .flat_map(|buttons| self.caption_buttons(buttons, maximized, pal)),
            )
    }

    fn caption_buttons(&self, buttons: &CaptionButtons, maximized: bool, pal: Palette) -> [Div; 3] {
        let maximize = if maximized {
            Symbol::WindowRestore
        } else {
            Symbol::WindowMaximize
        };
        [
            (Nav::Minimize, buttons.minimize, Symbol::WindowMinimize),
            (Nav::Maximize, buttons.maximize, maximize),
            (Nav::Close, buttons.close, Symbol::WindowClose),
        ]
        .map(|(nav, bounds, symbol)| {
            let (hover_bg, hover_text) = match nav {
                Nav::Close => (pal.close_hover, Color::WHITE),
                _ => (pal.card_hover, pal.text),
            };
            place(bounds).child(
                self.nav_button(SharedString::from(format!("{nav:?}")), nav)
                    .size_full()
                    .text_color(color(pal.text))
                    .hover(|s| s.bg(color(hover_bg)).text_color(color(hover_text)))
                    .child(symbols::symbol(symbol, CAPTION_SYMBOL_SIZE)),
            )
        })
    }
}
