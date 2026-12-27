use muxkat_shared::{
    core::{
        app::App,
        group,
        settings::{AppSettings, GroupId, ShortcutModifier, ThemeMode},
    },
    ui::{
        geometry::{Point, Rect, ScaleFactor, Size},
        input::Key,
        layout::{PickerLayout, ShellLayout, WindowControls},
        rendering::{DrawOp, IconId, RecordingCanvas},
        theme::Palette,
        views::{picker, settings_page, shell},
    },
};

#[test]
fn the_title_bar_the_sidebar_and_the_content_meet_without_overlapping() {
    let viewport = Size::new(1000.0, 700.0);
    let layout = ShellLayout::new(viewport, false, WindowControls::Drawn);
    assert_eq!(layout.title_bar.bounds.top(), 0.0);
    assert_eq!(layout.title_bar.bounds.bottom(), layout.sidebar.top());
    let buttons = layout.title_bar.caption_buttons.unwrap();
    assert!(layout.title_bar.toggle_sidebar.right() < buttons.minimize.left());
    assert_eq!(buttons.minimize.right(), buttons.maximize.left());
    assert_eq!(buttons.maximize.right(), buttons.close.left());
    assert_eq!(buttons.close.right(), viewport.width);
    assert_eq!(layout.sidebar.right(), layout.content.left());
    assert_eq!(layout.settings.bottom(), layout.content.bottom());
}

#[test]
fn a_monitor_scales_logical_units_to_whole_pixels() {
    let rect = Rect::from_ltrb(224.0, 48.0, 990.0, 690.5);
    for (dpi, physical) in [
        (96, (224, 48, 990, 691)),
        (120, (280, 60, 1238, 863)),
        (192, (448, 96, 1980, 1381)),
    ] {
        assert_eq!(ScaleFactor::from_dpi(dpi).to_physical_ltrb(rect), physical);
    }
}

#[test]
fn a_compact_sidebar_leaves_its_width_to_the_content() {
    let viewport = Size::new(1000.0, 700.0);
    let [expanded, compact] =
        [false, true].map(|compact| ShellLayout::new(viewport, compact, WindowControls::Drawn));
    assert!(compact.sidebar.right() < expanded.sidebar.right());
    assert_eq!(compact.content.left(), compact.sidebar.right());
    assert_eq!(compact.content.right(), expanded.content.right());
    assert!(compact.settings.right() < compact.sidebar.right());
}

#[test]
fn the_title_bar_moves_the_frame_except_at_its_buttons_and_top_edge() {
    let viewport = Size::new(1000.0, 600.0);
    let layout = ShellLayout::new(viewport, false, WindowControls::Drawn);
    let hit = |is_maximized, point| shell::hit_chrome(&layout, viewport, is_maximized, point);
    assert_eq!(hit(false, Point::new(2.0, 2.0)), shell::ChromeHit::TopLeft);
    assert_eq!(
        hit(false, Point::new(998.0, 2.0)),
        shell::ChromeHit::TopRight
    );
    assert_eq!(hit(false, Point::new(500.0, 2.0)), shell::ChromeHit::Top);
    assert_eq!(hit(true, Point::new(500.0, 2.0)), shell::ChromeHit::Caption);
    assert_eq!(
        hit(false, Point::new(500.0, 22.0)),
        shell::ChromeHit::Caption
    );
    let buttons = layout.title_bar.caption_buttons.as_ref().unwrap();
    for button in [
        layout.title_bar.toggle_sidebar,
        buttons.minimize,
        buttons.maximize,
        buttons.close,
        layout.settings,
    ] {
        assert_eq!(hit(false, button.center()), shell::ChromeHit::Client);
    }
}

#[test]
fn buttons_drawn_by_the_system_get_room_on_the_left() {
    let viewport = Size::new(1000.0, 700.0);
    let win_layout = ShellLayout::new(viewport, false, WindowControls::Drawn);
    let native_left_layout =
        ShellLayout::new(viewport, false, WindowControls::Native { inset_width: 78 });
    assert!(win_layout.title_bar.caption_buttons.is_some());
    assert!(native_left_layout.title_bar.caption_buttons.is_none());
    assert!(native_left_layout.title_bar.toggle_sidebar.left() >= 78.0);
    assert!(native_left_layout.title_bar.title.right() > win_layout.title_bar.title.right());
}

