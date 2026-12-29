use super::*;
use crate::{
    core::settings,
    fake_desktop::{FakePlatform, STUCK},
};

type TestSession = Session<FakePlatform>;

fn app(name: &str) -> Arc<App> {
    App::from_path(name.into(), None)
}

fn session_with(apps: &[&Arc<App>]) -> (TestSession, Vec<TabId>) {
    let mut session = TestSession::default();
    let ids = apps
        .iter()
        .map(|a| session.group.add_tab((*a).clone()).unwrap())
        .collect();
    (session, ids)
}

#[test]
fn selecting_a_tab_connects_once_and_then_only_activates() {
    let alpha = app("alpha");
    let platform = FakePlatform::with_windows(&[(1, &alpha)]);
    let (mut session, ids) = session_with(&[&alpha]);
    for _ in 0..2 {
        session
            .update(&platform, Message::SelectTab(ids[0]))
            .unwrap();
        assert_eq!(platform.take_log(), ["activate 1"]);
        assert_eq!(session.selected(), Some(&1));
    }
}

#[test]
fn a_launched_app_is_activated_when_its_window_opens() {
    let alpha = app("alpha");
    let platform = FakePlatform::default();
    let (mut session, ids) = session_with(&[&alpha]);
    session
        .update(&platform, Message::SelectTab(ids[0]))
        .unwrap();
    assert_eq!(platform.take_log(), ["launch alpha", "show"]);
    assert!(session.awaits_window());
    assert!(
        !session
            .window_opened(&platform, 9, &app("other").identity)
            .unwrap()
    );
    platform.open(1, &alpha);
    assert!(
        session
            .window_opened(&platform, 1, &alpha.identity)
            .unwrap()
    );
    assert_eq!(platform.take_log(), ["activate 1"]);
    assert!(!session.awaits_window());
}

#[test]
fn a_window_closed_to_the_tray_is_dropped_and_its_app_reopened() {
    let alpha = app("alpha");
    let platform = FakePlatform::with_windows(&[(1, &alpha)]);
    let (mut session, ids) = session_with(&[&alpha]);
    session
        .update(&platform, Message::SelectTab(ids[0]))
        .unwrap();
    platform.closed_to_tray.borrow_mut().push(1);
    platform.open(2, &alpha);
    platform.close(1);
    platform.open(1, &alpha);
    platform.take_log();
    session
        .update(&platform, Message::SelectTab(ids[0]))
        .unwrap();
    assert_eq!(platform.take_log()[0], "forget 1");
    assert_eq!(session.screen.picker().unwrap().target_tab(), Some(ids[0]));
}

#[test]
fn several_windows_ask_and_the_choice_fills_the_same_tab() {
    let alpha = app("alpha");
    let platform = FakePlatform::with_windows(&[(1, &alpha), (2, &alpha)]);
    let (mut session, ids) = session_with(&[&alpha]);
    session
        .update(&platform, Message::SelectTab(ids[0]))
        .unwrap();
    assert!(session.can_cancel());
    session
        .handle_picker(&platform, picker_view::Message::Choose(1))
        .unwrap();
    assert_eq!(session.group.tabs().len(), 1);
    assert_eq!(session.selected(), Some(&2));
    assert!(!session.can_cancel());
}

#[test]
fn a_choice_that_went_stale_is_refused_without_changing_the_group() {
    let alpha = app("alpha");
    let platform = FakePlatform::with_windows(&[(1, &alpha), (2, &alpha)]);
    let (mut session, ids) = session_with(&[&alpha]);
    session
        .update(&platform, Message::SelectTab(ids[0]))
        .unwrap();
    platform.close(2);
    let choose = picker_view::Message::Choose(1);
    assert_eq!(
        session.handle_picker(&platform, choose),
        Err(WINDOW_GONE.into())
    );
    assert!(session.screen.picker().is_some());

    session.group.remove_tab(ids[0]).unwrap();
    let choose = picker_view::Message::Choose(0);
    assert_eq!(
        session.handle_picker(&platform, choose),
        Err(TAB_GONE.into())
    );
    assert!(session.screen.is_group());
    assert!(session.group.tabs().is_empty());
}

