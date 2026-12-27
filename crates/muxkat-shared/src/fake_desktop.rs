//! A desktop without real windows. Windows and frames are numbers, and every request is logged.
use crate::{
    core::{
        app::{App, Identity},
        group::{Group, TabId},
        settings::FrameBounds,
    },
    session::{Choice, PickerPage, Platform, Session},
    window_manager::{Desktop, Front, ScreenPoint, WindowManager},
};
use std::{
    cell::{Cell, RefCell},
    ops::Deref,
    rc::Rc,
    sync::Arc,
};

/// A window that cannot be released.
pub const STUCK: u32 = 666;

pub const BOUNDS: FrameBounds = FrameBounds {
    left: 10,
    top: 20,
    right: 910,
    bottom: 620,
    maximized: false,
};

#[derive(Default)]
pub struct FakePage {
    replaces: Option<TabId>,
    choices: Vec<Choice<u32>>,
}

impl PickerPage for FakePage {
    type Window = u32;

    fn target_tab(&self) -> Option<TabId> {
        self.replaces
    }

    fn choice(&self, index: usize) -> Option<Choice<u32>> {
        self.choices.get(index).cloned()
    }
}

#[derive(Default)]
pub struct State {
    open: RefCell<Vec<(u32, Identity)>>,
    in_groups: RefCell<Vec<u32>>,
    visible_frames: RefCell<Vec<(u32, Rc<Cell<bool>>)>>,
    pub closed_to_tray: RefCell<Vec<u32>>,
    pub minimized: RefCell<Vec<u32>>,
    /// Dialogs and the windows they belong to.
    pub dialogs: RefCell<Vec<(u32, u32)>>,
    pub focused: Cell<Option<u32>>,
    log: RefCell<Vec<String>>,
}

impl State {
    pub fn open(&self, window: u32, app: &App) {
        self.open.borrow_mut().push((window, app.identity.clone()));
    }

    pub fn close(&self, window: u32) {
        self.open.borrow_mut().retain(|(w, _)| *w != window);
        self.in_groups.borrow_mut().retain(|w| *w != window);
    }

    pub fn is_in_group(&self, window: u32) -> bool {
        self.in_groups.borrow().contains(&window)
    }

    fn identity_of(&self, window: u32) -> Option<Identity> {
        let open = self.open.borrow();
        let found = open.iter().find(|(w, _)| *w == window);
        found.map(|(_, id)| id.clone())
    }

    fn record(&self, event: impl Into<String>) {
        self.log.borrow_mut().push(event.into());
    }

    pub fn take_log(&self) -> Vec<String> {
        self.log.take()
    }
}

#[derive(Clone, Default)]
pub struct FakeDesktop(Rc<State>);

impl Deref for FakeDesktop {
    type Target = State;

    fn deref(&self) -> &State {
        &self.0
    }
}

impl Desktop for FakeDesktop {
    type Handle = u32;
    type Platform = FakePlatform;
    type Ui = ();

    fn platform(&self, frame: Option<u32>) -> FakePlatform {
        let visible = frame.map(|frame| {
            let mut frames = self.visible_frames.borrow_mut();
            match frames.iter().find(|(f, _)| *f == frame) {
                Some((_, visible)) => visible.clone(),
                None => {
                    let visible = Rc::new(Cell::new(true));
                    frames.push((frame, visible.clone()));
                    visible
                }
            }
        });
        FakePlatform {
            desktop: self.clone(),
            frame,
            visible: visible.unwrap_or_default(),
        }
    }

    fn store(&self, _: WindowManager<Self>) {
        self.record("store");
    }

    fn front(&self, frames: &[u32]) -> Front<u32, u32> {
        match self.focused.get() {
            Some(front) if frames.contains(&front) => Front::Frame(front),
            Some(front) if !self.minimized.borrow().contains(&front) => {
                let dialogs = self.dialogs.borrow();
                let owner = dialogs.iter().find(|(dialog, _)| *dialog == front);
                Front::Window {
                    window: front,
                    owner: owner.map_or(front, |(_, owner)| *owner),
                }
            }
            _ => Front::Nothing,
        }
    }

    fn is_groupable(&self, window: &u32) -> bool {
        self.identity_of(*window).is_some() && !self.is_in_group(*window)
    }

    fn identity(&self, window: &u32) -> Option<Identity> {
        self.identity_of(*window)
    }

    fn ungrouped(
        &self,
        wanted: impl Fn(&Identity) -> bool,
    ) -> Result<Vec<(u32, Identity)>, String> {
        let open = self.open.borrow().clone().into_iter();
        Ok(open
            .filter(|(w, id)| !self.is_in_group(*w) && wanted(id))
            .collect())
    }