struct FakeWindows {
    open_elsewhere: &'static str,
}

impl shell::Windows<&'static str> for FakeWindows {
    fn icon(&mut self, _: &App) -> Option<IconId> {
        None
    }
    fn title(&mut self, title: &&'static str) -> String {
        title.to_string()
    }
    fn is_open(&mut self, app: &App) -> bool {
        app.name == self.open_elsewhere
    }
}

#[test]
fn tabs_of_the_same_app_use_window_names_and_closed_apps_are_marked() {
    let app = |name: &str| App::from_path(format!("{name}.exe"), Some(name.into()));
    let mut state: group::Group<&'static str> = group::Group::default();
    for (name, title) in [
        ("Chrome", Some("Inbox - Chrome")),
        ("Chrome", Some("Pull requests - Chrome")),
        ("Chrome", None),
        ("Slack", Some("general - Slack")),
        ("Notes", None),
        ("Music", None),
    ] {
        let id = state.add_tab(app(name)).unwrap();
        if let Some(title) = title {
            assert_eq!(state.attach(id, title), None);
        }
    }
    let frame = shell::FrameContext {
        screen: shell::Screen::Group,
        maximized: false,
        has_selected_window: false,
        controls: WindowControls::Drawn,
    };
    let mut windows = FakeWindows {
        open_elsewhere: "Notes",
    };
    let view = shell::view(&state, frame, &mut windows);
    let tabs: Vec<_> = view
        .tabs
        .iter()
        .map(|t| (t.name.as_str(), t.detail.as_deref(), t.is_open))
        .collect();
    assert_eq!(
        tabs,
        [
            ("Inbox", Some("Chrome"), true),
            ("Pull requests", Some("Chrome"), true),
            ("Chrome", None, false),
            ("Slack", Some("general"), true),
            ("Notes", None, true),
            ("Music", None, false),
        ]
    );

    let slots: Vec<_> = (0..tabs.len())
        .map(|i| {
            let slot = view.slot(i).unwrap();
            (slot.position, slot.is_closed)
        })
        .collect();
    assert_eq!(
        slots,
        [
            (0, false),
            (1, false),
            (4, true),
            (2, false),
            (3, false),
            (5, true),
        ],
        "closed apps come after the open ones and keep their order"
    );
    assert_eq!(view.slot(6), None);

    let name_color = |is_open| shell::look::row_name(is_open, Palette::dark()).color;
    assert_ne!(
        name_color(true),
        name_color(false),
        "a tab whose app is closed must not look like an open one"
    );

    state.toggle_sidebar().unwrap();
    let compact = shell::view(&state, frame, &mut windows);
    assert_eq!(
        compact.tabs[0].name, "Chrome",
        "a name nobody sees is not read"
    );
}

