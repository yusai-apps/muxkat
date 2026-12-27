use super::{
    ShellView,
    elements::{place, symbol, text},
};
use crate::{
    backend::Event,
    text::{UI_FONT, color},
};
use gpui::{
    AnimationExt, AppContext, Context, Div, ElementId, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, RenderImage, SpringAnimation, SpringConfig, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::FluentBuilder, px,
};
use muxkat_shared::ui::{
    geometry::Rect,
    layout::{
        DETAIL_HEIGHT, FRAME_MARGIN, NAME_HEIGHT, ROW_GAP, ROW_ITEM_GAP, ROW_PADDING_LEFT,
        ROW_PADDING_RIGHT, TITLE_BAR_GAP, row_height, row_icon_size, sidebar_padding,
    },
    rendering::Symbol,
    theme::Palette,
    views::shell::{self, Nav, Screen, Slot, TabView, look},
};
use std::sync::Arc;

/// The tab of a dragged row, and the tab whose place it would take.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TabMove {
    from: usize,
    to: usize,
}

struct DraggedTab(usize);

/// A copy of the dragged row, under the pointer.
#[derive(Clone)]
struct DraggedRow {
    tab: TabView,
    icon: Option<Arc<RenderImage>>,
    width: f32,
    compact: bool,
    palette: Palette,
}

impl Render for DraggedRow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (compact, pal) = (self.compact, self.palette);
        row_contents(&self.tab, self.icon.clone(), compact, pal)
            .w(px(self.width))
            .font_family(UI_FONT)
            .bg(color(pal.card_hover))
            .border_1()
            .border_color(color(pal.border))
            .shadow_md()
    }
}

/// Where a tab's row is among the children of the scrolled list, which starts with the highlight
/// and has a heading above the closed apps.
pub(super) fn row_child_index(slot: Slot) -> usize {
    const HIGHLIGHT: usize = 1;
    HIGHLIGHT + usize::from(slot.is_closed) + slot.position
}

const fn heading_height(compact: bool) -> f32 {
    if compact { 13.0 } else { 34.0 }
}

/// The distance from the top of the list.
fn row_top(slot: Slot, compact: bool) -> f32 {
    let heading = if slot.is_closed {
        heading_height(compact) + ROW_GAP
    } else {
        0.0
    };
    slot.position as f32 * (row_height(compact) + ROW_GAP) + heading
}

/// The tab with the row closest to `y`. Open apps and closed ones each stay among themselves.
fn drop_target(model: &shell::View, from: usize, y: f32) -> Option<usize> {
    let compact = model.compact_sidebar;
    let is_closed = model.slot(from)?.is_closed;
    let slots = (0..model.tabs.len()).filter_map(|i| Some((i, model.slot(i)?)));
    let distance = |slot| (row_top(slot, compact) + row_height(compact) * 0.5 - y).abs();
    slots
        .filter(|(_, slot)| slot.is_closed == is_closed)
        .min_by(|(_, a), (_, b)| distance(*a).total_cmp(&distance(*b)))
        .map(|(tab, _)| tab)
}

impl ShellView {
    pub(super) fn sidebar(
        &self,
        bounds: Rect,
        model: &shell::View,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        place(bounds)
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .px(px(sidebar_padding(model.compact_sidebar)))
            .pt(px(TITLE_BAR_GAP))
            .pb(px(FRAME_MARGIN))
            .child(self.tab_list(bounds, model, pal, cx))
            .child(self.sidebar_footer(model, pal))
    }

    fn move_to(&self, from: usize, pointer: gpui::Point<Pixels>) -> Option<TabMove> {
        let list = self.rows.bounds();
        let y = pointer.y - list.top() - self.rows.offset().y;
        let to = list
            .contains(&pointer)
            .then(|| drop_target(&self.backend.shell(), from, y.into()))??;
        Some(TabMove { from, to })
    }

