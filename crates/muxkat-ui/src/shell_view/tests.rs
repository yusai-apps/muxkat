use super::*;
use crate::backend::{GroupStripView, Page};
use gpui::{
    Modifiers, MouseButton, RenderImage, TestAppContext, VisualTestContext, point, px, size,
};
use muxkat_shared::ui::{
    geometry::{Point, Rect},
    input::Hover,
    layout::{GroupStripLayout, ROW_GAP, WindowControls, row_height, sidebar_padding},
    rendering::{Canvas, IconId},
    theme::Color,
    views::shell::{Nav, Screen, TabView},
};
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};

#[derive(Default)]
struct FakePage {
    keys: RefCell<Vec<Key>>,
    clicks: RefCell<Vec<Point>>,
    query: RefCell<String>,
}

impl Page for FakePage {
    fn id(&self) -> u64 {
        7
    }
    fn paint(&self, canvas: &mut dyn Canvas, size: Size) {
        canvas.fill_rect(Rect::from_size(size), Color::WHITE);
    }
    fn pointer_moved(&self, _: Point, _: Size) -> Hover {
        Hover {
            cursor: CursorKind::Pointer,
            changed: true,
        }
    }
    fn clicked(&self, at: Point, _: Size) {
        self.clicks.borrow_mut().push(at);
    }
    fn scrolled(&self, _: f32, _: Size) {}
    fn try_key(&self, key: Key, _: Size) -> bool {
        self.keys.borrow_mut().push(key);
        matches!(key, Key::Escape | Key::Down)
    }
    fn search_box(&self, _: Size) -> Option<Rect> {
        Some(Rect::new(20.0, 20.0, 300.0, 24.0))
    }
    fn query_changed(&self, query: &str) {
        self.query.replace(query.into());
    }
}

struct Fake {
    view: RefCell<shell::View>,
    page: RefCell<Option<Rc<FakePage>>>,
    groups: RefCell<GroupStripView>,
    reveal: Cell<Option<usize>>,
    events: RefCell<Vec<Event>>,
}

impl Backend for Fake {
    fn shell(&self) -> shell::View {
        self.view.borrow().clone()
    }
    fn groups(&self) -> GroupStripView {
        self.groups.borrow().clone()
    }
    fn palette(&self) -> Palette {
        Palette::dark()
    }
    fn icon(&self, _: IconId) -> Option<Arc<RenderImage>> {
        None
    }
    fn page(&self) -> Option<Rc<dyn Page>> {
        self.page.borrow().clone().map(|p| p as Rc<dyn Page>)
    }
    fn take_row_to_reveal(&self) -> Option<usize> {
        self.reveal.take()
    }
    fn send(&self, event: Event) {
        self.events.borrow_mut().push(event);
    }
    fn try_cancel(&self) -> bool {
        false
    }
}

fn tab(name: &str) -> TabView {
    TabView {
        name: name.into(),
        detail: Some("Window".into()),
        icon: None,
        is_open: true,
        shortcut: Some("1".into()),
    }
}

fn setup(tabs: usize, cx: &mut TestAppContext) -> (Rc<Fake>, Handle, &mut VisualTestContext) {
    let fake = Rc::new(Fake {
        view: RefCell::new(shell::View {
            compact_sidebar: false,
            maximized: false,
            screen: Screen::Group,
            active_tab: Some(0),
            pending_tab: None,
            has_selected_window: true,
            tabs: (0..tabs).map(|i| tab(&format!("App {i}"))).collect(),
            controls: WindowControls::Drawn,
        }),
        groups: RefCell::new(GroupStripView {
            names: vec!["Main".into()],
            ..Default::default()
        }),
        page: RefCell::default(),
        reveal: Cell::default(),
        events: RefCell::default(),
    });
    cx.update(gpui_kit::init);
    let (sender, refreshes) = mpsc::unbounded();
    let backend = fake.clone();
    let (_, cx) = cx.add_window_view(|window, cx| ShellView::new(backend, refreshes, window, cx));
    cx.simulate_resize(size(px(1100.0), px(800.0)));
    (fake, Handle(sender), cx)
}

fn click(cx: &mut VisualTestContext, x: f32, y: f32) {
    cx.simulate_click(point(px(x), px(y)), Modifiers::none());
}

