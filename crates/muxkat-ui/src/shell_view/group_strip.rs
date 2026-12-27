use super::{
    ShellView,
    elements::{place, symbol},
};
use crate::{backend::Event, text::color};
use gpui::{
    Div, InteractiveElement, MouseButton, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};
use gpui_kit::component::input::Input;
use muxkat_shared::ui::{
    geometry::Rect,
    layout::GroupStripLayout,
    rendering::Symbol,
    theme::Palette,
    views::shell::{Nav, look},
};

const TAB_RADIUS: f32 = 10.0;

impl ShellView {
    pub(super) fn group_strip(&self, title: Rect, pal: Palette) -> Div {
        let groups = self.backend.groups();
        let layout = GroupStripLayout::compute(title, groups.names.len());
        let last = groups.names.len().saturating_sub(1);
        let current = layout.tabs.get(groups.current).copied();
        let flares = current
            .filter(|_| groups.dragged != Some(groups.current))
            .map(|tab| [flare(tab, false, pal), flare(tab, true, pal)]);
        let tabs = groups.names.iter().zip(&layout.tabs).enumerate();
        let tabs = tabs.map(|(i, (name, &rect))| {
            let current = i == groups.current;
            let backend = self.backend.clone();
            let closer = self.backend.clone();
            let room_to_close = current && groups.names.len() > 1 && rect.width >= 72.0;
            let ends_with_line = !current && i != last && i + 1 != groups.current;
            let hover_group = SharedString::from(format!("group-tab-{i}"));
            place(rect).child(
                self.nav_button(("group", i), Nav::Group(i))
                    .group(hover_group.clone())
                    .relative()
                    .size_full()
                    .justify_start()
                    .gap(px(4.0))
                    .pl(px(14.0))
                    .pr(px(if room_to_close { 8.0 } else { 14.0 }))
                    .rounded_t(px(TAB_RADIUS))
                    .text_size(px(12.0))
                    .map(|tab| {
                        if current {
                            tab.bg(color(pal.bg)).text_color(color(pal.text))
                        } else {
                            tab.text_color(color(pal.muted)).child(
                                div()
                                    .absolute()
                                    .inset(px(4.0))
                                    .rounded(px(7.0))
                                    .group_hover(hover_group, |s| s.bg(color(pal.card_hover))),
                            )
                        }
                    })
                    .when(ends_with_line, |tab| {
                        tab.child(
                            div()
                                .absolute()
                                .right_0()
                                .top(px(11.0))
                                .w(px(1.0))
                                .h(px(14.0))
                                .bg(color(pal.title_bar.mix(pal.muted, 0.4))),
                        )
                    })
                    .when(groups.dragged == Some(i), |tab| tab.opacity(0.4))
                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                        backend.send(Event::GroupPressed(i));
                    })
                    .on_mouse_down(MouseButton::Middle, move |_, _, _| {
                        closer.send(Event::Click(Nav::CloseGroup(i)));
                    })
                    .child(if groups.renaming == Some(i) {
                        div()
                            .flex_1()
                            .min_w_0()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(Input::new(&self.name).appearance(false).px_0())
                    } else {
                        div().flex_1().min_w_0().truncate().child(name.clone())
                    })
                    .when(room_to_close, |tab| {
                        tab.child(
                            self.nav_button(("close-group", i), Nav::CloseGroup(i))
                                .size(px(20.0))
                                .rounded(px(5.0))
                                .hover(|s| s.bg(color(pal.card_hover)))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(symbol(Symbol::WindowClose, 8.0, pal.muted)),
                        )
                    }),
            )
        });
        let marker = groups.drop_gap.map(|gap| {
            place(Rect::new(
                layout.gap_x(gap) - 1.0,
                layout.add.top(),
                2.0,
                layout.add.height,
            ))
            .debug_selector(|| "DropGap".into())
            .rounded(px(1.0))
            .bg(color(pal.accent))
        });
        div()
            .absolute()
            .top_0()
            .left_0()
            .children(flares.into_iter().flatten())
            .children(tabs)
            .child(
                place(layout.add).child(
                    self.nav_button("new-group", Nav::NewGroup)
                        .size_full()
                        .rounded(px(look::BUTTON_RADIUS))
                        .hover(|s| s.bg(color(pal.card_hover)))
                        .child(symbol(Symbol::AddApp, 11.0, pal.muted)),
                ),
            )
            .children(marker)
    }
}

/// The curve that joins a tab to the frame below it, cut out by a circle of the title bar's color.
fn flare(tab: Rect, right: bool, pal: Palette) -> Div {
    // Scales such as 125% put the tab's edge between pixels, which would show as a gap.
    let overlap = 1.0;
    let (left, circle) = if right {
        (tab.right() - overlap, overlap)
    } else {
        (tab.left() - TAB_RADIUS, -TAB_RADIUS)
    };
    place(Rect::new(
        left,
        tab.bottom() - TAB_RADIUS,
        TAB_RADIUS + overlap,
        TAB_RADIUS,
    ))
    .overflow_hidden()
    .bg(color(pal.bg))
    .child(
        div()
            .absolute()
            .top(px(-TAB_RADIUS))
            .left(px(circle))
            .size(px(TAB_RADIUS * 2.0))
            .rounded(px(TAB_RADIUS))
            .bg(color(pal.title_bar)),
    )
}