#[test]
fn picker_grid_filtering_keyboard_navigation_hit_testing_and_rendering() {
    let panel = Rect::from_ltrb(118.0, 48.0, 986.0, 686.0);
    let mut entries = vec![
        picker::Entry {
            name: "Editor".into(),
            detail: "Project notes".into(),
            id_hint: None,
            is_window: true,
            icon: Some(IconId(1)),
        },
        picker::Entry {
            name: "Music".into(),
            detail: String::new(),
            id_hint: Some("Media!Player".into()),
            is_window: false,
            icon: Some(IconId(2)),
        },
    ];
    for i in 0..18 {
        entries.push(picker::Entry {
            name: format!("Tool {i}"),
            detail: String::new(),
            id_hint: None,
            is_window: false,
            icon: None,
        });
    }
    let model = picker::View {
        is_replace: false,
        loading: false,
        loaded_icons: 2,
        entries,
    };

    let mut ui = picker::State::default();
    let layout = ui.layout(panel, &model);
    assert_eq!(layout.headings.len(), 2);
    assert_eq!(layout.tiles.len(), 20);
    assert!(layout.browse.is_some());
    assert!(layout.search_box.right() < layout.browse.unwrap().left());
    assert!(layout.max_offset > 0.0);
    assert!(layout.scrollbar.is_some());
    assert_eq!(layout.tiles[1].bounds.top(), layout.tiles[2].bounds.top());
    assert!(layout.tiles[1].bounds.right() < layout.tiles[2].bounds.left());

    assert_eq!(
        picker::State::hit_test(&layout, layout.close.center()),
        Some(picker::Message::Cancel)
    );
    let browse = layout.browse.unwrap();
    assert_eq!(
        picker::State::hit_test(&layout, browse.center()),
        Some(picker::Message::Browse)
    );
    assert_eq!(
        picker::State::hit_test(&layout, layout.tiles[0].bounds.center()),
        Some(picker::Message::Choose(0))
    );

    assert_eq!(ui.handle_key(&layout, Key::Down), (None, true));
    assert_eq!(ui.cursor(), Some(0));
    assert_eq!(ui.handle_key(&layout, Key::Down), (None, true));
    assert_eq!(ui.cursor(), Some(1));
    assert_eq!(ui.handle_key(&layout, Key::Right), (None, true));
    assert_eq!(ui.cursor(), Some(2));
    assert_eq!(
        ui.handle_key(&layout, Key::Enter),
        (Some(picker::Message::Choose(2)), false)
    );

    ui.set_query("MEDIA!");
    let filtered = ui.layout(panel, &model);
    assert_eq!(filtered.tiles.len(), 1);
    assert_eq!(filtered.tiles[0].entry, 1);
    assert_eq!(
        ui.handle_key(&filtered, Key::Enter),
        (Some(picker::Message::Choose(1)), false)
    );

    ui.set_query("");
    let full = ui.layout(panel, &model);
    let mut canvas = RecordingCanvas::new();
    picker::paint(&mut canvas, &model, &ui, &full, Palette::dark());
    assert!(canvas.texts().contains(&"Add an app"));
    assert!(canvas.texts().contains(&"Open windows"));
    assert!(canvas.texts().contains(&"Editor"));
}

#[test]
fn settings_controls_stay_inside_the_panel_without_overlapping_at_any_width() {
    let mut settings = AppSettings::default();
    settings.add_group("Second".into());
    // 648 is the settings width in the smallest window the app allows.
    for width in [648.0, 759.0, 760.0, 968.0, 1600.0] {
        for section in settings_page::Section::ALL {
            let mut state = settings_page::State::new(section);
            let output = settings_page::paint(
                &mut RecordingCanvas::new(),
                Size::new(width, 4000.0),
                &state,
                &settings,
                Palette::dark(),
            );
            state.apply_paint_output(output);
            let hits = state.hits();
            for (i, a) in hits.iter().enumerate() {
                assert!(
                    a.rect.left() >= 0.0 && a.rect.right() <= width - 24.0,
                    "{section:?} at {width}: {:?} leaves the panel",
                    a.action
                );
                for b in &hits[i + 1..] {
                    assert!(
                        a.rect.intersect(b.rect).is_empty(),
                        "{section:?} at {width}: {:?} overlaps {:?}. Place buttons in a row with trailing_buttons.",
                        a.action,
                        b.action
                    );
                }
            }
        }
    }
}

#[test]
fn picker_uses_the_active_theme() {
    let pal = Palette::light();
    let model = picker::View {
        is_replace: false,
        loading: false,
        loaded_icons: 0,
        entries: vec![],
    };
    let state = picker::State::default();
    let layout = state.layout(Rect::new(0.0, 0.0, 800.0, 600.0), &model);
    let mut canvas = RecordingCanvas::new();
    picker::paint(&mut canvas, &model, &state, &layout, pal);
    let title = canvas.ops.iter().find_map(|op| match op {
        DrawOp::DrawText { text, style, .. } if text == "Add an app" => Some(style.color),
        _ => None,
    });
    assert_eq!(title, Some(pal.text));
}