#[test]
fn removing_the_tab_a_picker_was_filling_closes_only_that_picker() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let platform = FakePlatform::with_windows(&[(1, &alpha), (2, &alpha)]);
    let (mut session, ids) = session_with(&[&alpha, &beta]);
    session
        .update(&platform, Message::SelectTab(ids[0]))
        .unwrap();
    session
        .update(&platform, Message::RemoveTab(ids[1]))
        .unwrap();
    assert!(session.screen.picker().is_some());
    session
        .update(&platform, Message::RemoveTab(ids[0]))
        .unwrap();
    assert!(session.screen.is_group());
}

#[test]
fn focusing_a_member_leaves_other_screens_and_shows_a_hidden_frame() {
    let alpha = app("alpha");
    let platform = FakePlatform::with_windows(&[(1, &alpha)]);
    let (mut session, ids) = session_with(&[&alpha]);
    session
        .update(&platform, Message::SelectTab(ids[0]))
        .unwrap();
    session.update(&platform, Message::OpenSettings).unwrap();
    assert!(session.screen.is_settings());
    assert_eq!(session.selected(), None);
    platform.visible.set(false);
    platform.take_log();
    assert!(!session.window_focused(&platform, |&t| t == 7));
    assert!(session.screen.is_settings());
    assert!(session.window_focused(&platform, |&t| t == 1));
    assert_eq!(session.selected(), Some(&1));
    assert_eq!(platform.take_log(), ["show in background"]);
}

#[test]
fn only_tabs_not_used_since_launch_count_as_not_connected() {
    let alpha = app("alpha");
    let platform = FakePlatform::with_windows(&[(1, &alpha)]);
    let mut settings = settings::AppSettings::default();
    settings.groups[0].apps = vec![(*alpha).clone()];
    let mut session = TestSession::new(group::Group::from_settings(settings));
    let id = session.group.tab_id_at(0).unwrap();
    let not_connected = |session: &TestSession| session.group.tab(id).unwrap().is_saved();
    assert!(not_connected(&session));

    session.adopt(&platform, id, 1).unwrap();
    assert!(session.window_focused(&platform, |&t| t == 1));
    assert_eq!(session.selected(), Some(&1));
    session.update(&platform, Message::DetachTab(id)).unwrap();
    assert!(!not_connected(&session));
}

#[test]
fn an_app_reopened_in_front_becomes_the_selected_tab() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let platform = FakePlatform::with_windows(&[(1, &alpha), (2, &beta)]);
    let (mut session, ids) = session_with(&[&alpha, &beta]);
    for id in &ids {
        session.update(&platform, Message::SelectTab(*id)).unwrap();
    }
    for (closed, reopened, focused, selected) in [(2, 3, None, ids[0]), (3, 4, Some(4), ids[1])] {
        platform.close(closed);
        session.retain_live(&platform);
        assert_eq!(session.group.active_tab(), Some(ids[0]));
        platform.open(reopened, &beta);
        platform.focused.set(focused);
        assert!(
            session
                .window_opened(&platform, reopened, &beta.identity)
                .unwrap()
        );
        assert_eq!(session.group.active_tab(), Some(selected));
    }
}

#[test]
fn leaving_a_page_returns_the_keyboard_to_the_selected_app() {
    let alpha = app("alpha");
    let platform = FakePlatform::with_windows(&[(1, &alpha)]);
    let (mut session, ids) = session_with(&[&alpha]);
    session
        .update(&platform, Message::SelectTab(ids[0]))
        .unwrap();
    session.update(&platform, Message::OpenAppPicker).unwrap();
    platform.take_log();
    session
        .handle_picker(&platform, picker_view::Message::Cancel)
        .unwrap();
    assert_eq!(platform.take_log(), ["activate 1"]);
    session.update(&platform, Message::OpenAppPicker).unwrap();
    platform.take_log();
    session.update(&platform, Message::Cancel).unwrap();
    assert_eq!(platform.take_log(), ["activate 1"]);
    assert!(session.screen.is_group());
}

