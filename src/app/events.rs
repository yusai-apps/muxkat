//! Everything that can change the window manager. Events wait in line, because they are posted from
//! inside GPUI and from system callbacks, where a dialog or a moving window would re-enter both.
use super::{AppWindow, FrameHandle, controller};
use crate::platform;
use muxkat_shared::ui::views::{picker as picker_view, settings_page as settings_view};
use std::{cell::RefCell, collections::VecDeque};

#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    Frame(muxkat_ui::Event),
    DragGroup(usize),
    Picker(picker_view::Message),
    Settings(settings_view::Message),
    Cancel,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Started,
    Ui(FrameHandle, UiEvent),
    FrameOpened,
    FrameClicked(FrameHandle),
    CloseFrame(FrameHandle),
    LayoutFailed,
    FocusChanged,
    AppWindowShown(AppWindow),
    AppWindowGone,
    AppWindowMoved(AppWindow),
    CatalogChanged,
    Shortcut(usize),
    ToggleVisibility,
    OpenSettings,
    Reopened,
    Quit,
}

impl Event {
    pub(super) fn is_user_request(&self) -> bool {
        matches!(
            self,
            Self::Ui(..)
                | Self::Shortcut(_)
                | Self::ToggleVisibility
                | Self::OpenSettings
                | Self::Reopened
        )
    }
}

thread_local! {
    static POSTED: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static HELD: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

pub fn post(event: Event) {
    POSTED.with_borrow_mut(|events| events.push_back(event));
    platform::wake();
}

/// Each event that these post wakes the event loop again, which lets the user's input in between.
pub fn deliver() {
    for _ in 0..POSTED.with_borrow(VecDeque::len) {
        if let Some(event) = POSTED.with_borrow_mut(VecDeque::pop_front) {
            receive(event);
        }
    }
}

pub fn receive(event: Event) {
    // The system runs its event loop while it moves or resizes a frame, and handing another window
    // the focus would cancel that.
    if platform::is_moving_frame() {
        hold(event);
    } else {
        controller::dispatch(event);
    }
}

pub(super) fn hold(event: Event) {
    let repeats = matches!(event, Event::Ui(..) | Event::FrameOpened);
    HELD.with_borrow_mut(|held| {
        if repeats || !held.contains(&event) {
            held.push(event);
        }
    });
}

pub fn deliver_held() {
    HELD.take().into_iter().for_each(post);
}

#[cfg(test)]
pub fn take_held() -> Vec<Event> {
    HELD.take()
}

#[cfg(test)]
pub fn take_posted() -> Option<Event> {
    POSTED.with_borrow_mut(VecDeque::pop_front)
}
