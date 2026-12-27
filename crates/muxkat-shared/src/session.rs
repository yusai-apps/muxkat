use crate::{
    core::{
        app::{App, Identity},
        group::{self, ConnectOutcome, Effect, Message, TabId, WindowOpenedOutcome},
        window_name::window_labels,
    },
    ui::{
        rendering::IconId,
        views::{picker as picker_view, shell},
    },
};
use std::{rc::Rc, sync::Arc};

const WINDOW_GONE: &str =
    "That window is no longer available. Close this list and open it again to refresh it.";
const TAB_GONE: &str = "That tab is no longer in the group.";

pub fn load_error(error: std::io::Error) -> String {
    format!("Could not read saved settings. {error}")
}

pub fn save_error(error: std::io::Error) -> String {
    format!("Could not save settings. {error}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice<W> {
    pub app: Arc<App>,
    pub window: Option<W>,
    pub title: String,
}

impl<W> Choice<W> {
    pub fn installed(app: Arc<App>) -> Self {
        Self {
            app,
            window: None,
            title: String::new(),
        }
    }

    fn is_window_of(&self, app: &App) -> bool {
        self.window.is_some() && self.app.identity.matches(&app.identity)
    }
}

/// Picker tiles. The windows of an app that has several lead with their own names, because the
/// app's name can't tell them apart.
pub fn entries<W>(
    choices: &[Choice<W>],
    mut icon_for: impl FnMut(&App) -> Option<IconId>,
) -> Vec<picker_view::Entry> {
    choices
        .iter()
        .map(|choice| {
            let app = &choice.app;
            let several = choice.window.is_some()
                && choices.iter().filter(|c| c.is_window_of(app)).count() > 1;
            let (name, detail) = window_labels(&app.name, Some(&choice.title), several);
            picker_view::Entry {
                name: name.into(),
                detail: detail.unwrap_or_default().into(),
                id_hint: app.identity.id.clone(),
                is_window: choice.window.is_some(),
                icon: icon_for(app),
            }
        })
        .collect()
}

pub fn catalog<W>(
    open: Vec<Choice<W>>,
    installed: Vec<Arc<App>>,
    already_added: &[Identity],
) -> Vec<Choice<W>> {
    let closed: Vec<_> = installed
        .into_iter()
        .filter(|app| {
            !open.iter().any(|c| app.identity.matches(&c.app.identity))
                && !already_added.iter().any(|id| app.identity.matches(id))
        })
        .map(Choice::installed)
        .collect();
    open.into_iter().chain(closed).collect()
}

pub trait PickerPage {
    type Window;

    fn target_tab(&self) -> Option<TabId>;
    fn choice(&self, index: usize) -> Option<Choice<Self::Window>>;
}

/// What a session needs from the operating system. One value stands for one frame.
pub trait Platform: Sized {
    /// An app window that is not in a group yet.
    type Window: Clone + PartialEq;
    /// An app window that `bind` took into a group.
    type ManagedWindow: Clone;
    type Picker: PickerPage<Window = Self::Window>;

    fn visible(&self) -> bool;
    fn show(&self);
    fn show_in_background(&self, session: &Session<Self>);

    /// The open windows of an app that are not in a group.
    fn matching(&self, app: &Arc<App>) -> Result<Vec<Choice<Self::Window>>, String>;
    fn launch(&self, app: &App) -> Result<(), String>;
    fn available(&self, window: &Self::Window, app: &Identity) -> bool;
    fn browse(&self) -> Result<Option<Arc<App>>, String>;
    fn discover(&self, already_added: Vec<Identity>) -> Result<Self::Picker, String>;
    fn pick_window(&self, id: TabId, choices: Vec<Choice<Self::Window>>) -> Self::Picker;

    fn bind(&self, window: Self::Window) -> Result<Self::ManagedWindow, String>;
    /// Whether the window is still open. A tab loses a window that is not.
    fn live(&self, managed: &Self::ManagedWindow) -> bool;
    /// Whether an open window can come to the front, or its app has to show it first.
    fn can_activate(&self, managed: &Self::ManagedWindow) -> bool;
    fn has_focus(&self, managed: &Self::ManagedWindow) -> bool;
    fn activate(&self, managed: &Self::ManagedWindow) -> Result<(), String>;
    /// Gives a window back and puts it where it was before `bind`.
    fn release(&self, managed: Self::ManagedWindow) -> Result<(), String>;
    /// Gives a window back without touching it, because it is closed or hidden.
    fn forget(&self, managed: Self::ManagedWindow);

    fn open_settings(&self, group: &group::Group<Self::ManagedWindow>) -> Result<(), String>;
}

pub enum Screen<P> {
    Group,
    Settings,
    Picker(Rc<P>),
}

impl<P> Clone for Screen<P> {
    fn clone(&self) -> Self {
        match self {
            Self::Group => Self::Group,
            Self::Settings => Self::Settings,
            Self::Picker(page) => Self::Picker(page.clone()),
        }
    }
}

impl<P> Screen<P> {
    pub fn picker(&self) -> Option<&Rc<P>> {
        match self {
            Self::Picker(page) => Some(page),
            Self::Group | Self::Settings => None,
        }
    }

    pub fn is_group(&self) -> bool {
        matches!(self, Self::Group)
    }

    pub fn is_settings(&self) -> bool {
        matches!(self, Self::Settings)
    }
}

pub struct Session<D: Platform> {
    pub group: group::Group<D::ManagedWindow>,
    pub screen: Screen<D::Picker>,
}

impl<D: Platform> Clone for Session<D> {
    fn clone(&self) -> Self {
        Self {
            group: self.group.clone(),
            screen: self.screen.clone(),
        }
    }
}

impl<D: Platform> Default for Session<D> {
    fn default() -> Self {
        Self::new(group::Group::default())
    }
}

impl<D: Platform> Session<D> {
    pub fn new(group: group::Group<D::ManagedWindow>) -> Self {
        Self {
            group,
            screen: Screen::Group,
        }
    }

    pub fn windows(&self) -> impl Iterator<Item = &D::ManagedWindow> {
        self.group.tabs().iter().filter_map(|t| t.window())
    }

    pub fn selected(&self) -> Option<&D::ManagedWindow> {
        self.group.selected_window(self.screen.is_group())
    }

    pub fn screen_view(&self) -> shell::Screen {
        match &self.screen {
            Screen::Group => shell::Screen::Group,
            Screen::Settings => shell::Screen::Settings,
            Screen::Picker(page) => shell::Screen::Picker {
                tab: page.target_tab().and_then(|id| self.group.tab_index(id)),
            },
        }
    }

    pub fn can_cancel(&self) -> bool {
        !self.screen.is_group() || self.group.pending_tab().is_some()
    }

    pub fn awaits_window(&self) -> bool {
        self.group.pending_tab().is_some() || self.group.has_rebind_candidate()
    }

    pub fn row_to_reveal(&self, previous: &Self) -> Option<usize> {
        let changed = !previous.screen.is_group()
            || previous.group.active_tab() != self.group.active_tab()
            || previous.group.pending_tab() != self.group.pending_tab();
        (self.screen.is_group() && changed)
            .then(|| self.group.pending_index().or(self.group.active_index()))
            .flatten()
    }

    pub fn cancel(&mut self) {
        self.screen = Screen::Group;
        self.group.clear_pending();
    }

    /// Puts every window back where it was, even if some of them fail.
    pub fn release_all(&mut self, platform: &D) -> Result<(), String> {
        self.cancel();
        let windows = self.group.detach_all();
        let released = windows.into_iter().map(|t| platform.release(t));
        released.fold(Ok(()), Result::and)
    }

    /// Fills a saved tab with the window the user just brought to the front.
    pub fn adopt(&mut self, platform: &D, id: TabId, window: D::Window) -> Result<(), String> {
        self.replace_window(platform, id, window)
    }

    fn replace_window(&mut self, platform: &D, id: TabId, window: D::Window) -> Result<(), String> {
        let managed = platform.bind(window)?;
        if let Some(replaced) = self.group.attach(id, managed) {
            platform.forget(replaced);
        }
        Ok(())
    }

    pub fn retain_live(&mut self, platform: &D) {
        self.group
            .retain_live(|t| platform.live(t), |t| platform.forget(t));
    }

    pub fn update(&mut self, platform: &D, message: Message) -> Result<(), String> {
        let effects = self.group.update(message).map_err(save_error)?;
        for effect in effects {
            match effect {
                Effect::ActivateTab(id) => self.activate_or_reconnect(platform, id)?,
                Effect::ConnectTab(id) => self.connect(platform, id)?,
                Effect::OpenAppPicker => self.open_picker(platform)?,
                Effect::OpenSettings => {
                    platform.open_settings(&self.group)?;
                    self.screen = Screen::Settings;
                }
                Effect::ReturnToGroup => self.cancel(),
                Effect::FocusSelected => self.focus_selected(platform)?,
                Effect::Release(managed) => platform.release(managed)?,
                Effect::CancelPickerIfTargeting(id) => {
                    if self.replaced_tab() == Some(id) {
                        self.cancel();
                    }
                }
            }
        }
        Ok(())
    }

    pub fn handle_picker(
        &mut self,
        platform: &D,
        message: picker_view::Message,
    ) -> Result<(), String> {
        let choice = match message {
            picker_view::Message::Cancel => return self.update(platform, Message::Cancel),
            picker_view::Message::Browse => platform.browse()?.map(Choice::installed),
            picker_view::Message::Choose(index) => {
                self.screen.picker().and_then(|p| p.choice(index))
            }
        };
        choice.map_or(Ok(()), |choice| self.add(platform, choice))
    }

    pub fn add(&mut self, platform: &D, choice: Choice<D::Window>) -> Result<(), String> {
        if let Some(window) = &choice.window
            && !platform.available(window, &choice.app.identity)
        {
            return Err(WINDOW_GONE.into());
        }
        let id = match self.replaced_tab() {
            Some(id) if self.group.tab(id).is_none() => {
                self.cancel();
                return Err(TAB_GONE.into());
            }
            Some(id) => id,
            None => match self
                .group
                .find_unattached_matching(&choice.app.identity, |t| platform.live(t))
            {
                Some(id) => id,
                None => self.group.add_tab(choice.app).map_err(save_error)?,
            },
        };
        self.cancel();
        match choice.window {
            Some(window) => self.attach(platform, id, window),
            None => self.connect(platform, id),
        }
    }

    pub fn window_opened(
        &mut self,
        platform: &D,
        window: D::Window,
        identity: &Identity,
    ) -> Result<bool, String> {
        let opened = self.group.window_opened(
            identity,
            platform.visible(),
            |t| platform.live(t),
            || platform.bind(window),
        )?;
        let (launched, replaced) = match opened {
            WindowOpenedOutcome::Activate { id, replaced } => (Some(id), replaced),
            WindowOpenedOutcome::Rebound { replaced } => (None, replaced),
            WindowOpenedOutcome::Ignored => return Ok(false),
        };
        if let Some(replaced) = replaced {
            platform.forget(replaced);
        }
        match launched {
            Some(id) => {
                self.screen = Screen::Group;
                self.activate(platform, id)?;
            }
            // The focus change was reported before the window belonged to a tab.
            None => {
                self.window_focused(platform, |t| platform.has_focus(t));
            }
        }
        Ok(true)
    }

    pub fn window_focused(
        &mut self,
        platform: &D,
        matches: impl Fn(&D::ManagedWindow) -> bool,
    ) -> bool {
        if !self.group.window_focused(matches) {
            return false;
        }
        self.screen = Screen::Group;
        if !platform.visible() {
            platform.show_in_background(self);
        }
        true
    }

    fn replaced_tab(&self) -> Option<TabId> {
        self.screen.picker().and_then(|p| p.target_tab())
    }

    fn open_picker(&mut self, platform: &D) -> Result<(), String> {
        let added = self
            .group
            .tabs()
            .iter()
            .map(|t| t.app().identity.clone())
            .collect();
        self.screen = Screen::Picker(Rc::new(platform.discover(added)?));
        platform.show();
        Ok(())
    }

    fn focus_selected(&self, platform: &D) -> Result<(), String> {
        match self.selected() {
            Some(managed) if platform.visible() && platform.can_activate(managed) => {
                platform.activate(managed)
            }
            _ => Ok(()),
        }
    }

    fn activate_or_reconnect(&mut self, platform: &D, id: TabId) -> Result<(), String> {
        self.retain_live(platform);
        let managed = self.group.tab(id).and_then(|t| t.window());
        if managed.is_some_and(|t| platform.can_activate(t)) {
            return self.activate(platform, id);
        }
        if managed.is_some()
            && let Some(managed) = self.group.detach_tab(id)
        {
            platform.forget(managed);
        }
        self.connect(platform, id)
    }

    fn connect(&mut self, platform: &D, id: TabId) -> Result<(), String> {
        let connection =
            self.group
                .connect(id, |app| platform.matching(app), |app| platform.launch(app))?;
        match connection {
            ConnectOutcome::Attach(choice) => {
                let window = choice.window.ok_or(WINDOW_GONE)?;
                self.attach(platform, id, window)
            }
            ConnectOutcome::Pick {
                choices,
                show_frame,
            } => {
                self.screen = Screen::Picker(Rc::new(platform.pick_window(id, choices)));
                if show_frame || !platform.visible() {
                    platform.show();
                }
                Ok(())
            }
            ConnectOutcome::Waiting => {
                if !platform.visible() {
                    platform.show();
                }
                Ok(())
            }
            ConnectOutcome::MissingTab => Ok(()),
        }
    }

    fn attach(&mut self, platform: &D, id: TabId, window: D::Window) -> Result<(), String> {
        if self.group.tab(id).is_none() {
            return Err(TAB_GONE.into());
        }
        self.replace_window(platform, id, window)?;
        self.cancel();
        self.activate(platform, id)
    }

    fn activate(&mut self, platform: &D, id: TabId) -> Result<(), String> {
        let Some(managed) = self.group.tab(id).and_then(|t| t.window()).cloned() else {
            return Ok(());
        };
        if !platform.visible() {
            platform.show();
        }
        platform.activate(&managed)?;
        self.group.set_active(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
