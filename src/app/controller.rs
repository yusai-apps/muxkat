//! Handles events one at a time against a copy of the window manager, then publishes the result.
use super::{
    AppWindow, Frame, FrameHandle, WindowManager, drag,
    events::{self, Event, UiEvent},
    frames,
    icons::icons,
    manager, palette, settings_page, start_or_quit, with_gpui,
};
use crate::platform::{self, dialogs, frame_window, hotkeys, menus, theme};
use muxkat_shared::{
    core::group::{Message, ShortcutRegistration},
    ui::views::shell::Nav,
    window_manager::{FrameId, Outcome},
};
use std::cell::Cell;

thread_local! {
    static HANDLING: Cell<bool> = const { Cell::new(false) };
}

pub fn refresh(frame: FrameHandle) {
    manager::read(|manager| {
        if let Some(ui) = manager.frame(frame).and_then(|f| f.ui.as_ref()) {
            ui.refresh();
        }
    });
}

/// Redraws the sidebars that name a tab by a title its window no longer has.
pub fn window_renamed(window: &AppWindow, title: &str) {
    manager::read(|manager| {
        let frames = manager.frames.iter();
        let outdated = frames.filter(|frame| frame.shows_old_title(window, title));
        for ui in outdated.filter_map(|frame| frame.ui.as_ref()) {
            ui.refresh();
        }
    });
}

pub fn refresh_all() {
    manager::read(|manager| {
        for ui in manager.frames.iter().filter_map(|f| f.ui.as_ref()) {
            ui.refresh();
        }
    });
}

fn navigate(frame: FrameHandle, manager: &mut WindowManager, nav: Nav) -> Result<Outcome, String> {
    match nav {
        Nav::Minimize => frame_window::minimize(frame),
        Nav::Maximize => frame_window::toggle_maximized(frame),
        Nav::Close => events::post(Event::CloseFrame(frame)),
        nav => return manager.navigate(frame, nav),
    }
    Ok(Outcome::Unchanged)
}

fn move_tab(
    frame: FrameHandle,
    manager: &mut WindowManager,
    from: usize,
    to: usize,
) -> Result<Outcome, String> {
    let session = manager.frame(frame).and_then(|f| f.groups.current());
    let Some(id) = session.and_then(|session| session.group.tab_id_at(from)) else {
        return Ok(Outcome::Unchanged);
    };
    let message = Message::MoveTab { id, position: to };
    manager.update(frame, message).map(|()| Outcome::Changed)
}

fn open_menu(frame: FrameHandle, manager: &mut WindowManager, nav: Nav) -> Result<Outcome, String> {
    match nav {
        Nav::Tab(index) => open_tab_menu(frame, manager, index),
        Nav::Group(index) => open_group_menu(frame, manager, index),
        _ => Ok(Outcome::Unchanged),
    }
}

fn open_tab_menu(
    frame: FrameHandle,
    manager: &mut WindowManager,
    index: usize,
) -> Result<Outcome, String> {
    let Some(session) = manager.frame(frame).and_then(|f| f.groups.current()) else {
        return Ok(Outcome::Unchanged);
    };
    let Some(id) = session.group.tab_id_at(index) else {
        return Ok(Outcome::Unchanged);
    };
    let action = menus::show(frame, &session.group.tab_menu(id))?;
    let message = action.and_then(|action| session.group.tab_menu_message(id, action));
    match message {
        Some(message) => manager.update(frame, message).map(|()| Outcome::Changed),
        None => Ok(Outcome::Unchanged),
    }
}

fn open_group_menu(
    frame: FrameHandle,
    manager: &mut WindowManager,
    index: usize,
) -> Result<Outcome, String> {
    match menus::show(frame, &manager.group_menu(frame))? {
        Some(action) => manager
            .choose_from_group_menu(frame, index, action, platform::drag::pointer())
            .map(|()| Outcome::Changed),
        None => Ok(Outcome::Unchanged),
    }
}

fn drag_group(
    frame: FrameHandle,
    manager: &mut WindowManager,
    index: usize,
) -> Result<Outcome, String> {
    let groups = manager.frame(frame).map(|f| f.groups.groups());
    let Some(session) = groups.and_then(|groups| groups.get(index)) else {
        return Ok(Outcome::Unchanged);
    };
    match drag::run(frame, index, session.group.name(), palette()) {
        Some(drop) => manager
            .drop_group(frame, index, drop)
            .map(|()| Outcome::Changed),
        None => Ok(Outcome::Unchanged),
    }
}

/// Reading an icon can run the system's event loop, so it happens here and never while GPUI draws.
pub fn load_tab_icons(manager: &WindowManager) {
    for tab in manager.sessions().flat_map(|session| session.group.tabs()) {
        icons().load_icon(tab.app());
    }
}

