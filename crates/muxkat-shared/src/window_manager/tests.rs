use super::*;
use crate::{
    core::settings::Store,
    fake_desktop::{BOUNDS, FakeDesktop, STUCK},
};
use std::sync::Arc;

type Manager = WindowManager<FakeDesktop>;

const FIRST: u32 = 1000;
const SECOND: u32 = 2000;

fn app(name: &str) -> Arc<App> {
    App::from_path(name.into(), None)
}

/// Open frames numbered `FIRST`, `SECOND` and so on. Each lists its groups by their saved apps.
fn open_frames(desktop: &FakeDesktop, frames: &[&[&[&Arc<App>]]]) -> Manager {
    let mut settings = AppSettings::default();
    settings.groups.clear();
    let mut count = 0;
    for groups in frames {
        let ids = groups.iter().map(|apps| {
            count += 1;
            let id = settings.add_group(format!("Group {count}"));
            let saved = settings.group_mut(&id).unwrap();
            saved.apps = apps.iter().map(|app| (***app).clone()).collect();
            id
        });
        let groups = ids.collect();
        settings.frames.push(SavedFrame {
            groups,
            current: 0,
            bounds: None,
        });
    }
    settings.active_group_id = settings.groups[0].id.clone();
    let mut manager = Manager::restore(desktop.clone(), &settings, &Store::in_memory());
    for (frame, handle) in manager.frames.iter_mut().zip((FIRST..).step_by(1000)) {
        frame.handle = Some(handle);
    }
    manager
}

fn bring_to_front(manager: &mut Manager, window: u32) -> Outcome {
    manager.desktop.focused.set(Some(window));
    manager.follow_foreground().unwrap()
}

/// The groups of each frame, with the current one in brackets.
fn shown(manager: &Manager) -> Vec<Vec<String>> {
    let names = |frame: &Frame<FakeDesktop>| {
        let sessions = frame.groups.groups().iter().enumerate();
        sessions
            .map(|(i, session)| match session.group.name() {
                name if i == frame.groups.current_index() => format!("[{name}]"),
                name => name.to_string(),
            })
            .collect()
    };
    manager.frames.iter().map(names).collect()
}

fn selected(manager: &Manager, handle: u32) -> Option<u32> {
    manager.frame(handle)?.live_selected().copied()
}

#[test]
fn an_app_in_front_selects_its_tab_its_group_and_its_frame() {
    let (alpha, beta, gamma) = (app("alpha"), app("beta"), app("gamma"));
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha], &[&beta]], &[&[&gamma]]]);
    for (window, app) in [(1, &alpha), (2, &beta), (3, &gamma)] {
        desktop.open(window, app);
    }
    for connected in [false, true] {
        for (window, frame, group) in [(3, SECOND, 0), (2, FIRST, 1), (1, FIRST, 0)] {
            assert_eq!(desktop.is_in_group(window), connected);
            assert_eq!(bring_to_front(&mut manager, window), Outcome::Changed);
            assert!(desktop.is_in_group(window));
            assert_eq!(manager.last_used(), Some(frame));
            assert_eq!(selected(&manager, frame), Some(window));
            let groups = &manager.frame(frame).unwrap().groups;
            assert_eq!(groups.current_index(), group);
        }
    }
}

#[test]
fn an_app_saved_in_two_groups_stays_out_of_both() {
    let alpha = app("alpha");
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha], &[&alpha]]]);
    desktop.open(1, &alpha);
    desktop.open(2, &app("other"));
    assert_eq!(bring_to_front(&mut manager, 2), Outcome::Unchanged);
    let connects = "the tabs now connect instead of launching the app";
    assert_eq!(
        bring_to_front(&mut manager, 1),
        Outcome::Changed,
        "{connects}"
    );
    assert!(!desktop.is_in_group(1));

    manager.find_unmanaged_windows().unwrap();
    assert!(manager.has_unmanaged_window_of(&alpha));
    assert!(manager.is_unmanaged(&1) && !manager.is_unmanaged(&2));
    assert_eq!(bring_to_front(&mut manager, 1), Outcome::Unchanged);
}

#[test]
fn a_dialog_selects_the_app_it_belongs_to() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha, &beta]]]);
    desktop.open(1, &alpha);
    desktop.open(2, &beta);
    for window in [1, 2] {
        let _ = bring_to_front(&mut manager, window);
    }
    desktop.dialogs.borrow_mut().push((9, 1));
    assert_eq!(bring_to_front(&mut manager, 9), Outcome::Changed);
    assert_eq!(selected(&manager, FIRST), Some(1));
}