#[gpui::test]
fn native_layout_matches_the_shared_geometry(cx: &mut TestAppContext) {
    let (fake, handle, cx) = setup(3, cx);
    for compact in [false, true] {
        fake.view.borrow_mut().compact_sidebar = compact;
        handle.refresh();
        cx.run_until_parked();
        let viewport = Size::new(1100.0, 800.0);
        let layout = ShellLayout::new(viewport, compact, WindowControls::Drawn);
        let buttons = layout.title_bar.caption_buttons.as_ref().unwrap();
        let mut expected = vec![
            ("Content".to_string(), layout.content),
            ("ToggleSidebar".into(), layout.title_bar.toggle_sidebar),
            ("Minimize".into(), buttons.minimize),
            ("Maximize".into(), buttons.maximize),
            ("Close".into(), buttons.close),
            ("Settings".into(), layout.settings),
        ];
        let strip = GroupStripLayout::compute(layout.title_bar.title, 1);
        expected.push(("Group(0)".into(), strip.tabs[0]));
        expected.push(("NewGroup".into(), strip.add));
        let (left, height) = (sidebar_padding(compact), row_height(compact));
        let width = layout.sidebar.width - left * 2.0;
        for tab in 0..3 {
            let top = layout.content.top() + tab as f32 * (height + ROW_GAP);
            expected.push((format!("Tab({tab})"), Rect::new(left, top, width, height)));
        }
        let settings = layout.settings;
        expected.push((
            "AddApp".into(),
            if compact {
                Rect::new(left, settings.top() - ROW_GAP - height, width, height)
            } else {
                let right = settings.left() - ROW_GAP;
                Rect::from_ltrb(left, settings.top(), right, settings.bottom())
            },
        ));
        for (name, rect) in expected {
            let selector: &'static str = Box::leak(name.clone().into_boxed_str());
            let drawn = cx.debug_bounds(selector).expect(selector);
            let drawn = [
                f32::from(drawn.left()),
                f32::from(drawn.top()),
                f32::from(drawn.size.width),
                f32::from(drawn.size.height),
            ];
            assert_eq!(
                drawn,
                [rect.left(), rect.top(), rect.width, rect.height],
                "{name}, compact: {compact}"
            );
        }
    }
}

#[gpui::test]
fn clicks_reach_the_control_under_the_pointer(cx: &mut TestAppContext) {
    let (fake, _, cx) = setup(1, cx);
    for (x, y) in [
        (32.0, 22.0),
        (52.0, 60.0),
        (52.0, 767.0),
        (190.0, 767.0),
        (985.0, 22.0),
        (1031.0, 22.0),
        (1077.0, 22.0),
        (300.0, 22.0),
    ] {
        click(cx, x, y);
    }
    cx.simulate_mouse_down(
        point(px(52.0), px(60.0)),
        MouseButton::Right,
        Modifiers::none(),
    );
    cx.simulate_mouse_up(
        point(px(52.0), px(60.0)),
        MouseButton::Right,
        Modifiers::none(),
    );
    assert_eq!(
        fake.events.take(),
        [
            Event::Click(Nav::ToggleSidebar),
            Event::Click(Nav::Tab(0)),
            Event::Click(Nav::AddApp),
            Event::Click(Nav::Settings),
            Event::Click(Nav::Minimize),
            Event::Click(Nav::Maximize),
            Event::Click(Nav::Close),
            Event::Background,
            Event::ContextMenu(Nav::Tab(0)),
        ]
    );
}

#[gpui::test]
fn group_tabs_select_on_press_and_offer_close_menu_and_add(cx: &mut TestAppContext) {
    let (fake, handle, cx) = setup(1, cx);
    *fake.groups.borrow_mut() = GroupStripView {
        names: vec!["Work".into(), "Play".into()],
        current: 1,
        drop_gap: Some(2),
        ..Default::default()
    };
    handle.refresh();
    cx.run_until_parked();
    let strip = GroupStripLayout::compute(
        Rect::from_ltrb(60.0, 0.0, 1100.0 - 3.0 * 46.0 - 10.0, 44.0),
        2,
    );
    let marker = cx.debug_bounds("DropGap").unwrap();
    assert_eq!(f32::from(marker.left()) + 1.0, strip.gap_x(2));
    let tab = cx.debug_bounds("Group(1)").unwrap();
    let content = cx.debug_bounds("Content").unwrap();
    assert_eq!(f32::from(tab.bottom()), 44.0, "the tab joins the frame");
    assert!(content.top() > tab.bottom());

    let center = |r: Rect| point(px(r.center_x()), px(r.center_y()));
    cx.simulate_mouse_down(center(strip.tabs[0]), MouseButton::Left, Modifiers::none());
    assert_eq!(fake.events.take(), [Event::GroupPressed(0)]);
    cx.simulate_mouse_up(center(strip.tabs[0]), MouseButton::Left, Modifiers::none());
    fake.events.take();

    let close = strip.tabs[1].right() - 18.0;
    click(cx, close, 22.0);
    click(cx, strip.add.center_x(), 22.0);
    cx.simulate_mouse_down(
        center(strip.tabs[0]),
        MouseButton::Middle,
        Modifiers::none(),
    );
    cx.simulate_mouse_up(
        center(strip.tabs[0]),
        MouseButton::Middle,
        Modifiers::none(),
    );
    cx.simulate_mouse_down(center(strip.tabs[1]), MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(center(strip.tabs[1]), MouseButton::Right, Modifiers::none());
    assert_eq!(
        fake.events.take(),
        [
            Event::Click(Nav::CloseGroup(1)),
            Event::Click(Nav::NewGroup),
            Event::Click(Nav::CloseGroup(0)),
            Event::ContextMenu(Nav::Group(1)),
        ]
    );
}

#[gpui::test]
fn a_group_is_renamed_in_its_tab_and_escape_keeps_the_old_name(cx: &mut TestAppContext) {
    let (fake, handle, cx) = setup(1, cx);
    for (keys, expected) in [("enter", Some("Taxes".to_string())), ("escape", None)] {
        fake.groups.borrow_mut().renaming = Some(0);
        handle.refresh();
        cx.run_until_parked();
        cx.simulate_input("Taxes");
        cx.simulate_keystrokes(keys);
        assert_eq!(fake.events.take(), [Event::RenameFinished(expected)]);
        fake.groups.borrow_mut().renaming = None;
        handle.refresh();
        cx.run_until_parked();
        assert!(fake.events.take().is_empty(), "a rename finishes once");
    }
}

#[gpui::test]
fn a_selected_tab_outside_the_view_scrolls_into_it(cx: &mut TestAppContext) {
    let (fake, handle, cx) = setup(20, cx);
    fake.reveal.set(Some(19));
    handle.refresh();
    cx.run_until_parked();
    let row = cx.debug_bounds("Tab(19)").unwrap();
    let add = cx.debug_bounds("AddApp").unwrap();
    assert!(row.top() > px(44.0) && row.bottom() <= add.top());
    assert!(add.bottom() < px(800.0));
}

#[gpui::test]
fn closed_apps_are_listed_after_the_open_ones_and_keep_their_number(cx: &mut TestAppContext) {
    let (fake, handle, cx) = setup(4, cx);
    for compact in [false, true] {
        fake.view.borrow_mut().compact_sidebar = compact;
        fake.view.borrow_mut().tabs[1].is_open = false;
        handle.refresh();
        cx.run_until_parked();
        let top = |cx: &mut VisualTestContext, name: &'static str| {
            f32::from(cx.debug_bounds(name).expect(name).top())
        };
        let tops =
            ["Tab(0)", "Tab(2)", "Tab(3)", "Closed", "Tab(1)", "AddApp"].map(|name| top(cx, name));
        assert!(tops.is_sorted_by(|a, b| a < b), "{tops:?}");
        let closed = cx.debug_bounds("Tab(1)").unwrap();
        cx.simulate_click(closed.center(), Modifiers::none());
        assert_eq!(fake.events.take(), [Event::Click(Nav::Tab(1))]);

        fake.view.borrow_mut().tabs[1].is_open = true;
        handle.refresh();
        cx.run_until_parked();
        assert!(cx.debug_bounds("Closed").is_none());
    }
}

