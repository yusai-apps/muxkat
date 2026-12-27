use super::{
    ax, catalog,
    desktop::{focused_window_of_other_app, frontmost_pid},
    dialogs, frame_window, layout,
    managed_window::{ManagedWindow, Window, is_managed},
};
use crate::app::{
    Session, manager,
    picker::{self, Picker},
    settings_page,
};
use muxkat_shared::{
    core::{
        app::{App, Identity},
        group::{Group, TabId},
    },
    session::{Choice, Platform},
};
use objc2_app_kit::NSWindow;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct MacPlatform(pub *mut NSWindow);

fn require_trust() -> Result<(), String> {
    if ax::trusted(false) {
        return Ok(());
    }
    ax::trusted(true);
    Err("Muxkat needs permission to move other apps' windows. Turn on Muxkat in System Settings > Privacy & Security > Accessibility, then try again.".into())
}

impl Platform for MacPlatform {
    type Window = Window;
    type ManagedWindow = ManagedWindow;
    type Picker = Picker;

    fn visible(&self) -> bool {
        frame_window::is_shown(self.0)
    }

    fn show(&self) {
        frame_window::focus(self.0);
    }

    fn show_in_background(&self, session: &Session) {
        // Showing the frame normally would take keyboard focus back from the app.
        let mut manager = manager::snapshot();
        manager.replace_session(self.0, session);
        manager::store(manager);
        layout::show_behind(self.0, session.selected());
    }

    fn matching(&self, app: &Arc<App>) -> Result<Vec<Choice<Window>>, String> {
        require_trust()?;
        picker::open_windows(app)
    }

    fn launch(&self, app: &App) -> Result<(), String> {
        // The frame waits for the app's window, and Escape cancels that.
        frame_window::take_keyboard(self.0);
        catalog::launch(app)
    }

    fn available(&self, window: &Window, app: &Identity) -> bool {
        !is_managed(&window.element)
            && ax::windows(window.pid).contains(&window.element)
            && catalog::identity_of(window.pid).is_some_and(|id| app.matches(&id))
    }

    fn browse(&self) -> Result<Option<Arc<App>>, String> {
        dialogs::pick_app()
            .map(|path| {
                catalog::app_at(&path).ok_or_else(|| "That is not a macOS application.".into())
            })
            .transpose()
    }

    fn discover(&self, already_added: Vec<Identity>) -> Result<Picker, String> {
        require_trust()?;
        Picker::new(self.0, already_added)
    }

    fn pick_window(&self, id: TabId, choices: Vec<Choice<Window>>) -> Picker {
        Picker::windows(self.0, id, choices)
    }

    fn bind(&self, window: Window) -> Result<ManagedWindow, String> {
        ManagedWindow::bind(window)
    }

    fn live(&self, managed: &ManagedWindow) -> bool {
        managed.live()
    }

    fn can_activate(&self, managed: &ManagedWindow) -> bool {
        managed.openable()
    }

    fn has_focus(&self, managed: &ManagedWindow) -> bool {
        !frame_window::has_keyboard()
            && frontmost_pid() == Some(managed.window.pid)
            && focused_window_of_other_app().as_ref() == Some(&managed.window)
    }

    fn activate(&self, managed: &ManagedWindow) -> Result<(), String> {
        let Some(area) = layout::area(self.0) else {
            return Ok(());
        };
        frame_window::give_up_keyboard();
        managed.activate(area)?;
        layout::stack_behind(self.0, managed);
        Ok(())
    }

    fn release(&self, managed: ManagedWindow) -> Result<(), String> {
        managed.release();
        Ok(())
    }

    fn forget(&self, managed: ManagedWindow) {
        managed.detach();
    }

    fn open_settings(&self, group: &Group<ManagedWindow>) -> Result<(), String> {
        settings_page::open(group.store().clone(), group.settings().clone());
        self.show();
        Ok(())
    }
}