#[test]
fn a_new_window_goes_to_the_tab_that_launched_its_app() {
    let alpha = app("alpha");
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha], &[&alpha]]]);
    desktop.open(1, &alpha);
    manager.update(FIRST, Message::SelectTabAt(0)).unwrap();
    desktop.close(1);
    manager.retain_live();
    manager.select_group(FIRST, 1).unwrap();
    manager.update(FIRST, Message::SelectTabAt(0)).unwrap();
    manager.select_group(FIRST, 0).unwrap();
    assert!(manager.awaits_window());

    desktop.open(2, &alpha);
    assert_eq!(manager.window_opened(&2), Ok(Outcome::Changed));
    assert_eq!(shown(&manager), [["Group 1", "[Group 2]"]]);
    assert_eq!(selected(&manager, FIRST), Some(2));
}

#[test]
fn a_group_is_stored_before_its_frame_is_raised_over_the_apps_behind_it() {
    let alpha = app("alpha");
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha], &[]]]);
    desktop.open(1, &alpha);
    manager.update(FIRST, Message::SelectTabAt(0)).unwrap();
    desktop.take_log();

    manager.select_group(FIRST, 1).unwrap();
    assert_eq!(desktop.take_log(), ["store", "show 1000", "raise 1000"]);
    manager.select_group(FIRST, 0).unwrap();
    assert_eq!(desktop.take_log(), ["store", "activate 1"]);
}

#[test]
fn a_minimized_app_is_not_brought_back_when_its_frame_gets_the_focus() {
    let alpha = app("alpha");
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha]]]);
    desktop.open(1, &alpha);
    manager.update(FIRST, Message::SelectTabAt(0)).unwrap();
    desktop.take_log();

    desktop.minimized.borrow_mut().push(1);
    let _ = bring_to_front(&mut manager, FIRST);
    assert!(desktop.take_log().is_empty());
    desktop.minimized.borrow_mut().clear();
    let _ = bring_to_front(&mut manager, FIRST);
    assert_eq!(desktop.take_log(), ["activate 1"]);
}

#[test]
fn frames_that_open_at_launch_do_not_count_as_used() {
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[]], &[&[]]]);
    let last = manager.frames[0].handle.take();
    let _ = bring_to_front(&mut manager, SECOND);
    manager.frames[0].handle = last;
    assert_eq!(manager.last_used(), Some(FIRST));
    let _ = bring_to_front(&mut manager, SECOND);
    assert_eq!(manager.last_used(), Some(SECOND));
}

#[test]
fn a_rename_keeps_the_focus_where_the_user_put_it() {
    let alpha = app("alpha");
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha], &[]]]);
    desktop.open(1, &alpha);
    desktop.open(2, &app("other"));
    manager.update(FIRST, Message::SelectTabAt(0)).unwrap();
    for (front, name, focused) in [(2, "Work", 2), (FIRST, "Play", 1)] {
        manager.start_rename(FIRST, 0);
        let _ = bring_to_front(&mut manager, FIRST);
        assert_eq!(
            desktop.focused.get(),
            Some(FIRST),
            "the field has the keyboard"
        );
        desktop.focused.set(Some(front));
        manager.rename_group(FIRST, Some(name.into())).unwrap();
        assert_eq!(desktop.focused.get(), Some(focused));
        assert_eq!(manager.frames[0].groups.groups()[0].group.name(), name);
        assert_eq!(manager.frames[0].renaming, None);
    }
}

#[test]
fn settings_open_in_one_group_only() {
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[]], &[&[]]]);
    for (frame, expected) in [(FIRST, [true, false]), (SECOND, [false, true])] {
        manager.update(frame, Message::OpenSettings).unwrap();
        let open: Vec<_> = manager.sessions().map(|s| s.screen.is_settings()).collect();
        assert_eq!(open, expected);
    }
}

#[test]
fn a_deleted_group_gives_all_its_windows_back() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha, &beta], &[]]]);
    desktop.open(STUCK, &alpha);
    desktop.open(2, &beta);
    for tab in [0, 1] {
        manager.update(FIRST, Message::SelectTabAt(tab)).unwrap();
    }
    desktop.take_log();

    let mut settings = manager.settings().unwrap().clone();
    let first = settings.groups[0].id.clone();
    assert!(settings.delete_group(&first));
    let applied = manager.apply_settings(FIRST, &settings);
    assert_eq!(applied, Err("stuck".into()));
    let log = desktop.take_log();
    assert!(
        log.ends_with(&["release 666".into(), "release 2".into()]),
        "{log:?}"
    );
    assert_eq!(shown(&manager), [["[Group 2]"]]);
}