#[gpui::test]
fn a_dragged_row_takes_the_place_of_the_one_it_is_dropped_on(cx: &mut TestAppContext) {
    let (fake, handle, cx) = setup(5, cx);
    for closed in [1, 4] {
        fake.view.borrow_mut().tabs[closed].is_open = false;
    }
    handle.refresh();
    cx.run_until_parked();
    let bounds = |cx: &mut VisualTestContext, name: &'static str| cx.debug_bounds(name);
    let center = |cx: &mut VisualTestContext, name| bounds(cx, name).expect(name).center();
    let below = point(px(100.0), px(700.0));
    let outside = point(px(600.0), px(400.0));
    let moved = |from, to| Some(Event::TabMoved { from, to });
    for (from, to, expected) in [
        ("Tab(0)", center(cx, "Tab(2)"), moved(0, 2)),
        ("Tab(3)", center(cx, "Tab(0)"), moved(3, 0)),
        ("Tab(0)", below, moved(0, 3)),
        ("Tab(1)", below, moved(1, 4)),
        ("Tab(4)", center(cx, "Tab(0)"), moved(4, 1)),
        ("Tab(0)", outside, None),
    ] {
        let start = center(cx, from);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        for at in [start + point(px(3.0), px(3.0)), to] {
            cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        }
        assert_eq!(bounds(cx, "RowDropLine").is_some(), expected.is_some());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        assert_eq!(fake.events.take(), expected.into_iter().collect::<Vec<_>>());
        assert_eq!(bounds(cx, "RowDropLine"), None);
    }

    let start = center(cx, "Tab(2)");
    let slipped = start + point(px(4.0), px(1.0));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(slipped, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(slipped, MouseButton::Left, Modifiers::none());
    assert_eq!(fake.events.take(), [Event::Click(Nav::Tab(2))]);
}

#[gpui::test]
fn a_page_gets_clicks_keys_and_typed_text(cx: &mut TestAppContext) {
    let (fake, handle, cx) = setup(1, cx);
    let page = Rc::new(FakePage::default());
    fake.page.replace(Some(page.clone()));
    handle.refresh();
    cx.run_until_parked();

    let content = cx.debug_bounds("Content").unwrap();
    click(cx, f32::from(content.left()) + 40.0, 300.0);
    assert_eq!(
        page.clicks.take(),
        [Point::new(40.0, 300.0 - f32::from(content.top()))]
    );
    assert!(fake.events.take().is_empty(), "the page keeps its clicks");

    cx.simulate_input("mus");
    assert_eq!(page.query.borrow().as_str(), "mus");
    cx.simulate_keystrokes("left down escape");
    assert_eq!(page.keys.take(), [Key::Left, Key::Down, Key::Escape]);
    cx.simulate_input("x");
    assert_eq!(
        page.query.borrow().as_str(),
        "muxs",
        "an unused arrow still moves the caret"
    );
}
