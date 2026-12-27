//! Dragging a group's tab along the strip, into another frame or out of its frame.
use super::{FrameHandle, controller::refresh, frames, manager};
use crate::platform::drag::{self as mouse, Label};
use muxkat_shared::{
    ui::{layout::GroupStripLayout, theme::Palette},
    window_manager::{DropTarget, Gap, ScreenPoint},
};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Drag {
    source: FrameHandle,
    tab: usize,
    over: Option<Gap<FrameHandle>>,
}

/// What a drag changes in the tabs of one frame.
#[derive(Default)]
pub struct Preview {
    pub dragged: Option<usize>,
    pub drop_gap: Option<usize>,
}

thread_local! {
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
}

pub fn preview(frame: FrameHandle) -> Preview {
    DRAG.get().map_or_else(Preview::default, |drag| Preview {
        dragged: (drag.source == frame).then_some(drag.tab),
        drop_gap: drag
            .over
            .filter(|gap| gap.frame == frame)
            .map(|gap| gap.index),
    })
}

fn set_drag(next: Option<Drag>) {
    let previous = DRAG.replace(next);
    if previous == next {
        return;
    }
    for drag in [previous, next].into_iter().flatten() {
        refresh(drag.source);
        if let Some(gap) = drag.over {
            refresh(gap.frame);
        }
    }
}

pub fn gap_at(pointer: ScreenPoint) -> Option<Gap<FrameHandle>> {
    let (frame, point) = mouse::window_at(pointer)?;
    let count = manager::read(|manager| manager.frame(frame).map(|f| f.groups.len()))?;
    let strip = GroupStripLayout::compute(frames::layout(frame).title_bar.title, count);
    strip.bounds.contains(point).then(|| Gap {
        frame,
        index: strip.gap_at(point.x),
    })
}

/// Follows the mouse until the pressed tab is dropped. A click, or Escape, drops nothing.
pub fn run(
    frame: FrameHandle,
    tab: usize,
    name: &str,
    palette: Palette,
) -> Option<DropTarget<FrameHandle>> {
    let (start, threshold) = (mouse::pointer(), mouse::threshold());
    loop {
        if !mouse::is_button_down() || !mouse::handle_events() {
            return None;
        }
        let at = mouse::pointer();
        if (at.x - start.x).abs() > threshold.x || (at.y - start.y).abs() > threshold.y {
            break;
        }
    }
    let label = Label::show(frame, name, palette);
    let dropped = loop {
        let at = mouse::pointer();
        let over = gap_at(at);
        set_drag(Some(Drag {
            source: frame,
            tab,
            over,
        }));
        label.follow(at);
        if mouse::is_escape_down() {
            break None;
        }
        if !mouse::is_button_down() {
            break Some(over.map_or(DropTarget::Desktop(at), DropTarget::Strip));
        }
        if !mouse::handle_events() {
            break None;
        }
    };
    set_drag(None);
    dropped
}