    fn window(&self, managed: &u32) -> u32 {
        *managed
    }

    fn is_minimized(&self, managed: &u32) -> bool {
        self.minimized.borrow().contains(managed)
    }

    fn minimize(&self, managed: &u32) {
        self.minimized.borrow_mut().push(*managed);
        self.record(format!("minimize {managed}"));
    }

    fn hide(&self, frame: u32) {
        self.platform(Some(frame)).visible.set(false);
        self.record(format!("hide {frame}"));
    }

    fn raise(&self, frame: u32) -> Result<(), String> {
        self.record(format!("raise {frame}"));
        Ok(())
    }

    fn bounds(&self, _: u32) -> Option<FrameBounds> {
        Some(BOUNDS)
    }

    fn move_under(&self, frame: u32, point: ScreenPoint) -> Result<(), String> {
        self.record(format!("move {frame} under {},{}", point.x, point.y));
        Ok(())
    }
}

#[derive(Default)]
pub struct FakePlatform {
    desktop: FakeDesktop,
    frame: Option<u32>,
    pub visible: Rc<Cell<bool>>,
}

impl Deref for FakePlatform {
    type Target = State;

    fn deref(&self) -> &State {
        &self.desktop
    }
}

impl FakePlatform {
    pub fn with_windows(windows: &[(u32, &Arc<App>)]) -> Self {
        let platform = Self::default();
        platform.visible.set(true);
        for (window, app) in windows {
            platform.open(*window, app);
        }
        platform
    }

    fn record_frame(&self, event: &str) {
        self.record(match self.frame {
            Some(frame) => format!("{event} {frame}"),
            None => event.into(),
        });
    }
}

impl Platform for FakePlatform {
    type Window = u32;
    type ManagedWindow = u32;
    type Picker = FakePage;

    fn visible(&self) -> bool {
        self.visible.get()
    }

    fn show(&self) {
        self.visible.set(true);
        if self.frame.is_some() {
            self.focused.set(self.frame);
        }
        self.record_frame("show");
    }

    fn show_in_background(&self, _: &Session<Self>) {
        self.visible.set(true);
        self.record_frame("show in background");
    }

    fn matching(&self, app: &Arc<App>) -> Result<Vec<Choice<u32>>, String> {
        let ungrouped = self.desktop.ungrouped(|id| app.identity.matches(id))?;
        Ok(ungrouped
            .into_iter()
            .map(|(w, _)| Choice {
                app: app.clone(),
                window: Some(w),
                title: String::new(),
            })
            .collect())
    }

    fn launch(&self, app: &App) -> Result<(), String> {
        self.record(format!("launch {}", app.name));
        Ok(())
    }

    fn available(&self, window: &u32, app: &Identity) -> bool {
        self.identity_of(*window).is_some_and(|id| app.matches(&id))
    }

    fn browse(&self) -> Result<Option<Arc<App>>, String> {
        Ok(None)
    }

    fn discover(&self, _: Vec<Identity>) -> Result<FakePage, String> {
        Ok(FakePage::default())
    }

    fn pick_window(&self, id: TabId, choices: Vec<Choice<u32>>) -> FakePage {
        FakePage {
            replaces: Some(id),
            choices,
        }
    }

    fn bind(&self, window: u32) -> Result<u32, String> {
        self.in_groups.borrow_mut().push(window);
        Ok(window)
    }

    fn live(&self, managed: &u32) -> bool {
        self.identity_of(*managed).is_some()
    }

    fn can_activate(&self, managed: &u32) -> bool {
        self.live(managed) && !self.closed_to_tray.borrow().contains(managed)
    }

    fn has_focus(&self, managed: &u32) -> bool {
        self.focused.get() == Some(*managed)
    }

    fn activate(&self, managed: &u32) -> Result<(), String> {
        self.focused.set(Some(*managed));
        self.record(format!("activate {managed}"));
        Ok(())
    }

    fn release(&self, managed: u32) -> Result<(), String> {
        self.in_groups.borrow_mut().retain(|w| *w != managed);
        self.record(format!("release {managed}"));
        if managed == STUCK {
            return Err("stuck".into());
        }
        Ok(())
    }

    fn forget(&self, managed: u32) {
        self.in_groups.borrow_mut().retain(|w| *w != managed);
        self.record(format!("forget {managed}"));
    }

    fn open_settings(&self, _: &Group<u32>) -> Result<(), String> {
        self.record("settings");
        Ok(())
    }
}
