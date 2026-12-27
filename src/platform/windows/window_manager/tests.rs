use super::*;
use crate::{
    app::{
        Frame, Session, WindowManager, drag,
        events::{Event, UiEvent, take_posted},
        frames::{layout as shell_layout, relayout},
        manager,
        picker::Picker,
    },
    platform::windows::{
        app::{CATALOG_CHANGED, CONTROLLER, controller_proc},
        app_windows::{window_identity, window_title},
        catalog::{Apartment, app_from_executable},
        frame_window::frame_proc,
        metrics::{client_size_logical, window_scale},
    },
};
use managed_window::aligned;
use muxkat_shared::{
    core::{
        app::{App, Identity},
        group::{self, Message, TabId},
        group_tabs::GroupTabs,
        settings::{self, GroupId},
    },
    session::{Choice, PickerPage, Screen},
    ui::{
        geometry::{Point, Size},
        input::Key,
        layout::GroupStripLayout,
        views::picker as picker_view,
    },
    window_manager::{DropTarget, Gap, Opening, Outcome, ScreenPoint},
};
use muxkat_ui::Page;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::ClientToScreen,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_ESCAPE, keybd_event},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

/// Showing a window can move the foreground, which the whole desktop shares, so tests that do it
/// take turns. Windows also refuses `SetForegroundWindow` to a process without recent user input,
/// which a click gives the app. Releasing an unassigned key gives it to the test.
fn hold_foreground() -> MutexGuard<'static, ()> {
    static FOREGROUND: Mutex<()> = Mutex::new(());
    let guard = FOREGROUND.lock().unwrap_or_else(PoisonError::into_inner);
    const UNASSIGNED_KEY: u8 = 0xE8;
    unsafe {
        keybd_event(UNASSIGNED_KEY, 0, KEYEVENTF_KEYUP, 0);
    }
    guard
}

unsafe extern "system" fn wnd_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { frame_proc(h, msg, w, l, DefWindowProcW) }
}

fn frame_with(hwnd: HWND, sessions: Vec<Session>, current: usize) -> Frame {
    let groups = GroupTabs::new(sessions, current);
    let mut frame = Frame::new(Win32Desktop, groups, Opening::Centered);
    frame.handle = (!hwnd.is_null()).then_some(hwnd);
    frame
}

fn manager_of(frames: Vec<Frame>) -> WindowManager {
    let mut manager = WindowManager::default();
    manager.frames = frames;
    manager
}

fn store_session(frame: HWND, session: Session) {
    manager::store(manager_of(vec![frame_with(frame, vec![session], 0)]));
}