#[test]
fn the_sidebar_marks_the_tab_a_picker_is_filling() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let platform = FakePlatform::with_windows(&[(1, &beta), (2, &beta)]);
    let (mut session, ids) = session_with(&[&alpha, &beta]);
    session.update(&platform, Message::OpenAppPicker).unwrap();
    assert_eq!(session.screen_view(), shell::Screen::Picker { tab: None });
    session
        .update(&platform, Message::SelectTab(ids[1]))
        .unwrap();
    assert_eq!(
        session.screen_view(),
        shell::Screen::Picker { tab: Some(1) }
    );
}

#[test]
fn one_window_that_cannot_be_released_does_not_strand_the_others() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let platform = FakePlatform::with_windows(&[(STUCK, &alpha), (2, &beta)]);
    let (mut session, ids) = session_with(&[&alpha, &beta]);
    for id in ids {
        session.update(&platform, Message::SelectTab(id)).unwrap();
    }
    platform.take_log();
    assert_eq!(session.release_all(&platform), Err("stuck".into()));
    assert_eq!(platform.take_log(), ["release 666", "release 2"]);
}

#[test]
fn the_catalog_lists_open_windows_first_and_skips_apps_already_shown_or_added() {
    let (alpha, beta, gamma) = (app("alpha"), app("beta"), app("gamma"));
    let delta = app("Delta");
    let open = vec![Choice {
        app: alpha.clone(),
        window: Some(1),
        title: "Notes".into(),
    }];
    let listed = catalog(
        open,
        vec![gamma, alpha.clone(), beta.clone(), delta],
        std::slice::from_ref(&beta.identity),
    );
    let names: Vec<_> = listed
        .iter()
        .map(|c| (c.app.name.as_str(), c.window))
        .collect();
    assert_eq!(
        names,
        [("alpha", Some(1)), ("Delta", None), ("gamma", None)]
    );
}

#[test]
fn picker_tiles_lead_with_the_window_name_when_an_app_has_several_windows() {
    let (editor, chat) = (app("Editor"), app("Chat"));
    let window = |app: &Arc<App>, id, title: &str| Choice {
        app: app.clone(),
        window: Some(id),
        title: title.into(),
    };
    let choices = [
        window(&editor, 1, "main.rs - Editor"),
        window(&chat, 2, "Friends - Chat"),
        window(&editor, 3, "notes.txt - Editor"),
        window(&editor, 4, "Editor"),
        Choice::installed(app("Music")),
    ];
    let tiles = entries(&choices, |_| None);
    let shown: Vec<_> = tiles
        .iter()
        .map(|t| (t.name.as_str(), t.detail.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("main.rs", "Editor"),
            ("Chat", "Friends"),
            ("notes.txt", "Editor"),
            ("Editor", ""),
            ("Music", ""),
        ]
    );
}

#[test]
fn tab_menu_entries_map_to_messages_that_exist() {
    let (alpha, beta) = (app("alpha"), app("beta"));
    let (session, ids) = session_with(&[&alpha, &beta]);
    let enabled: Vec<_> = session
        .group
        .tab_menu(ids[0])
        .into_iter()
        .filter(|item| item.enabled)
        .map(|item| item.label)
        .collect();
    assert_eq!(enabled, ["Move tab down", "Remove from group"]);
    for id in ids {
        for item in session.group.tab_menu(id) {
            if item.enabled {
                assert!(session.group.tab_menu_message(id, item.action).is_some());
            }
        }
    }
}
