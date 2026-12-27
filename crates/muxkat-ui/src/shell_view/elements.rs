use super::ShellView;
use crate::{
    backend::Event,
    symbols,
    text::{color, weight},
};
use gpui::{
    Div, ElementId, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use muxkat_shared::ui::{
    geometry::Rect,
    rendering::{Symbol, TextStyle},
    theme::Color,
    views::shell::Nav,
};

pub(super) fn place(rect: Rect) -> Div {
    div()
        .absolute()
        .left(px(rect.left()))
        .top(px(rect.top()))
        .w(px(rect.width))
        .h(px(rect.height))
}

pub(super) fn symbol(symbol: Symbol, size: f32, c: Color) -> Div {
    div()
        .text_color(color(c))
        .child(symbols::symbol(symbol, size))
}

/// The alignment of `style` is left to the parent.
pub(super) fn text(text: impl Into<SharedString>, style: TextStyle) -> Div {
    div()
        .text_size(px(style.size))
        .font_weight(weight(style.weight))
        .text_color(color(style.color))
        .child(text.into())
}

impl ShellView {
    pub(super) fn nav_button(&self, id: impl Into<ElementId>, nav: Nav) -> Stateful<Div> {
        let backend = self.backend.clone();
        let menu = self.backend.clone();
        div()
            .id(id)
            .debug_selector(|| format!("{nav:?}"))
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                backend.send(Event::Click(nav));
            })
            .when(matches!(nav, Nav::Tab(_) | Nav::Group(_)), |tab| {
                tab.on_mouse_up(MouseButton::Right, move |_, _, _| {
                    menu.send(Event::ContextMenu(nav));
                })
            })
    }
}