    fn tab_list(
        &self,
        bounds: Rect,
        model: &shell::View,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let compact = model.compact_sidebar;
        let width = bounds.width - sidebar_padding(compact) * 2.0;
        let active = model.active_row();
        let rows = |is_open: bool| {
            let tabs = model.tabs.iter().enumerate();
            tabs.filter(move |(_, tab)| tab.is_open == is_open)
                .map(move |(i, tab)| {
                    let is_active = active == Some(Nav::Tab(i));
                    self.tab_row(i, tab, is_active, width, compact, pal)
                })
        };
        let any_closed = model.tabs.iter().any(|tab| !tab.is_open);
        div()
            .id("rows")
            .relative()
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .overflow_y_scroll()
            .track_scroll(&self.rows)
            .on_drag_move(
                cx.listener(|this, event: &gpui::DragMoveEvent<DraggedTab>, _, cx| {
                    let next = this.move_to(event.drag(cx).0, event.event.position);
                    if next != this.tab_move {
                        this.tab_move = next;
                        cx.notify();
                    }
                }),
            )
            .on_drop(cx.listener(|this, dragged: &DraggedTab, window, _| {
                let Some(TabMove { from, to }) = this.move_to(dragged.0, window.mouse_position())
                else {
                    return;
                };
                this.backend.send(if from == to {
                    // A click that slipped a little counts as a drag for GPUI.
                    Event::Click(Nav::Tab(from))
                } else {
                    Event::TabMoved { from, to }
                });
            }))
            .child(active_tab_highlight(model, pal))
            .children(rows(true))
            .children(any_closed.then(|| closed_heading(compact, pal)))
            .children(rows(false))
            .children(self.tab_move.and_then(|tab| drop_line(tab, model, pal)))
    }

    fn sidebar_footer(&self, model: &shell::View, pal: Palette) -> Div {
        let compact = model.compact_sidebar;
        let is_active = model.active_row() == Some(Nav::AddApp);
        let add = self
            .sidebar_button("add-app", Nav::AddApp, is_active, compact, pal)
            .map(|button| align_row(button, compact))
            .child(icon_box(compact).child(symbol(
                Symbol::AddApp,
                look::ADD_APP_SYMBOL_SIZE,
                pal.text,
            )))
            .when(!compact, |button| {
                button
                    .flex_1()
                    .child(text(look::ADD_APP_LABEL, look::row_name(true, pal)))
            });
        let is_active = model.screen == Screen::Settings;
        let settings = self
            .sidebar_button("settings", Nav::Settings, is_active, compact, pal)
            .when(!compact, |button| button.w(px(row_height(compact))))
            .child(symbol(
                Symbol::Settings,
                look::SETTINGS_SYMBOL_SIZE,
                pal.text,
            ));
        div()
            .flex_none()
            .flex()
            .when(compact, |footer| footer.flex_col())
            .gap(px(ROW_GAP))
            .child(add)
            .child(settings)
    }

    fn sidebar_button(
        &self,
        id: impl Into<ElementId>,
        nav: Nav,
        is_active: bool,
        compact: bool,
        pal: Palette,
    ) -> Stateful<Div> {
        self.nav_button(id, nav)
            .h(px(row_height(compact)))
            .rounded(px(look::ROW_RADIUS))
            .map(|button| {
                if is_active {
                    button.bg(color(pal.card_selected))
                } else {
                    button.hover(|s| s.bg(color(pal.card_hover)))
                }
            })
    }

    /// The active row has no background of its own, because `active_tab_highlight` is behind it.
    fn tab_row(
        &self,
        index: usize,
        tab: &TabView,
        is_active: bool,
        width: f32,
        compact: bool,
        pal: Palette,
    ) -> Stateful<Div> {
        let icon = tab.icon.and_then(|id| self.backend.icon(id));
        let copy = DraggedRow {
            tab: tab.clone(),
            icon: icon.clone(),
            width,
            compact,
            palette: pal,
        };
        let is_dragged = self.tab_move.is_some_and(|tab| tab.from == index);
        self.nav_button(("tab", index), Nav::Tab(index))
            .relative()
            .w_full()
            .rounded(px(look::ROW_RADIUS))
            .when(!is_active, |row| row.hover(|s| s.bg(color(pal.card_hover))))
            .when(is_dragged, |row| row.opacity(0.4))
            .on_drag(DraggedTab(index), move |_, _, _, cx| {
                cx.new(|_| copy.clone())
            })
            .child(row_contents(tab, icon, compact, pal).w_full())
    }
}

