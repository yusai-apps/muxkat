use super::{ManagedWindow, layout, needs_restore, show};
use crate::{
    app::{
        Session, manager,
        picker::{self, Picker},
        settings_page,
    },
    platform::windows::{
        app_windows::{is_groupable, window_identity},
        catalog::{app_from_executable, launch_app},
        dialogs::pick_executable,
    },
};
use muxkat_shared::{
    core::{
        app::{App, Identity},
        group::{Group, TabId},
    },
    session::{Choice, Platform},
};
use std::sync::Arc;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

#[derive(Clone, Copy)]
pub struct Win32Platform(pub HWND);

impl Platform for Win32Platform {
    type Window = HWND;
    type ManagedWindow = ManagedWindow;
    type Picker = Picker;

    fn visible(&self) -> bool {
        !needs_restore(self.0)
    }

    fn show(&self) {
        show(self.0);
    }

    fn show_in_background(&self, session: &Session) {
        // Showing the frame normally would take keyboard focus back from the app.
        let mut manager = manager::snapshot();
        manager.replace_session(self.0, session);
        manager::store(manager);
        unsafe {
            ShowWindow(self.0, SW_SHOWNOACTIVATE);
        }
    }

    fn matching(&self, app: &Arc<App>) -> Result<Vec<Choice<HWND>>, String> {
        picker::open_windows(app)
    }

    fn launch(&self, app: &App) -> Result<(), String> {
        // Windows only lets the foreground process hand focus to the app it starts.
        show(self.0);
        launch_app(app, self.0)
    }

    fn available(&self, window: &HWND, app: &Identity) -> bool {
        is_groupable(*window) && window_identity(*window).is_some_and(|id| app.matches(&id))
    }

    fn browse(&self) -> Result<Option<Arc<App>>, String> {
        Ok(pick_executable(self.0)?.map(app_from_executable))
    }

    fn discover(&self, already_added: Vec<Identity>) -> Result<Picker, String> {
        Picker::new(self.0, already_added)
    }

    fn pick_window(&self, id: TabId, choices: Vec<Choice<HWND>>) -> Picker {
        Picker::windows(self.0, id, choices)
    }

    fn bind(&self, window: HWND) -> Result<ManagedWindow, String> {
        ManagedWindow::bind(window)
    }

    fn live(&self, window: &ManagedWindow) -> bool {
        window.live()
    }

    fn can_activate(&self, window: &ManagedWindow) -> bool {
        window.live()
    }

    fn has_focus(&self, window: &ManagedWindow) -> bool {
        unsafe { GetForegroundWindow() == window.handle }
    }

    fn activate(&self, window: &ManagedWindow) -> Result<(), String> {
        window.activate(self.0, layout::area(self.0)?)
    }

    fn release(&self, window: ManagedWindow) -> Result<(), String> {
        window.release()
    }

    fn forget(&self, window: ManagedWindow) {
        window.detach();
    }

    fn open_settings(&self, group: &Group<ManagedWindow>) -> Result<(), String> {
        settings_page::open(group.store().clone(), group.settings().clone());
        show(self.0);
        Ok(())
    }
}