fn create_window_at(
    extended_style: WINDOW_EX_STYLE,
    class: *const u16,
    style: WINDOW_STYLE,
    [x, y, width, height]: [i32; 4],
) -> HWND {
    let h = unsafe {
        CreateWindowExW(
            extended_style,
            class,
            w!("Muxkat test"),
            style,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    assert!(!h.is_null());
    h
}

fn create_window(class: *const u16, style: WINDOW_STYLE, x: i32) -> HWND {
    create_window_at(0, class, style, [x, 100, 900, 600])
}

/// Several tests share the class, so registering it again is expected to fail.
fn frame_class() -> *const u16 {
    let class = WNDCLASSW {
        hInstance: unsafe { GetModuleHandleW(null()) },
        lpszClassName: w!("Muxkat test frame"),
        lpfnWndProc: Some(wnd_proc),
        ..Default::default()
    };
    unsafe { RegisterClassW(&class) };
    class.lpszClassName
}

fn create_frame(x: i32) -> HWND {
    create_window(frame_class(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, x)
}

/// Sessions of groups that share settings. Each group has the named apps saved.
fn saved_groups(groups: &[&[Arc<App>]]) -> Vec<Session> {
    let mut settings = settings::AppSettings::default();
    let store = settings::Store::in_memory();
    let ids: Vec<GroupId> = groups
        .iter()
        .enumerate()
        .map(|(i, apps)| {
            let id = settings.add_group(format!("Task {i}"));
            let saved = settings.group_mut(&id).unwrap();
            saved.apps = apps.iter().map(|app| (**app).clone()).collect();
            id
        })
        .collect();
    let group = |id| group::Group::for_id(id, settings.clone(), store.clone());
    ids.into_iter().map(|id| Session::new(group(id))).collect()
}

/// Adds a tab for a window and selects it.
fn attach(session: &mut Session, target: ManagedWindow) -> TabId {
    let id = session
        .group
        .add_tab(App::new("Attached".into(), Default::default()))
        .unwrap();
    assert!(session.group.attach(id, target).is_none());
    session.group.set_active(id);
    id
}

fn attach_app(session: &mut Session, app: HWND) -> ManagedWindow {
    let target = ManagedWindow::bind(app).unwrap();
    attach(session, target);
    target
}

fn names(frame: &Frame) -> Vec<String> {
    let sessions = frame.groups.groups().iter();
    sessions.map(|h| h.group.name().to_string()).collect()
}

fn coords(r: RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

fn rect([left, top, right, bottom]: [i32; 4]) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

#[test]
fn aligns_visible_edges_on_left_monitor() {
    let r = aligned(
        rect([-1832, 0, 0, 1040]),
        rect([92, 100, 908, 708]),
        rect([100, 100, 900, 700]),
    );
    assert_eq!(coords(r), [-1840, 0, 8, 1048]);
}

#[test]
fn a_frame_moves_resizes_minimizes_and_restores_its_windows() {
    let _foreground = hold_foreground();
    unsafe {
        // Match the app: without DPI awareness, GetWindowRect is scaled but DWM frame bounds are not.
        assert!(
            !SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_null()
        );
        let mut members = vec![];
        for x in [100, 200, 300] {
            let h = create_window_at(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                WS_POPUP | WS_VISIBLE,
                [x, 100, 320, 240],
            );
            let t = ManagedWindow::bind(h).unwrap();
            assert!(ManagedWindow::bind(h).is_err());
            members.push((x, t));
        }
        let area = rect([120, 80, 640, 450]);
        for i in [0, 1, 0] {
            let t = members[i].1;
            t.activate(members[2].1.handle, area).unwrap();
            assert_eq!(GetForegroundWindow(), t.handle);
            let mut r = RECT::default();
            GetWindowRect(t.handle, &mut r);
            assert_eq!(coords(r), coords(area));
        }
        let frame = create_frame(30);
        let mut session = Session::default();
        let tab_ids: Vec<_> = members
            .iter()
            .map(|(_, target)| attach(&mut session, *target))
            .collect();
        session.group.set_active(tab_ids[1]);
        store_session(frame, session.clone());
        let check = || {
            let expected = layout::area(frame).unwrap();
            for (_, t) in &members {
                let mut r = RECT::default();
                assert_eq!(IsIconic(t.handle), 0);
                GetWindowRect(t.handle, &mut r);
                assert_eq!(coords(r), coords(expected));
            }
            assert_eq!(
                GetWindow(frame, GW_HWNDPREV),
                members[1].1.handle,
                "selected app above the frame"
            );
        };
        SetWindowPos(frame, HWND_TOP, 75, 50, 920, 600, 0);
        check();
        SetWindowPos(frame, HWND_TOP, 45, 20, 0, 0, SWP_NOSIZE);
        check();
        ShowWindow(frame, SW_MAXIMIZE);
        check();
        ShowWindow(frame, SW_MINIMIZE);
        for (_, t) in &members {
            assert_ne!(IsIconic(t.handle), 0);
        }
        ShowWindow(frame, SW_RESTORE);
        check();
        session
            .update(&Win32Platform(frame), Message::SelectTab(tab_ids[2]))
            .unwrap();
        store_session(frame, session);
        relayout(frame);
        assert_eq!(GetForegroundWindow(), members[2].1.handle);
        assert_eq!(GetWindow(frame, GW_HWNDPREV), members[2].1.handle);
        manager::store(WindowManager::default());
        DestroyWindow(frame);
        for (x, t) in members {
            t.release().unwrap();
            assert!(!t.live());
            let mut r = RECT::default();
            GetWindowRect(t.handle, &mut r);
            assert_eq!(coords(r), [x, 100, x + 320, 340]);
            DestroyWindow(t.handle);
        }
    }
}

fn chosen() -> Option<usize> {
    match take_posted() {
        None => None,
        Some(Event::Ui(_, UiEvent::Picker(picker_view::Message::Choose(index)))) => Some(index),
        Some(other) => panic!("unexpected {other:?}"),
    }
}

#[test]
fn picker_filters_windows_and_installed_apps() {
    let _com = Apartment::enter().unwrap();
    let panel = Size::new(954.0, 742.0);
    let first = app_from_executable(r"C:\Tools\Editor.exe".into());
    let second = App::new(
        "Music".into(),
        Identity {
            id: Some("Media!Player".into()),
            path: None,
        },
    );
    let mut session = Session::default();
    let page = Picker::windows(
        null_mut(),
        session.group.add_tab(first.clone()).unwrap(),
        vec![
            Choice {
                app: first.clone(),
                window: Some(1 as HWND),
                title: "Project notes".into(),
            },
            Choice::installed(second),
            Choice::installed(first),
        ],
    );
    let (model, layout) = page.view_and_layout(panel);
    let tile = layout.tiles[0].bounds;
    page.clicked(Point::new(tile.left() + 5.0, tile.top() + 5.0), panel);
    assert_eq!(chosen(), Some(0));
    page.clicked(
        Point::new(tile.left() + 5.0, layout.viewport.bottom() - 1.0),
        panel,
    );
    assert_eq!(chosen(), None);

    assert!(!page.key(Key::Left, panel) && !page.key(Key::Right, panel));
    assert!(!page.key(Key::Digit(1), panel));
    assert!(page.key(Key::Down, panel));
    let (same_model, same_layout) = page.view_and_layout(panel);
    assert!(Rc::ptr_eq(&model, &same_model));
    assert!(Rc::ptr_eq(&layout, &same_layout));
    assert!(page.key(Key::Down, panel));
    assert!(
        page.key(Key::Right, panel),
        "arrows move the highlight once there is one"
    );
    assert!(page.key(Key::Enter, panel));
    assert_eq!(chosen(), Some(2));

    for (query, expected) in [
        ("NOTES", Some(0)),
        ("mus", Some(1)),
        ("media!", Some(1)),
        ("unknown", None),
    ] {
        page.query_changed(query);
        page.key(Key::Enter, panel);
        assert_eq!(chosen(), expected, "{query}");
    }
    assert!(page.key(Key::Escape, panel));
    assert!(matches!(take_posted(), Some(Event::Ui(_, UiEvent::Cancel))));
}

#[test]
fn picker_keeps_the_query_typed_during_discovery() {
    unsafe {
        let h = create_window(w!("STATIC"), WS_OVERLAPPEDWINDOW, 0);
        let panel = Size::new(954.0, 742.0);
        CONTROLLER.set(h);
        let loading = Picker::new(h, vec![]).unwrap();
        assert!(loading.loading());
        loading.query_changed("no app has this name");
        let mut msg = MSG::default();
        assert!(GetMessageW(&mut msg, h, CATALOG_CHANGED, CATALOG_CHANGED) > 0);
        loading.receive().unwrap();
        assert!(!loading.loading());
        assert!(!loading.entries().is_empty());
        assert!(loading.view_and_layout(panel).1.tiles.is_empty());
        loading.query_changed("");
        assert!(!loading.view_and_layout(panel).1.tiles.is_empty());
        DestroyWindow(h);
    }
}

#[test]
fn sidebar_clicks_preserve_the_selected_app_without_eating_input() {
    let _foreground = hold_foreground();
    unsafe {
        let app = create_window_at(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            WS_POPUP | WS_VISIBLE,
            [0, 0, 1, 1],
        );
        let mut session = Session::default();
        let target = attach_app(&mut session, app);
        store_session(app, session);
        for button in [WM_LBUTTONDOWN, WM_RBUTTONDOWN] {
            let click = ((button << 16) | HTCLIENT) as LPARAM;
            assert_eq!(
                wnd_proc(app, WM_MOUSEACTIVATE, app as WPARAM, click),
                MA_NOACTIVATE as LRESULT,
                "Deliver sidebar clicks without raising the frame over the selected app"
            );
        }
        manager::store(WindowManager::default());
        target.release().unwrap();
        DestroyWindow(app);
    }
}

#[test]
fn changes_wait_until_a_native_drag_ends() {
    thread_local! {
        static DURING_DRAG: Cell<Option<(bool, HWND, HWND)>> = const { Cell::new(None) };
    }
    unsafe extern "system" fn observe_and_end(h: HWND, _: u32, timer: usize, _: u32) {
        unsafe {
            KillTimer(h, timer);
            DURING_DRAG.set(Some((
                dragging(h),
                GetForegroundWindow(),
                GetWindow(h, GW_HWNDPREV),
            )));
            PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as WPARAM, 0);
        }
    }

    let _foreground = hold_foreground();
    unsafe {
        let apps = [140, 180].map(|x| create_window(w!("STATIC"), WS_POPUP | WS_VISIBLE, x));
        let frame = create_frame(100);
        let members = apps.map(|app| ManagedWindow::bind(app).unwrap());
        let mut session = Session::default();
        let [first, _] = members.map(|target| attach(&mut session, target));
        session.group.set_active(first);
        store_session(frame, session);
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: w!("Drag test controller"),
            lpfnWndProc: Some(controller_proc),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let controller = create_window(class.lpszClassName, WS_POPUP, 0);
        CONTROLLER.set(controller);
        members[0]
            .activate(frame, layout::area(frame).unwrap())
            .unwrap();

        let mut activation = WINDOWPOS {
            hwnd: frame,
            hwndInsertAfter: apps[1],
            flags: SWP_NOSIZE | SWP_NOMOVE,
            ..Default::default()
        };
        let window = manager::read(|manager| manager.frames[0].clone());
        focus::activate_behind_selected(&window, &mut activation).unwrap();
        assert_eq!(activation.hwndInsertAfter, apps[0]);
        let mut in_front = GetWindow(frame, GW_HWNDPREV);
        while !in_front.is_null() && in_front != apps[0] {
            in_front = GetWindow(in_front, GW_HWNDPREV);
        }
        assert_eq!(
            in_front, apps[0],
            "the app must stay in front when Windows names a window behind the frame"
        );

        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        for (command, shortcut, before, after) in [
            (SC_MOVE, None, apps[0], apps[0]),
            (SC_SIZE, None, apps[0], apps[0]),
            (SC_MOVE, Some(1), apps[0], apps[1]),
            (SC_SIZE, Some(0), apps[1], apps[0]),
        ] {
            SetForegroundWindow(frame);
            assert_eq!(
                GetWindow(frame, GW_HWNDPREV),
                before,
                "activating the frame must not cover the app"
            );
            if let Some(tab) = shortcut {
                PostMessageW(controller, WM_HOTKEY, tab, 0);
            }
            SetTimer(frame, 1, 100, Some(observe_and_end));
            SendMessageW(frame, WM_SYSCOMMAND, command as WPARAM, 0);
            assert_eq!(DURING_DRAG.take(), Some((true, frame, before)));

            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            assert_eq!(
                GetForegroundWindow(),
                after,
                "the selected app gets the focus when the drag ends"
            );
        }
        SetCursorPos(cursor.x, cursor.y);

        manager::store(WindowManager::default());
        for (target, app) in members.into_iter().zip(apps) {
            target.release().unwrap();
            DestroyWindow(app);
        }
        DestroyWindow(frame);
        DestroyWindow(controller);
        UnregisterClassW(class.lpszClassName, instance);
    }
}

#[test]
fn hidden_window_detaches_without_reshowing_and_can_rebind_when_shown() {
    let _foreground = hold_foreground();
    unsafe {
        let h = create_window_at(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            WS_POPUP | WS_VISIBLE,
            [100, 100, 320, 240],
        );
        let target = ManagedWindow::bind(h).unwrap();
        assert!(target.live());
        let mut session = Session::default();
        let tab_id = attach(&mut session, target);

        ShowWindow(h, SW_HIDE);
        assert!(!target.live());
        assert!(target.activate(null_mut(), rect([0, 0, 400, 300])).is_err());
        assert_eq!(IsWindowVisible(h), 0);

        session.retain_live(&Win32Platform(h));
        assert!(session.group.tab(tab_id).unwrap().window().is_none());
        assert!(session.group.tab(tab_id).unwrap().is_lost());
        assert_eq!(session.group.active_tab(), None);
        assert_eq!(IsWindowVisible(h), 0);

        ShowWindow(h, SW_SHOW);
        let rebound = ManagedWindow::bind(h).unwrap();
        assert!(rebound.live());
        rebound.release().unwrap();
        DestroyWindow(h);
    }
}

#[test]
fn custom_top_bar_drags_resizes_and_leaves_its_buttons_clickable() {
    unsafe {
        let h = create_window(frame_class(), WS_OVERLAPPEDWINDOW, 100);
        let width = client_size_logical(h).width;
        let hit_at = |x: f32, y: f32| {
            let scale = window_scale(h);
            let mut pt = POINT {
                x: scale.to_physical_i32(x),
                y: scale.to_physical_i32(y),
            };
            ClientToScreen(h, &mut pt);
            let lparam = ((pt.y as u16 as usize) << 16) | (pt.x as u16 as usize);
            SendMessageW(h, WM_NCHITTEST, 0, lparam as LPARAM)
        };
        assert_eq!(hit_at(300.0, 2.0), HTTOP as LRESULT);
        assert_eq!(hit_at(300.0, 22.0), HTCAPTION as LRESULT);
        let sessions = saved_groups(&[&[], &[]]);
        manager::store(manager_of(vec![frame_with(h, sessions, 0)]));
        let title = shell_layout(h).title_bar.title;
        let strip = GroupStripLayout::compute(title, 2);
        for control in strip.tabs.iter().chain([&strip.add]) {
            assert_eq!(hit_at(control.center_x(), 22.0), HTCLIENT as LRESULT);
        }
        let free = (strip.add.right() + title.right()) * 0.5;
        assert_eq!(hit_at(free, 22.0), HTCAPTION as LRESULT);
        manager::store(WindowManager::default());
        for button in [32.0, width - 23.0, width - 69.0, width - 115.0] {
            assert_eq!(hit_at(button, 22.0), HTCLIENT as LRESULT);
        }

        DestroyWindow(h);
    }
}

#[test]
fn detach_tab_restores_window_and_keeps_tab() {
    let _foreground = hold_foreground();
    unsafe {
        let h = create_window_at(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            WS_POPUP | WS_VISIBLE,
            [140, 120, 300, 220],
        );
        let target = ManagedWindow::bind(h).unwrap();
        let mut session = Session::default();
        let tab_id = attach(&mut session, target);
        session
            .update(&Win32Platform(h), Message::DetachTab(tab_id))
            .unwrap();
        assert_eq!(session.group.tabs().len(), 1);
        assert!(session.group.tab(tab_id).unwrap().window().is_none());
        assert!(!session.group.tab(tab_id).unwrap().is_lost());
        assert!(!target.live());
        assert_eq!(session.group.active_tab(), None);
        DestroyWindow(h);
    }
}

#[test]
fn picker_target_survives_tab_reordering_and_invalidates_on_removal() {
    unsafe {
        let frame = create_window(w!("STATIC"), WS_OVERLAPPEDWINDOW, 0);

        let app_a = app_from_executable(r"C:\Tools\Alpha.exe".into());
        let app_b = app_from_executable(r"C:\Tools\Beta.exe".into());
        let mut session = Session::default();
        let id_a = session.group.add_tab(app_a.clone()).unwrap();
        let id_b = session.group.add_tab(app_b.clone()).unwrap();

        // Open a replace-target picker pointing at id_a (initially at index 0), then reorder tabs underneath.
        let page = Rc::new(Picker::windows(
            frame,
            id_a,
            vec![Choice::installed(app_a.clone())],
        ));
        session.screen = Screen::Picker(page);
        assert!(session.group.move_tab(id_a, 1).unwrap());
        assert_eq!(session.group.tab_index(id_a), Some(1));
        assert_eq!(session.group.tab_index(id_b), Some(0));
        assert_eq!(session.screen.picker().unwrap().target_tab(), Some(id_a));

        // Removing the picker's target tab invalidates the picker safely without touching id_b.
        assert!(session.group.remove_tab(id_a).unwrap().is_some());
        let err = session
            .add(&Win32Platform(frame), Choice::installed(app_a))
            .unwrap_err();
        assert!(err.contains("no longer in the group"));
        assert!(session.screen.picker().is_none());
        assert_eq!(session.group.tabs().len(), 1);
        assert_eq!(session.group.tabs()[0].id(), id_b);

        DestroyWindow(frame);
    }
}

fn taskbar_window() -> HWND {
    create_window_at(WS_EX_TOOLWINDOW, w!("STATIC"), WS_POPUP, [0, 0, 10, 10])
}

fn taskbar_state(h: HWND) -> Vec<String> {
    let store = taskbar::store(h).unwrap();
    taskbar::LABELS
        .iter()
        .flat_map(|label| [&label.key, &label.original, &label.applied])
        .map(|key| unsafe { store.GetValue(key).unwrap().to_string() })
        .collect()
}

fn set_app_id(h: HWND, id: &str) {
    let store = taskbar::store(h).unwrap();
    unsafe {
        store.SetValue(&taskbar::LABELS[3].key, &id.into()).unwrap();
    }
}

#[test]
fn merged_taskbar_labels_restore_exactly_even_after_merging_twice() {
    let _com = Apartment::enter().unwrap();
    let (plain, own_id) = (taskbar_window(), taskbar_window());
    set_app_id(own_id, "Vendor.App");
    let before = [plain, own_id].map(taskbar_state);

    taskbar::sync(&[], &[plain, own_id]).unwrap();
    let exe = std::env::current_exe()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    for h in [plain, own_id] {
        assert_eq!(taskbar_state(h)[9], exe);
    }
    taskbar::merge(own_id).unwrap();

    taskbar::sync(&[plain, own_id], &[plain]).unwrap();
    assert_eq!(taskbar_state(plain)[9], exe);
    assert_eq!(taskbar_state(own_id), before[1]);
    taskbar::sync(&[plain], &[]).unwrap();
    assert_eq!(taskbar_state(plain), before[0]);
    unsafe {
        DestroyWindow(plain);
        DestroyWindow(own_id);
    }
}

#[test]
fn a_store_install_is_labelled_by_its_package_instead_of_its_path() {
    let exe = r"C:\Program Files\WindowsApps\Muxkat_1.0.0.0_x64\muxkat.exe";
    let [relaunch, _, _, id] = taskbar::group_labels(exe, Some("Muxkat_abc!Muxkat"));
    assert_eq!(relaunch, r"explorer.exe shell:AppsFolder\Muxkat_abc!Muxkat");
    assert_eq!(id, "Muxkat_abc!Muxkat");

    let [relaunch, _, _, id] = taskbar::group_labels(r"C:\Tools\muxkat.exe", None);
    assert_eq!(relaunch, r#""C:\Tools\muxkat.exe""#);
    assert_eq!(id, r"C:\Tools\muxkat.exe");
}

#[test]
fn separating_keeps_an_id_the_app_changed_while_merged() {
    let _com = Apartment::enter().unwrap();
    let h = taskbar_window();
    set_app_id(h, "Vendor.Before");
    taskbar::merge(h).unwrap();
    set_app_id(h, "Vendor.After");
    taskbar::separate(h).unwrap();
    let after = taskbar_state(h);
    assert_eq!(after[9], "Vendor.After");
    assert!(
        after
            .iter()
            .enumerate()
            .all(|(i, v)| i == 9 || v.is_empty())
    );
    unsafe { DestroyWindow(h) };
}

#[test]
fn a_closed_window_does_not_block_or_fail_the_remaining_taskbar_updates() {
    let _com = Apartment::enter().unwrap();
    let (closed, open) = (taskbar_window(), taskbar_window());
    let before = taskbar_state(open);
    taskbar::sync(&[], &[closed, open]).unwrap();
    unsafe { DestroyWindow(closed) };
    taskbar::sync(&[closed, open], &[]).unwrap();
    assert_eq!(taskbar_state(open), before);
    unsafe { DestroyWindow(open) };
}

#[test]
fn only_attached_windows_join_the_taskbar_group_and_only_when_enabled() {
    let (frame, window) = (taskbar_window(), taskbar_window());
    let members = |merge_taskbar_buttons| {
        let mut session = Session {
            group: group::Group::from_settings(settings::AppSettings {
                merge_taskbar_buttons,
                ..Default::default()
            }),
            ..Default::default()
        };
        let app = || App::new("Test".into(), Default::default());
        let id = session.group.add_tab(app()).unwrap();
        session.group.add_tab(app()).unwrap();
        let target = ManagedWindow::bind(window).unwrap();
        assert!(session.group.attach(id, target).is_none());
        let members = |session: &Session| {
            taskbar::members(&manager_of(vec![frame_with(
                frame,
                vec![session.clone()],
                0,
            )]))
        };
        let attached = members(&session);
        session.group.detach_tab(id).unwrap();
        target.detach();
        (attached, members(&session))
    };
    assert_eq!(members(true), (vec![frame, window], vec![frame]));
    assert_eq!(members(false), (vec![], vec![]));
    unsafe {
        DestroyWindow(frame);
        DestroyWindow(window);
    }
}

#[test]
fn an_app_opened_from_a_notification_selects_its_saved_tab() {
    let _foreground = hold_foreground();
    let frame = create_frame(100);
    let [front, notified] = [140, 180].map(|x| create_window(w!("STATIC"), WS_POPUP, x));
    unsafe {
        ShowWindow(front, SW_SHOW);
    }
    let saved = App::new("Chat".into(), window_identity(notified).unwrap());
    let other = App::new("Other".into(), Default::default());

    let opened_from_outside = |saved_in: &[&[Arc<App>]], detach: bool| {
        let mut sessions = saved_groups(saved_in);
        let target = attach_app(&mut sessions[0], front);
        if detach {
            let id = sessions[1].group.tab_id_at(0).unwrap();
            assert!(sessions[1].group.detach_tab(id).is_none());
        }
        let mut manager = manager_of(vec![frame_with(frame, sessions, 0)]);
        manager::store(manager.clone());
        unsafe {
            ShowWindow(notified, SW_HIDE);
            ShowWindow(notified, SW_SHOW);
            SetForegroundWindow(notified);
            assert_eq!(GetForegroundWindow(), notified);
        }
        assert_eq!(manager.follow_foreground(), Ok(Outcome::Changed));
        let window = &manager.frames[0];
        let shown = (
            window.groups.current_index(),
            window.live_selected().map(|t| t.handle),
        );
        manager::store(manager.clone());
        relayout(frame);
        let behind = unsafe { GetWindow(frame, GW_HWNDPREV) };
        let mut released = manager;
        released.close_frame(frame).unwrap();
        manager::store(WindowManager::default());
        assert!(!target.live());
        (shown, behind == notified)
    };

    let one = [saved.clone()];
    let none = [other];
    let selected = ((1, Some(notified)), true);
    let ignored = ((0, Some(front)), false);
    assert_eq!(opened_from_outside(&[&none, &one], false), selected);
    assert_eq!(
        opened_from_outside(&[&none, &one], true).0,
        ignored.0,
        "a tab the user detached stays detached"
    );
    assert_eq!(
        opened_from_outside(&[&one, &one], false).0,
        ignored.0,
        "an app saved in two groups could belong to either"
    );
    unsafe {
        for h in [front, notified, frame] {
            DestroyWindow(h);
        }
    }
}

#[test]
fn an_app_opened_outside_a_group_updates_the_tab_that_would_connect_to_it() {
    let _foreground = hold_foreground();
    let frame = create_frame(100);
    let app = create_window(w!("STATIC"), WS_POPUP | WS_VISIBLE, 140);
    let saved = App::new("Chat".into(), window_identity(app).unwrap());
    let other = App::new("Other".into(), Default::default());
    for (tab, expected) in [(saved, Outcome::Changed), (other, Outcome::Unchanged)] {
        let mut sessions = saved_groups(&[&[tab]]);
        let id = sessions[0].group.tab_id_at(0).unwrap();
        assert!(sessions[0].group.detach_tab(id).is_none());
        let mut manager = manager_of(vec![frame_with(frame, sessions, 0)]);
        unsafe {
            SetForegroundWindow(app);
            assert_eq!(GetForegroundWindow(), app);
        }
        assert_eq!(manager.follow_foreground(), Ok(expected));
        assert!(!manager.has_member(&app), "a detached tab stays detached");
    }
    unsafe {
        DestroyWindow(app);
        DestroyWindow(frame);
    }
}

#[test]
fn a_new_title_redraws_the_sidebar_but_an_animated_symbol_does_not() {
    let app = create_window(w!("STATIC"), WS_POPUP, 140);
    let window = frame_with(null_mut(), Vec::new(), 0);
    let rename = |title| unsafe { SetWindowTextW(app, title) };
    rename(w!("\u{2802} Fix the parser"));
    let outdated = || window.shows_old_title(&app, &window_title(&app));
    assert!(!outdated(), "the sidebar shows no title");
    let drawn = vec![(app, "\u{2733} Fix the parser".to_string())];
    window.drawn_titles.replace(drawn);
    assert!(!outdated());
    rename(w!("\u{2802} Write the tests"));
    assert!(outdated());
    unsafe { DestroyWindow(app) };
}

#[test]
fn the_selected_group_and_window_follow_the_app_in_front() {
    let _foreground = hold_foreground();
    let frames = [100, 150].map(create_frame);
    let apps = [140, 180, 220].map(|x| create_window(w!("STATIC"), WS_POPUP | WS_VISIBLE, x));
    let mut sessions = saved_groups(&[&[], &[], &[]]);
    for (frame, app) in sessions.iter_mut().zip(apps) {
        attach_app(frame, app);
    }
    let last = sessions.pop().unwrap();
    let mut manager = manager_of(vec![
        frame_with(frames[0], sessions, 0),
        frame_with(frames[1], vec![last], 0),
    ]);
    manager::store(manager.clone());
    for (app, frame, group) in [
        (apps[1], frames[0], 1),
        (apps[2], frames[1], 0),
        (apps[0], frames[0], 0),
    ] {
        unsafe {
            SetForegroundWindow(app);
            assert_eq!(GetForegroundWindow(), app);
        }
        assert_eq!(manager.follow_foreground(), Ok(Outcome::Changed));
        manager::store(manager.clone());
        let window = manager.frame(frame).unwrap();
        assert_eq!(manager.last_used(), Some(frame));
        assert_eq!(window.groups.current_index(), group);
        assert_eq!(window.live_selected().map(|t| t.handle), Some(app));
    }

    manager.select_group(frames[0], 1).unwrap();
    assert_eq!(unsafe { GetForegroundWindow() }, apps[1]);
    manager::store(WindowManager::default());
    for frame in frames {
        manager.close_frame(frame).unwrap();
        unsafe { DestroyWindow(frame) };
    }
    for app in apps {
        unsafe { DestroyWindow(app) };
    }
}

#[test]
fn a_dropped_group_joins_the_other_window_or_gets_its_own() {
    let _foreground = hold_foreground();
    let frames = [100, 150].map(create_frame);
    let app = create_window(w!("STATIC"), WS_POPUP | WS_VISIBLE, 200);
    let mut sessions = saved_groups(&[&[], &[], &[]]);
    attach_app(&mut sessions[1], app);
    let last = sessions.pop().unwrap();
    let mut manager = manager_of(vec![
        frame_with(frames[0], sessions, 1),
        frame_with(frames[1], vec![last], 0),
    ]);
    manager::store(manager.clone());

    let gap = DropTarget::Strip(Gap {
        frame: frames[1],
        index: 0,
    });
    manager.drop_group(frames[0], 1, gap).unwrap();
    assert_eq!(names(&manager.frames[0]), ["Task 0"]);
    assert_eq!(names(&manager.frames[1]), ["Task 1", "Task 2"]);
    assert_eq!(manager.frames[1].groups.current_index(), 0);
    assert_eq!(unsafe { GetForegroundWindow() }, app);
    manager::store(manager.clone());
    relayout(frames[1]);
    let mut placed = RECT::default();
    unsafe { GetWindowRect(app, &mut placed) };
    assert_eq!(coords(placed), coords(layout::area(frames[1]).unwrap()));

    let out = DropTarget::Desktop(ScreenPoint { x: 400, y: 300 });
    manager.drop_group(frames[1], 0, out).unwrap();
    assert_eq!(manager.frames.len(), 3);
    assert_eq!(names(&manager.frames[2]), ["Task 1"]);
    assert!(manager.frames[2].handle.is_none(), "GPUI opens it later");
    assert!(manager.frames[2].live_selected().is_some());

    manager.save_frames().unwrap();
    let settings = manager.settings().unwrap();
    let reopened = WindowManager::restore(Win32Desktop, settings, &settings::Store::in_memory());
    let shown = |manager: &WindowManager| -> Vec<_> { manager.frames.iter().map(names).collect() };
    assert_eq!(shown(&reopened), shown(&manager));

    let merge = DropTarget::Strip(Gap {
        frame: frames[1],
        index: 1,
    });
    manager.drop_group(frames[0], 0, merge).unwrap();
    let (closed, saved) = manager.settle(&WindowManager::default());
    assert_eq!((closed, saved), (vec![frames[0]], Ok(())));
    assert_eq!(names(&manager.frames[0]), ["Task 2", "Task 0"]);

    manager::store(WindowManager::default());
    for id in [manager.frames[0].id, manager.frames[1].id] {
        manager.discard_frame(id).unwrap();
    }
    unsafe {
        assert!(GetPropW(app, managed_window::tag()).is_null());
        for h in [app, frames[0], frames[1]] {
            DestroyWindow(h);
        }
    }
}

#[test]
fn the_next_group_shows_its_app_when_the_one_in_front_leaves_the_window() {
    let _foreground = hold_foreground();
    let frames = [100, 150].map(create_frame);
    let apps = [140, 180].map(|x| create_window(w!("STATIC"), WS_POPUP | WS_VISIBLE, x));
    let mut sessions = saved_groups(&[&[], &[], &[]]);
    for (frame, app) in sessions.iter_mut().zip(apps) {
        attach_app(frame, app);
    }
    let last = sessions.pop().unwrap();
    let mut manager = manager_of(vec![
        frame_with(frames[0], sessions, 0),
        frame_with(frames[1], vec![last], 0),
    ]);
    manager.select_group(frames[0], 1).unwrap();
    manager::store(manager.clone());
    relayout(frames[0]);
    assert_eq!(unsafe { GetWindow(frames[0], GW_HWNDPREV) }, apps[1]);

    let gap = DropTarget::Strip(Gap {
        frame: frames[1],
        index: 1,
    });
    manager.drop_group(frames[0], 1, gap).unwrap();
    manager::store(manager.clone());
    for frame in frames {
        relayout(frame);
    }
    unsafe {
        assert_eq!(GetForegroundWindow(), apps[1]);
        assert_eq!(GetWindow(frames[1], GW_HWNDPREV), apps[1]);
        assert_eq!(GetWindow(frames[0], GW_HWNDPREV), apps[0]);
    }
    manager::store(WindowManager::default());
    for frame in frames {
        manager.close_frame(frame).unwrap();
    }
    for h in apps.into_iter().chain(frames) {
        unsafe { DestroyWindow(h) };
    }
}

#[test]
fn a_dragged_tab_finds_the_gap_under_the_pointer() {
    let _foreground = hold_foreground();
    let frame = create_frame(100);
    let sessions = saved_groups(&[&[], &[]]);
    manager::store(manager_of(vec![frame_with(frame, sessions, 0)]));
    unsafe {
        SetForegroundWindow(frame);
    }
    let scale = window_scale(frame);
    let title = shell_layout(frame).title_bar.title;
    let strip = GroupStripLayout::compute(title, 2);
    let gap_at = |x: f32, y: f32| {
        let mut point = POINT {
            x: scale.to_physical_i32(x),
            y: scale.to_physical_i32(y),
        };
        unsafe { ClientToScreen(frame, &mut point) };
        let point = ScreenPoint {
            x: point.x,
            y: point.y,
        };
        drag::gap_at(point).map(|gap| (gap.frame, gap.index))
    };
    let tab = strip.tabs[1];
    assert_eq!(gap_at(tab.left() + 2.0, 22.0), Some((frame, 1)));
    assert_eq!(gap_at(tab.right() - 2.0, 22.0), Some((frame, 2)));
    assert_eq!(gap_at(tab.right() - 2.0, 300.0), None);
    manager::store(WindowManager::default());
    unsafe { DestroyWindow(frame) };
}