pub fn open_new_frames(manager: &WindowManager) {
    for frame in manager.frames.iter().filter(|f| f.handle.is_none()) {
        if !frame.requested.replace(true) {
            frames::open(frame.id);
        }
    }
}

/// Makes a changed copy the current window manager and brings the screen in line with it.
fn publish(previous: &WindowManager, mut manager: WindowManager) -> Result<(), String> {
    let (closed, mut result) = manager.settle(previous);
    let shortcuts = manager.wanted_shortcuts();
    if previous.wanted_shortcuts() != shortcuts {
        hotkeys::update(shortcuts);
    }
    manager.set_shortcuts(hotkeys::registered());
    load_tab_icons(&manager);
    if let Some(settings) = manager.settings()
        && previous.settings() != Some(settings)
    {
        settings_page::update_settings_if_open(settings.clone());
        if previous.settings().map(|s| s.theme) != Some(settings.theme) {
            for frame in manager.handles() {
                theme::apply(frame, settings.theme);
            }
        }
    }
    if previous.shows_settings() && !manager.shows_settings() {
        settings_page::close_if_open();
    }
    let taskbar = platform::update_taskbar(previous, &manager);
    manager::store(manager.clone());
    let open = manager.frames.iter();
    for (handle, frame) in open.filter_map(|frame| Some((frame.handle?, frame))) {
        let title = frame.title();
        if previous.by_id(frame.id).map(Frame::title) != Some(title.clone()) {
            frame_window::set_title(handle, &title);
        }
        result = result.and(frame.cover_apps());
        frames::relayout(handle);
    }
    refresh_all();
    closed.into_iter().for_each(frame_window::close);
    open_new_frames(&manager);
    result.and(taskbar)
}

/// Hands the results of an app scan to the pages that wait for one.
fn receive_catalog(manager: &mut WindowManager) -> Result<(), String> {
    let mut result = Ok(());
    let frames = manager.frames.iter_mut();
    for session in frames.flat_map(|frame| frame.groups.groups_mut()) {
        if let Some(Err(error)) = session.screen.picker().map(|picker| picker.receive()) {
            session.cancel();
            result = Err(error);
        }
    }
    result
}

fn handle_ui_event(
    frame: FrameHandle,
    manager: &mut WindowManager,
    event: UiEvent,
) -> Result<Outcome, String> {
    use muxkat_ui::Event as Ui;
    match event {
        UiEvent::Frame(Ui::Click(nav)) => return navigate(frame, manager, nav),
        UiEvent::Frame(Ui::ContextMenu(nav)) => return open_menu(frame, manager, nav),
        UiEvent::Frame(Ui::TabMoved { from, to }) => return move_tab(frame, manager, from, to),
        UiEvent::Frame(Ui::GroupPressed(index)) => {
            manager.select_group(frame, index)?;
            events::post(Event::Ui(frame, UiEvent::DragGroup(index)));
        }
        UiEvent::Frame(Ui::GroupRenamed(name)) => manager.rename_group(frame, name)?,
        UiEvent::Frame(Ui::Background) => manager.focus_selected(frame)?,
        UiEvent::DragGroup(index) => return drag_group(frame, manager, index),
        UiEvent::Picker(message) => manager.with_current_group(frame, |platform, session| {
            session.handle_picker(platform, message)
        })?,
        UiEvent::Settings(message) => {
            return match settings_page::handle_action(frame, message)? {
                Some(settings) => manager
                    .apply_settings(frame, &settings)
                    .map(|()| Outcome::Changed),
                None => Ok(Outcome::Unchanged),
            };
        }
        UiEvent::Cancel => manager.with_current_group(frame, |platform, session| {
            if session.can_cancel() {
                session.update(platform, Message::Cancel)
            } else {
                Ok(())
            }
        })?,
    }
    Ok(Outcome::Changed)
}

