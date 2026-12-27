use super::{
    ShellView,
    elements::{place, text},
};
use crate::{backend::Page, canvas::GpuiCanvas, text::color};
use gpui::{
    Animation, AnimationExt, AnyElement, ClickEvent, Context, CursorStyle, Div, InteractiveElement,
    IntoElement, ParentElement, Pixels, ScrollDelta, StatefulInteractiveElement, Styled, canvas,
    div, ease_out_quint, px,
};
use gpui_kit::component::input::Input;
use muxkat_shared::ui::{
    geometry::{Point, Rect},
    input::{CursorKind, Hover},
    theme::Palette,
    views::shell::{self, EmptyMessage, look},
};
use std::{rc::Rc, time::Duration};

const WHEEL_LINE: f32 = 16.0;

impl ShellView {
    /// The panel behind the selected app's window, with a page or a message on it.
    pub(super) fn content(
        &self,
        bounds: Rect,
        model: &shell::View,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let page = self.backend.page();
        let message = model.empty_message().filter(|_| page.is_none());
        place(bounds)
            .debug_selector(|| "Content".into())
            .rounded(px(look::PANEL_RADIUS))
            .bg(color(pal.panel))
            .overflow_hidden()
            .children(page.map(|page| self.page(page, bounds, cx)))
            .children(message.map(|message| empty_message(message, pal)))
    }

    fn page(&self, page: Rc<dyn Page>, content: Rect, cx: &mut Context<Self>) -> AnyElement {
        let size = content.size();
        let id = page.id();
        let local = move |at: gpui::Point<Pixels>| {
            Point::new(
                f32::from(at.x) - content.left(),
                f32::from(at.y) - content.top(),
            )
        };
        let (moved, clicked, scrolled) = (page.clone(), page.clone(), page.clone());
        let search = page.search_box(size).map(|r| {
            place(r)
                .flex()
                .items_center()
                .text_color(color(self.palette.text))
                .child(Input::new(&self.search).appearance(false).px_0())
        });
        let backend = self.backend.clone();
        div()
            .id(("page", id))
            .debug_selector(|| "Page".into())
            .size_full()
            .cursor(match self.cursor {
                CursorKind::Default => CursorStyle::Arrow,
                CursorKind::Pointer => CursorStyle::PointingHand,
            })
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    let Hover { cursor, changed } =
                        moved.pointer_moved(local(event.position), size);
                    if changed || cursor != this.cursor {
                        this.cursor = cursor;
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                clicked.clicked(local(event.position()), size);
                cx.notify();
            }))
            .on_scroll(cx.listener(move |_, event: &gpui::ScrollEvent, _, cx| {
                let pixels = match event.delta {
                    ScrollDelta::Pixels(delta) => f32::from(delta.y),
                    ScrollDelta::Lines(delta) => delta.y * WHEEL_LINE,
                };
                scrolled.scrolled(pixels, size);
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        page.paint(
                            &mut GpuiCanvas::new(bounds.origin, window, cx, backend.as_ref()),
                            size,
                        )
                    },
                )
                .size_full(),
            )
            .children(search)
            .with_animation(
                ("page-in", id),
                Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                |page, progress| page.opacity(progress),
            )
            .into_any_element()
    }
}

fn empty_message(EmptyMessage { title, hint }: EmptyMessage, pal: Palette) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .child(text(title, look::empty_title(pal)))
        .child(text(hint, look::empty_hint(pal)))
}