#[test]
fn settings_pages_scroll_take_keys_and_change_the_settings() {
    let mut settings = AppSettings::default();

    let mut state = settings_page::State::new(settings_page::Section::General);
    let viewport = Size::new(920.0, 560.0);

    for section in settings_page::Section::ALL {
        state.reset_to_section(section);
        let mut canvas = RecordingCanvas::new();
        let output =
            settings_page::paint(&mut canvas, viewport, &state, &settings, Palette::dark());
        state.apply_paint_output(output);
        assert!(canvas.texts().contains(&section.label()));
        assert!(!state.hits().is_empty());
    }

    for i in 1..12 {
        settings.add_group(format!("Group {i}"));
    }
    state.reset_to_section(settings_page::Section::Groups);
    let output = settings_page::paint(
        &mut RecordingCanvas::new(),
        viewport,
        &state,
        &settings,
        Palette::dark(),
    );
    state.apply_paint_output(output);
    assert!(state.max_scroll() > 0.0);
    state.scroll_by(96.0);
    assert!(state.scroll_y() > 0.0);
    let output = settings_page::paint(
        &mut RecordingCanvas::new(),
        viewport,
        &state,
        &settings,
        Palette::dark(),
    );
    state.apply_paint_output(output);
    for hit in state.hits().iter().filter(|hit| !hit.rect.is_empty()) {
        assert!(
            hit.rect.top() >= 0.0 && hit.rect.bottom() <= viewport.height,
            "{:?} takes clicks where it is scrolled out of view",
            hit.action
        );
    }

    assert_eq!(
        state.handle_key(Key::Digit(2)),
        settings_page::KeyOutcome::Action(settings_page::Message::SelectSection(
            settings_page::Section::Groups
        ))
    );
    assert_eq!(
        state.handle_key(Key::Digit(3)),
        settings_page::KeyOutcome::None
    );
    assert_eq!(
        state.handle_key(Key::Escape),
        settings_page::KeyOutcome::BackToGroup
    );

    assert_eq!(settings.theme, ThemeMode::System);
    assert!(state.update(settings_page::Message::CycleTheme, &mut settings));
    assert_eq!(settings.theme, ThemeMode::Dark);

    assert_eq!(settings.shortcut_modifier, ShortcutModifier::Alt);
    assert!(state.update(settings_page::Message::CycleModifier, &mut settings));
    assert_eq!(settings.shortcut_modifier, ShortcutModifier::CtrlAlt);

    assert!(state.update(settings_page::Message::CreateGroup, &mut settings));
    assert_eq!(settings.groups.len(), 13);

    assert!(
        settings_page::Message::DeleteGroup(GroupId::new("work"))
            .confirmation_prompt()
            .is_some()
    );
}

#[test]
fn picker_layout_handles_empty_sections_without_overflow() {
    let panel = Rect::new(0.0, 0.0, 800.0, 600.0);
    let layout = PickerLayout::new(panel, false, &[], 50.0);
    assert_eq!(layout.offset, 0.0);
    assert_eq!(layout.max_offset, 0.0);
    assert!(layout.scrollbar.is_none());
    assert!(layout.browse.is_none());
    assert!(layout.tiles.is_empty());
}

#[test]
fn taskbar_merging_is_off_by_default_and_only_offered_on_windows() {
    let mut canvas = RecordingCanvas::new();
    let mut state = settings_page::State::new(settings_page::Section::Groups);
    let mut settings = AppSettings::default();
    let _ = settings_page::paint(
        &mut canvas,
        Size::new(900.0, 900.0),
        &state,
        &settings,
        Palette::dark(),
    );
    let offered = canvas.texts().contains(&"Merge taskbar buttons");
    assert_eq!(offered, cfg!(windows));

    let saved: AppSettings = serde_json::from_str("{}").unwrap();
    assert!(!saved.merge_taskbar_buttons && !settings.merge_taskbar_buttons);
    let toggle = settings_page::Message::ToggleTaskbarMerge;
    assert!(state.update(toggle, &mut settings));
    assert!(settings.merge_taskbar_buttons);
}
