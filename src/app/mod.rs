//! What Muxkat does on every system. Everything that differs comes from `platform`.
mod backend;
pub mod controller;
pub mod drag;
pub mod events;
pub mod frames;
pub mod icons;
pub mod manager;
pub mod picker;
pub mod settings_page;

use crate::platform::{self, dialogs, hotkeys, theme};
use events::Event;
use gpui::{AsyncApp, QuitMode};
use muxkat_shared::{
    core::{menu::MenuItem, settings::Store},
    ui::theme::Palette,
    window_manager::{self, ManagedWindowOf, SessionOf, WindowOf},
};
use std::{
    cell::{Cell, RefCell},
    process::ExitCode,
};

pub type Desktop = platform::Desktop;
pub type FrameHandle = <Desktop as window_manager::Desktop>::Handle;
/// A window of another app.
pub type AppWindow = WindowOf<Desktop>;
pub type ManagedWindow = ManagedWindowOf<Desktop>;
pub type Session = SessionOf<Desktop>;
pub type Frame = window_manager::Frame<Desktop>;
pub type WindowManager = window_manager::WindowManager<Desktop>;

thread_local! {
    static GPUI: RefCell<Option<AsyncApp>> = const { RefCell::new(None) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

/// Runs once GPUI is idle. The system can call Muxkat while GPUI is updating.
pub fn with_gpui(f: impl FnOnce(&mut gpui::App) + 'static) {
    GPUI.with_borrow(|app| {
        if let Some(app) = app {
            app.spawn(async move |cx| cx.update(f)).detach();
        }
    });
}

pub fn palette() -> Palette {
    let theme = manager::read(|manager| manager.settings().map(|s| s.theme));
    theme::palette(theme.unwrap_or_default())
}

/// The menu in the taskbar's notification area or the menu bar. An `&` marks the access key.
pub fn status_menu(quit: &str) -> [MenuItem<'_, Event>; 3] {
    let toggle = if manager::read(WindowManager::is_visible) {
        "&Hide groups"
    } else {
        "&Show groups"
    };
    let item = |label, action, starts_group| MenuItem {
        label,
        action,
        enabled: true,
        starts_group,
    };
    [
        item(toggle, Event::ToggleVisibility, false),
        item("Se&ttings", Event::OpenSettings, true),
        item(quit, Event::Quit, true),
    ]
}

fn start() -> Result<(), String> {
    platform::start()?;
    let store = Store::in_app_data(&platform::app_data()?);
    let mut manager = WindowManager::load(Desktop::default(), &store)?;
    manager.set_shortcuts(hotkeys::update(manager.wanted_shortcuts()));
    controller::load_tab_icons(&manager);
    manager.find_unmanaged_windows()?;
    controller::open_new_frames(&manager);
    manager::store(manager);
    Ok(())
}

fn start_or_quit() -> bool {
    let Err(error) = start() else {
        return true;
    };
    FAILED.set(true);
    platform::stop();
    dialogs::alert(None, &error);
    with_gpui(|cx| cx.quit());
    false
}

pub fn run() -> ExitCode {
    let _system = match platform::prepare() {
        Ok(system) => system,
        Err(error) => {
            dialogs::alert(None, &error);
            return ExitCode::FAILURE;
        }
    };
    let application = gpui_platform::application().with_quit_mode(QuitMode::Explicit);
    application.on_reopen(|_| events::post(Event::Reopened));
    application.run(|cx| {
        muxkat_ui::init(cx);
        cx.set_reduce_motion(!theme::animations_enabled());
        GPUI.set(Some(cx.to_async()));
        cx.on_app_quit(|_| {
            controller::finish_before_exit();
            async {}
        })
        .detach();
        // Starting can show a dialog, which would re-enter GPUI from here.
        events::post(Event::Started);
    });
    if FAILED.get() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