fn handle(manager: &mut WindowManager, event: Event) -> Result<Outcome, String> {
    match event {
        Event::Ui(frame, event) => return handle_ui_event(frame, manager, event),
        Event::FrameOpened => {
            let Some(opened) = frames::take_opened() else {
                return Ok(Outcome::Unchanged);
            };
            let id = opened.id;
            if let Err(error) = frames::attach(manager, opened) {
                manager.discard_frame(id)?;
                if manager.frames.is_empty() {
                    events::post(Event::Quit);
                }
                return Err(error);
            }
        }
        Event::CloseFrame(frame) => manager.close_frame(frame)?,
        Event::FrameClicked(frame) => manager.focus_selected(frame)?,
        Event::OpenSettings => {
            if let Some(frame) = manager.last_used() {
                manager.update(frame, Message::OpenSettings)?;
            }
        }
        Event::Shortcut(tab) if tab < ShortcutRegistration::SLOT_COUNT => {
            if let Some(frame) = manager.last_used() {
                manager.update(frame, Message::SelectTabAt(tab))?;
            }
        }
        Event::CatalogChanged => {
            let result = receive_catalog(manager);
            refresh_all();
            return result.map(|()| Outcome::Unchanged);
        }
        Event::AppWindowMoved(window) => {
            let frames = manager.frames.iter();
            let frames = frames.filter(|frame| frame.has_live_member(&window));
            frames.filter_map(|f| f.handle).for_each(frames::relayout);
            return Ok(Outcome::Unchanged);
        }
        Event::FocusChanged => return manager.follow_foreground(),
        Event::LayoutFailed => {
            return frames::take_layout_error().map_or(Ok(Outcome::Unchanged), Err);
        }
        Event::ToggleVisibility => manager.toggle_visibility(),
        Event::Reopened => match manager.last_used() {
            Some(frame) if manager.is_visible() => manager.present(frame)?,
            _ => manager.toggle_visibility(),
        },
        Event::AppWindowGone => {}
        Event::AppWindowShown(window) => return manager.window_opened(&window),
        Event::Shortcut(_) | Event::Started | Event::Quit => return Ok(Outcome::Unchanged),
    }
    Ok(Outcome::Changed)
}

fn closes_the_last_frame(event: &Event, manager: &WindowManager) -> bool {
    match event {
        Event::CloseFrame(frame) => {
            manager.frames.len() == 1 && manager.frames[0].handle == Some(*frame)
        }
        _ => false,
    }
}

/// Dialogs, menus and tab drags run the system's event loop, and a nested change would be
/// overwritten when the outer one publishes. So nested input is dropped and every report of a
/// change waits.
pub(super) fn dispatch(event: Event) {
    if HANDLING.replace(true) {
        if !event.is_input() {
            events::hold(event);
        }
        return;
    }
    if event == Event::Started {
        if start_or_quit() {
            HANDLING.set(false);
            events::deliver_held();
        }
        return;
    }
    let previous = manager::snapshot();
    if event == Event::Quit || closes_the_last_frame(&event, &previous) {
        // HANDLING stays set so that nothing runs against the released groups.
        shut_down(previous);
        return;
    }
    // Publishing lays out the frames again, and an error from that would repeat forever.
    let may_publish = event != Event::LayoutFailed;
    let mut manager = previous.clone();
    let handled = handle(&mut manager, event);
    // A step that failed halfway may have changed the window manager already.
    let outcome = handled.as_ref().copied().unwrap_or(Outcome::Changed);
    let mut errors: Vec<_> = handled.err().into_iter().collect();
    if outcome == Outcome::Changed && may_publish {
        errors.extend(publish(&previous, manager).err());
    }
    for error in errors {
        dialogs::alert(manager::read(WindowManager::last_used), &error);
    }
    HANDLING.set(false);
    events::deliver_held();
}

fn shut_down(mut manager: WindowManager) {
    let owner = manager.last_used();
    let mut results = vec![manager.save_frames()];
    settings_page::close_if_open();
    platform::stop_listening();
    manager::store(WindowManager::default());
    let nothing = WindowManager::default();
    results.push(platform::update_taskbar(&manager, &nothing));
    let handles: Vec<_> = manager.handles().collect();
    let frames = frame_ids(&manager).into_iter();
    results.extend(frames.map(|id| manager.discard_frame(id)));
    for error in results.into_iter().filter_map(Result::err) {
        dialogs::alert(owner, &error);
    }
    platform::stop();
    handles.into_iter().for_each(frame_window::hide);
    with_gpui(|cx| cx.quit());
}

/// Does what is left of `shut_down` when the system ends the app without closing its frames. The
/// process is about to end, so an error has nowhere to go.
pub(super) fn finish_before_exit() {
    let mut manager = manager::snapshot();
    let _ = manager.save_frames();
    if platform::APPS_OUTLIVE_EXIT {
        manager::store(WindowManager::default());
        for id in frame_ids(&manager) {
            let _ = manager.discard_frame(id);
        }
    }
}

fn frame_ids(manager: &WindowManager) -> Vec<FrameId> {
    manager.frames.iter().map(|frame| frame.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_reported_during_a_dialog_wait_and_shortcuts_are_dropped() {
        HANDLING.set(true);
        for event in [
            Event::FocusChanged,
            Event::Shortcut(0),
            Event::FrameOpened,
            Event::FocusChanged,
            Event::FrameOpened,
        ] {
            dispatch(event);
        }
        assert_eq!(
            events::take_held(),
            [Event::FocusChanged, Event::FrameOpened, Event::FrameOpened]
        );
    }
}
