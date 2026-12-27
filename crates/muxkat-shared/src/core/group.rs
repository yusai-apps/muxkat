use crate::core::{
    app::{App, Identity},
    settings::{self, AppSettings, GroupId, SavedGroup, ShortcutModifier},
};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

mod lifecycle;
mod menu;
pub use lifecycle::{ConnectOutcome, WindowOpenedOutcome};
pub use menu::TabMenuItem;

static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TabId(u64);

impl TabId {
    fn next() -> Self {
        Self(NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabMenuAction {
    Detach,
    MoveUp,
    MoveDown,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Attachment<W> {
    #[default]
    Detached,
    Attached(W),
    Lost,
    /// A saved tab whose app has not been used since launch.
    Saved,
}

impl<W> Attachment<W> {
    pub fn window(&self) -> Option<&W> {
        match self {
            Self::Attached(window) => Some(window),
            Self::Detached | Self::Lost | Self::Saved => None,
        }
    }

    pub fn is_attached(&self) -> bool {
        matches!(self, Self::Attached(_))
    }

    pub fn is_lost(&self) -> bool {
        matches!(self, Self::Lost)
    }

    fn take_to(&mut self, next: Self) -> Option<W> {
        match std::mem::replace(self, next) {
            Self::Attached(window) => Some(window),
            Self::Detached | Self::Lost | Self::Saved => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tab<W> {
    id: TabId,
    app: Arc<App>,
    attachment: Attachment<W>,
}

impl<W> Tab<W> {
    fn new(app: Arc<App>) -> Self {
        Self {
            id: TabId::next(),
            app,
            attachment: Attachment::Detached,
        }
    }

    fn saved(app: App) -> Self {
        Self {
            attachment: Attachment::Saved,
            ..Self::new(Arc::new(app))
        }
    }

    pub fn id(&self) -> TabId {
        self.id
    }

    pub fn app(&self) -> &Arc<App> {
        &self.app
    }

    pub fn attachment(&self) -> &Attachment<W> {
        &self.attachment
    }

    pub fn window(&self) -> Option<&W> {
        self.attachment.window()
    }

    pub fn is_attached(&self) -> bool {
        self.attachment.is_attached()
    }

    pub fn is_lost(&self) -> bool {
        self.attachment.is_lost()
    }

    pub fn is_saved(&self) -> bool {
        matches!(self.attachment, Attachment::Saved)
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    SelectTab(TabId),
    SelectTabAt(usize),
    OpenAppPicker,
    DetachTab(TabId),
    MoveTab { id: TabId, position: usize },
    RemoveTab(TabId),
    ToggleSidebar,
    OpenSettings,
    Cancel,
}

#[derive(Debug)]
pub enum Effect<W> {
    ActivateTab(TabId),
    ConnectTab(TabId),
    OpenAppPicker,
    OpenSettings,
    ReturnToGroup,
    FocusSelected,
    Release(W),
    CancelPickerIfTargeting(TabId),
}

/// The shortcuts the group in use needs, one for each of its first `count` tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WantedShortcuts {
    pub count: usize,
    pub modifier: ShortcutModifier,
}

/// The shortcuts the system accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortcutRegistration {
    slots: [bool; 9],
    modifier: ShortcutModifier,
}

impl ShortcutRegistration {
    pub const SLOT_COUNT: usize = 9;

    pub fn is_registered(&self, index: usize) -> bool {
        self.slots.get(index).copied().unwrap_or(false)
    }

    pub fn modifier(&self) -> ShortcutModifier {
        self.modifier
    }

    pub fn set_slot(&mut self, index: usize, registered: bool) {
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = registered;
        }
    }

    pub fn set_modifier(&mut self, modifier: ShortcutModifier) {
        self.modifier = modifier;
    }
}

#[derive(Debug, Clone)]
pub struct Group<W> {
    id: GroupId,
    tabs: Vec<Tab<W>>,
    active: Option<TabId>,
    pending: Option<TabId>,
    shortcuts: ShortcutRegistration,
    settings: AppSettings,
    store: settings::Store,
}

impl<W> Default for Group<W> {
    fn default() -> Self {
        Self::from_settings(AppSettings::default())
    }
}

impl<W> Group<W> {
    pub fn from_settings(settings: AppSettings) -> Self {
        Self::with_store(settings, settings::Store::in_memory())
    }

    pub fn with_store(settings: AppSettings, store: settings::Store) -> Self {
        let id = settings.active_group().id.clone();
        Self::for_id(id, settings, store)
    }

    pub fn for_id(id: GroupId, settings: AppSettings, store: settings::Store) -> Self {
        let tabs = settings
            .group(&id)
            .map(|saved| saved.apps.iter().cloned().map(Tab::saved).collect())
            .unwrap_or_default();
        let mut shortcuts = ShortcutRegistration::default();
        shortcuts.set_modifier(settings.shortcut_modifier);
        Self {
            id,
            tabs,
            active: None,
            pending: None,
            shortcuts,
            settings,
            store,
        }
    }

    pub fn id(&self) -> &GroupId {
        &self.id
    }

    pub fn name(&self) -> &str {
        self.settings
            .group(&self.id)
            .map_or("", |saved: &SavedGroup| &saved.name)
    }

    pub fn update(&mut self, message: Message) -> io::Result<Vec<Effect<W>>> {
        match message {
            Message::SelectTab(id) => {
                if self.tab(id).is_none() {
                    return Ok(Vec::new());
                }
                self.clear_pending();
                let mut effects = vec![Effect::ReturnToGroup];
                if self.tab(id).is_some_and(Tab::is_attached) {
                    effects.push(Effect::ActivateTab(id));
                } else {
                    effects.push(Effect::ConnectTab(id));
                }
                Ok(effects)
            }
            Message::SelectTabAt(position) => {
                let Some(id) = self.tab_id_at(position) else {
                    return Ok(Vec::new());
                };
                self.update(Message::SelectTab(id))
            }
            Message::OpenAppPicker => {
                self.clear_pending();
                Ok(vec![Effect::OpenAppPicker])
            }
            Message::DetachTab(id) => Ok(match self.detach_tab(id) {
                Some(window) => vec![Effect::Release(window)],
                None => Vec::new(),
            }),
            Message::MoveTab { id, position } => {
                self.move_tab(id, position)?;
                Ok(Vec::new())
            }
            Message::RemoveTab(id) => {
                let Some(removed) = self.remove_tab(id)? else {
                    return Ok(Vec::new());
                };
                let mut effects = vec![Effect::CancelPickerIfTargeting(id)];
                if let Attachment::Attached(window) = removed.attachment {
                    effects.push(Effect::Release(window));
                }
                Ok(effects)
            }
            Message::ToggleSidebar => {
                self.toggle_sidebar()?;
                Ok(Vec::new())
            }
            Message::OpenSettings => {
                self.clear_pending();
                Ok(vec![Effect::OpenSettings])
            }
            Message::Cancel => {
                self.clear_pending();
                Ok(vec![Effect::ReturnToGroup, Effect::FocusSelected])
            }
        }
    }

    fn apps(&self) -> Vec<App> {
        self.tabs.iter().map(|t| (*t.app).clone()).collect()
    }

    fn settings_with(&self, apps: Vec<App>) -> AppSettings {
        let mut next = self.settings.clone();
        if let Some(saved) = next.group_mut(&self.id) {
            saved.apps = apps;
        }
        next
    }

    pub fn store(&self) -> &settings::Store {
        &self.store
    }

    pub fn tabs(&self) -> &[Tab<W>] {
        &self.tabs
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab<W>> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_id_at(&self, index: usize) -> Option<TabId> {
        self.tabs.get(index).map(Tab::id)
    }

    pub fn tab_index(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn active_tab(&self) -> Option<TabId> {
        self.active
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active.and_then(|id| self.tab_index(id))
    }

    pub fn pending_tab(&self) -> Option<TabId> {
        self.pending
    }

    pub fn pending_index(&self) -> Option<usize> {
        self.pending.and_then(|id| self.tab_index(id))
    }

    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    pub fn compact_sidebar(&self) -> bool {
        self.settings.compact_sidebar
    }

    pub fn shortcuts_enabled(&self) -> bool {
        self.settings.shortcuts_enabled
    }

    pub fn shortcut_modifier(&self) -> ShortcutModifier {
        self.settings.shortcut_modifier
    }

    pub fn auto_rebind_enabled(&self) -> bool {
        self.settings.auto_rebind_apps
    }

    pub fn wanted_shortcuts(&self) -> WantedShortcuts {
        let count = if self.shortcuts_enabled() {
            self.tabs.len().min(ShortcutRegistration::SLOT_COUNT)
        } else {
            0
        };
        WantedShortcuts {
            count,
            modifier: self.shortcut_modifier(),
        }
    }

    pub fn has_shortcut(&self, index: usize) -> bool {
        self.shortcuts.is_registered(index)
    }

    pub fn set_shortcuts(&mut self, shortcuts: ShortcutRegistration) {
        self.shortcuts = shortcuts;
    }

    pub fn has_rebind_candidate(&self) -> bool {
        self.auto_rebind_enabled() && self.tabs.iter().any(Tab::is_lost)
    }

    pub fn find_unattached_matching(
        &self,
        identity: &Identity,
        is_live: impl Fn(&W) -> bool,
    ) -> Option<TabId> {
        self.tabs
            .iter()
            .find(|t| !t.window().is_some_and(&is_live) && t.app.identity.matches(identity))
            .map(Tab::id)
    }

    pub fn find_rebind_candidate(
        &self,
        identity: &Identity,
        is_live: impl Fn(&W) -> bool,
    ) -> Option<TabId> {
        if !self.auto_rebind_enabled() {
            return None;
        }
        self.tabs
            .iter()
            .find(|t| {
                (t.is_lost() || (t.is_attached() && !t.window().is_some_and(&is_live)))
                    && t.app.identity.matches(identity)
            })
            .map(Tab::id)
    }

    #[must_use = "the windows have to be released"]
    pub fn detach_all(&mut self) -> Vec<W> {
        self.active = None;
        self.pending = None;
        self.tabs
            .iter_mut()
            .filter_map(|tab| tab.attachment.take_to(Attachment::Detached))
            .collect()
    }

    pub fn find_tab_by_window(&self, pred: impl Fn(&W) -> bool) -> Option<TabId> {
        self.tabs
            .iter()
            .find(|t| t.window().is_some_and(&pred))
            .map(Tab::id)
    }

    pub fn add_tab(&mut self, app: Arc<App>) -> io::Result<TabId> {
        let mut apps = self.apps();
        apps.push((*app).clone());
        let next = self.settings_with(apps);
        self.store.save(&next)?;

        let tab = Tab::new(app);
        let id = tab.id;
        self.tabs.push(tab);
        self.settings = next;
        Ok(id)
    }

    pub fn set_active(&mut self, id: TabId) -> bool {
        if self.tab_index(id).is_some() {
            self.active = Some(id);
            true
        } else {
            false
        }
    }

    pub fn set_pending(&mut self, id: TabId) -> bool {
        if self.tab_index(id).is_some() {
            self.pending = Some(id);
            true
        } else {
            false
        }
    }

    pub fn clear_pending(&mut self) {
        self.pending = None;
    }

    /// Returns the window that the tab had before.
    #[must_use = "a replaced window has to be forgotten, or it can't join a group again"]
    pub fn attach(&mut self, id: TabId, window: W) -> Option<W> {
        let tab = self.tabs.iter_mut().find(|t| t.id == id)?;
        tab.attachment.take_to(Attachment::Attached(window))
    }

    pub fn move_tab(&mut self, id: TabId, new_position: usize) -> io::Result<bool> {
        let Some(from) = self.tab_index(id) else {
            return Ok(false);
        };
        if new_position >= self.tabs.len() || from == new_position {
            return Ok(false);
        }
        let mut apps = self.apps();
        let moved_app = apps.remove(from);
        apps.insert(new_position, moved_app);
        let next = self.settings_with(apps);
        self.store.save(&next)?;

        let tab = self.tabs.remove(from);
        self.tabs.insert(new_position, tab);
        self.settings = next;
        Ok(true)
    }

    #[must_use = "the tab's window has to be released"]
    pub fn remove_tab(&mut self, id: TabId) -> io::Result<Option<Tab<W>>> {
        let Some(index) = self.tab_index(id) else {
            return Ok(None);
        };
        let mut apps = self.apps();
        apps.remove(index);
        let next = self.settings_with(apps);
        // Persist before removing so a failed write preserves the tab and its window assignment.
        self.store.save(&next)?;

        let removed = self.tabs.remove(index);
        if self.active == Some(id) {
            self.active = None;
        }
        if self.pending == Some(id) {
            self.pending = None;
        }
        self.settings = next;
        Ok(Some(removed))
    }

    #[must_use = "the window has to be released"]
    pub fn detach_tab(&mut self, id: TabId) -> Option<W> {
        let window = self
            .tabs
            .iter_mut()
            .find(|t| t.id == id)
            .and_then(|tab| tab.attachment.take_to(Attachment::Detached));
        if self.active == Some(id) {
            self.active = self.tabs.iter().find(|t| t.is_attached()).map(Tab::id);
        }
        window
    }

    pub fn retain_live(&mut self, is_live: impl Fn(&W) -> bool, mut on_lost: impl FnMut(W)) {
        for tab in &mut self.tabs {
            let lost = tab.window().is_some_and(|w| !is_live(w));
            if lost && let Some(window) = tab.attachment.take_to(Attachment::Lost) {
                on_lost(window);
            }
        }
        if self.active.is_none_or(|id| {
            self.tab(id)
                .and_then(Tab::window)
                .is_none_or(|w| !is_live(w))
        }) {
            self.active = self
                .tabs
                .iter()
                .find(|t| t.window().is_some_and(&is_live))
                .map(Tab::id);
        }
    }

    pub fn toggle_sidebar(&mut self) -> io::Result<()> {
        let mut next = self.settings.clone();
        next.compact_sidebar = !next.compact_sidebar;
        self.store.save(&next)?;
        self.settings = next;
        Ok(())
    }

    pub fn apply_settings(&mut self, settings: AppSettings) {
        self.settings = settings;
        self.settings = self.settings_with(self.apps());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_tab_preserves_active_and_pending_identities() {
        let mut group: Group<u32> = Group::default();
        let alpha = group
            .add_tab(App::new("Alpha".into(), Default::default()))
            .unwrap();
        let beta = group
            .add_tab(App::new("Beta".into(), Default::default()))
            .unwrap();
        let gamma = group
            .add_tab(App::new("Gamma".into(), Default::default()))
            .unwrap();
        assert!(group.set_active(alpha));
        assert!(group.set_pending(gamma));

        assert!(group.move_tab(alpha, 2).unwrap());
        assert_eq!(group.active_tab(), Some(alpha));
        assert_eq!(group.active_index(), Some(2));
        assert_eq!(group.pending_tab(), Some(gamma));
        assert_eq!(group.pending_index(), Some(1));
        assert_eq!(group.tabs()[0].id(), beta);
        assert_eq!(group.tabs()[1].id(), gamma);
        assert_eq!(group.tabs()[2].id(), alpha);
        assert_eq!(group.settings().active_group().apps[0].name, "Beta");
        assert_eq!(group.settings().active_group().apps[1].name, "Gamma");
        assert_eq!(group.settings().active_group().apps[2].name, "Alpha");
    }

    #[test]
    fn detach_and_remove_update_active_selection_and_attachment_state() {
        let mut group: Group<u32> = Group::default();
        let first = group
            .add_tab(App::new("First".into(), Default::default()))
            .unwrap();
        let second = group
            .add_tab(App::new("Second".into(), Default::default()))
            .unwrap();
        assert_eq!(group.attach(first, 10), None);
        assert_eq!(group.attach(second, 20), None);
        assert!(group.set_active(first));

        assert_eq!(group.detach_tab(first), Some(10));
        assert_eq!(group.active_tab(), Some(second));
        assert_eq!(
            group.tab(first).unwrap().attachment(),
            &Attachment::Detached
        );
        assert!(!group.tab(first).unwrap().is_lost());

        assert!(group.remove_tab(first).unwrap().is_some());
        assert_eq!(group.active_tab(), Some(second));
        assert_eq!(group.active_index(), Some(0));
        assert_eq!(group.tabs().len(), 1);
        assert!(group.tab(first).is_none());
    }

    #[test]
    fn lost_window_transitions_to_awaiting_rebind_distinct_from_explicit_detach() {
        let mut group: Group<u32> = Group::default();
        let first = group
            .add_tab(App::new("First".into(), Default::default()))
            .unwrap();
        let second = group
            .add_tab(App::new("Second".into(), Default::default()))
            .unwrap();
        assert_eq!(group.attach(first, 10), None);
        assert_eq!(group.attach(second, 20), None);
        group.set_active(first);

        let mut lost = Vec::new();
        group.retain_live(|&w| w != 10, |w| lost.push(w));
        assert_eq!(lost, vec![10]);
        assert_eq!(group.tab(first).unwrap().attachment(), &Attachment::Lost);
        assert!(group.has_rebind_candidate());
        assert_eq!(group.active_tab(), Some(second));
    }

    #[test]
    fn groups_share_settings_but_save_only_their_own_apps() {
        let mut settings = AppSettings::default();
        let work = settings.add_group("Work".into());
        let store = settings::Store::in_memory();
        let mut first: Group<u32> = Group::with_store(settings.clone(), store.clone());
        let mut second: Group<u32> = Group::for_id(work.clone(), settings, store);
        assert_eq!(second.name(), "Work");

        first
            .add_tab(App::new("Editor".into(), Default::default()))
            .unwrap();
        second.apply_settings(first.settings().clone());
        second
            .add_tab(App::new("Music".into(), Default::default()))
            .unwrap();
        second.toggle_sidebar().unwrap();
        first.apply_settings(second.settings().clone());
        assert!(first.compact_sidebar());

        let names = |id| -> Vec<_> {
            let saved = first.settings().group(id).unwrap();
            saved.apps.iter().map(|a| a.name.as_str()).collect()
        };
        assert_eq!(names(first.id()), ["Editor"]);
        assert_eq!(names(&work), ["Music"]);
        assert_eq!(first.tabs().len(), 1);
    }

    #[test]
    fn a_closed_group_gives_back_every_window() {
        let mut group: Group<u32> = Group::default();
        for window in [1, 2] {
            let id = group
                .add_tab(App::new("App".into(), Default::default()))
                .unwrap();
            assert_eq!(group.attach(id, window), None);
            group.set_active(id);
        }
        assert_eq!(group.detach_all(), [1, 2]);
        assert_eq!(group.active_tab(), None);
        assert!(!group.has_rebind_candidate());
        assert_eq!(group.tabs().len(), 2);
    }

    #[test]
    fn failed_settings_writes_preserve_state_and_window_assignments() {
        let mut initial = AppSettings::default();
        initial.groups[0].apps = vec![
            (*App::new("Alpha".into(), Default::default())).clone(),
            (*App::new("Beta".into(), Default::default())).clone(),
        ];
        let mut group: Group<u32> =
            Group::with_store(initial, settings::Store::failing("disk full"));
        let alpha = group.tabs()[0].id();
        let beta = group.tabs()[1].id();
        assert_eq!(group.attach(alpha, 77), None);
        group.set_active(alpha);

        assert!(group.update(Message::RemoveTab(alpha)).is_err());
        assert_eq!(group.tabs().len(), 2);
        assert_eq!(group.tab(alpha).unwrap().window(), Some(&77));
        assert_eq!(group.active_tab(), Some(alpha));

        assert!(
            group
                .update(Message::MoveTab {
                    id: alpha,
                    position: 1,
                },)
                .is_err()
        );
        assert_eq!(group.tabs()[0].id(), alpha);
        assert_eq!(group.tabs()[1].id(), beta);

        assert!(group.update(Message::ToggleSidebar).is_err());
        assert!(!group.compact_sidebar());
    }

    #[test]
    fn messages_change_the_group_and_report_what_is_left_to_do() {
        let mut group: Group<u32> = Group::default();
        let claude = group
            .add_tab(App::new("Claude".into(), Default::default()))
            .unwrap();
        let codex = group
            .add_tab(App::new("Codex".into(), Default::default()))
            .unwrap();
        assert_eq!(group.attach(claude, 101), None);

        let effects = group.update(Message::SelectTabAt(0)).unwrap();
        assert!(matches!(
            effects.as_slice(),
            [Effect::ReturnToGroup, Effect::ActivateTab(id)] if *id == claude
        ));

        let effects = group.update(Message::SelectTab(codex)).unwrap();
        assert!(matches!(
            effects.as_slice(),
            [Effect::ReturnToGroup, Effect::ConnectTab(id)] if *id == codex
        ));

        let effects = group
            .update(Message::MoveTab {
                id: claude,
                position: 1,
            })
            .unwrap();
        assert!(effects.is_empty());
        assert_eq!(group.tab_index(claude), Some(1));

        let effects = group.update(Message::DetachTab(claude)).unwrap();
        assert!(matches!(effects.as_slice(), [Effect::Release(101)]));
        assert_eq!(group.attach(claude, 101), None);

        let effects = group.update(Message::RemoveTab(claude)).unwrap();
        assert!(matches!(
            effects.as_slice(),
            [
                Effect::CancelPickerIfTargeting(id),
                Effect::Release(101)
            ] if *id == claude
        ));
        assert!(group.tab(claude).is_none());

        let effects = group.update(Message::ToggleSidebar).unwrap();
        assert!(effects.is_empty());
        assert!(group.compact_sidebar());
    }
}