fn row_contents(tab: &TabView, icon: Option<Arc<RenderImage>>, compact: bool, pal: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .map(|row| align_row(row, compact))
        .h(px(row_height(compact)))
        .rounded(px(look::ROW_RADIUS))
        .child(tab_icon(tab, icon, compact, pal))
        .when(!compact, |row| {
            row.child(names(tab, pal)).children(shortcut(tab, pal))
        })
}

fn tab_icon(tab: &TabView, image: Option<Arc<RenderImage>>, compact: bool, pal: Palette) -> Div {
    icon_box(compact)
        .when(!tab.is_open, |icon| icon.opacity(look::CLOSED_ICON_OPACITY))
        .map(|icon| match image {
            Some(image) => icon.child(img(image).size_full().grayscale(!tab.is_open)),
            None => icon.child(symbol(
                Symbol::DefaultApp,
                look::DEFAULT_APP_SYMBOL_SIZE,
                pal.text,
            )),
        })
}

/// The line where a dragged row would go: under the row whose place it takes when it moves down,
/// over it when it moves up.
fn drop_line(TabMove { from, to }: TabMove, model: &shell::View, pal: Palette) -> Option<Div> {
    let compact = model.compact_sidebar;
    let row = row_top(model.slot(to)?, compact);
    let gap = if to > from {
        row + row_height(compact) + ROW_GAP * 0.5
    } else {
        row - ROW_GAP * 0.5
    };
    (from != to).then(|| {
        div()
            .debug_selector(|| "RowDropLine".into())
            .absolute()
            .left_0()
            .w_full()
            .top(px((gap - 1.0).max(0.0)))
            .h(px(2.0))
            .rounded(px(1.0))
            .bg(color(pal.accent))
    })
}

/// Slides to the active tab's row. It stays in the list without one, so that rows keep their index.
fn active_tab_highlight(model: &shell::View, pal: Palette) -> impl IntoElement {
    let compact = model.compact_sidebar;
    let slot = match model.active_row() {
        Some(Nav::Tab(i)) => model.slot(i),
        _ => None,
    };
    let top = slot.map_or(0.0, |slot| row_top(slot, compact));
    div()
        .absolute()
        .left_0()
        .w_full()
        .h(px(row_height(compact)))
        .rounded(px(look::ROW_RADIUS))
        .bg(color(pal.card_selected))
        .border_1()
        .border_color(color(pal.border))
        .opacity(if slot.is_some() { 1.0 } else { 0.0 })
        .with_spring(
            ("active-row", usize::from(compact)),
            SpringAnimation::new(SpringConfig::new(420.0, 38.0, 1.0)).to(px(top)),
            |highlight, top: Pixels| highlight.top(top),
        )
}

fn closed_heading(compact: bool, pal: Palette) -> Div {
    div()
        .debug_selector(|| "Closed".into())
        .h(px(heading_height(compact)))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(10.0))
        .when(!compact, |heading| {
            heading
                .pt(px(8.0))
                .child(text("Closed", look::row_detail(pal)))
        })
        .child(div().flex_1().h(px(1.0)).bg(color(pal.border)))
}

fn align_row<E: Styled + FluentBuilder>(row: E, compact: bool) -> E {
    row.when(!compact, |row| {
        row.justify_start()
            .gap(px(ROW_ITEM_GAP))
            .pl(px(ROW_PADDING_LEFT))
            .pr(px(ROW_PADDING_RIGHT))
    })
}

fn icon_box(compact: bool) -> Div {
    div()
        .relative()
        .flex_none()
        .size(px(row_icon_size(compact)))
        .flex()
        .items_center()
        .justify_center()
}

fn names(tab: &TabView, pal: Palette) -> Div {
    let name = text(tab.name.clone(), look::row_name(tab.is_open, pal));
    let detail = tab.detail.clone().map(|detail| {
        text(detail, look::row_detail(pal))
            .truncate()
            .line_height(px(DETAIL_HEIGHT))
    });
    div()
        .flex_1()
        .min_w_0()
        .child(name.truncate().line_height(px(NAME_HEIGHT)))
        .children(detail)
}

fn shortcut(tab: &TabView, pal: Palette) -> Option<Div> {
    let shortcut = tab.shortcut.clone()?;
    Some(text(shortcut, look::row_shortcut(pal)).flex_none())
}