#[test]
fn a_group_dropped_outside_moves_its_frame_or_gets_a_new_one_of_the_same_size() {
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[], &[]]]);
    let point = ScreenPoint { x: 5, y: 6 };
    manager.update(FIRST, Message::OpenAppPicker).unwrap();
    manager
        .drop_group(FIRST, 0, DropTarget::Desktop(point))
        .unwrap();
    assert_eq!(shown(&manager), [["[Group 2]"], ["[Group 1]"]]);
    assert!(
        manager.frames[1]
            .groups
            .current()
            .unwrap()
            .screen
            .is_group()
    );
    let opening = Opening::Under {
        point,
        width: BOUNDS.right - BOUNDS.left,
        height: BOUNDS.bottom - BOUNDS.top,
    };
    assert_eq!(manager.frames[1].opening, opening);

    desktop.take_log();
    manager
        .drop_group(FIRST, 0, DropTarget::Desktop(point))
        .unwrap();
    assert_eq!(desktop.take_log(), ["move 1000 under 5,6"]);
    assert_eq!(manager.frames.len(), 2);
}

#[test]
fn the_menu_offers_only_what_the_groups_allow() {
    let desktop = FakeDesktop::default();
    let enabled = |frames: &[&[&[&Arc<App>]]]| {
        let menu = open_frames(&desktop, frames).group_menu(FIRST);
        let enabled = menu.iter().filter(|item| item.enabled);
        enabled.map(|item| item.action).collect::<Vec<_>>()
    };
    use GroupMenuAction::*;
    assert_eq!(enabled(&[&[&[]]]), [Rename]);
    assert_eq!(enabled(&[&[&[]], &[&[]]]), [Rename, Close]);
    assert_eq!(enabled(&[&[&[], &[]]]), [Rename, MoveToNewWindow, Close]);
}

#[test]
fn closing_a_group_keeps_it_saved_and_the_last_one_open() {
    let alpha = app("alpha");
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha]], &[&[]]]);
    desktop.open(1, &alpha);
    manager.update(FIRST, Message::SelectTabAt(0)).unwrap();

    let previous = manager.clone();
    let closed = manager.navigate(FIRST, Nav::CloseGroup(0));
    assert_eq!(closed, Ok(Outcome::Changed));
    assert!(!desktop.is_in_group(1));
    assert_eq!(manager.settle(&previous), (vec![FIRST], Ok(())));
    assert_eq!(shown(&manager), [["[Group 2]"]]);
    assert_eq!(manager.settings().unwrap().groups.len(), 2);

    let closed = manager.navigate(SECOND, Nav::CloseGroup(0));
    assert_eq!(closed, Ok(Outcome::Unchanged));
    assert_eq!(shown(&manager), [["[Group 2]"]]);
}

#[test]
fn a_new_group_opens_beside_the_current_one_and_survives_a_restart() {
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[], &[]], &[&[]]]);
    let previous = manager.clone();
    let added = manager.navigate(FIRST, Nav::NewGroup);
    assert_eq!(added, Ok(Outcome::Changed));
    let expected = [vec!["Group 1", "[Group 4]", "Group 2"], vec!["[Group 3]"]];
    assert_eq!(shown(&manager), expected);
    assert!(
        manager.frames[0]
            .groups
            .current()
            .unwrap()
            .screen
            .picker()
            .is_some()
    );

    assert_eq!(manager.settle(&previous), (vec![], Ok(())));
    let settings = manager.settings().unwrap();
    let reopened = Manager::restore(desktop.clone(), settings, &Store::in_memory());
    assert_eq!(shown(&reopened), expected);
    assert_eq!(reopened.frames[0].opening, Opening::Saved(BOUNDS));
    assert_eq!(reopened.last_used, Some(reopened.frames[0].id));
}

#[test]
fn hiding_minimizes_every_app_and_showing_ends_with_the_frame_used_last() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha], &[&beta]], &[&[]]]);
    for (window, app) in [(1, &alpha), (2, &beta)] {
        desktop.open(window, app);
        let _ = bring_to_front(&mut manager, window);
    }
    desktop.take_log();

    manager.toggle_visibility();
    assert!(!manager.is_visible());
    let hidden = ["hide 1000", "minimize 1", "minimize 2", "hide 2000"];
    assert_eq!(desktop.take_log(), hidden);
    manager.toggle_visibility();
    assert!(manager.is_visible());
    assert_eq!(desktop.take_log(), ["show 2000", "show 1000"]);
}

#[test]
fn settling_drops_closed_windows_and_scrolls_to_a_newly_selected_tab() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let desktop = FakeDesktop::default();
    let mut manager = open_frames(&desktop, &[&[&[&alpha, &beta]]]);
    desktop.open(1, &alpha);
    desktop.open(2, &beta);
    let reveal = |manager: &Manager| manager.frames[0].reveal.take();
    for (tab, expected) in [(0, Some(0)), (1, Some(1)), (1, None)] {
        let previous = manager.clone();
        manager.update(FIRST, Message::SelectTabAt(tab)).unwrap();
        assert_eq!(manager.settle(&previous), (vec![], Ok(())));
        assert_eq!(reveal(&manager), expected);
    }
    desktop.close(2);
    let previous = manager.clone();
    assert_eq!(manager.settle(&previous), (vec![], Ok(())));
    assert!(!manager.has_member(&2) && manager.has_live_member(&1));
}
