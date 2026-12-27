use crate::{
    core::{
        app::{App, Identity},
        group::{Group, Message, ShortcutRegistration, TabId, WantedShortcuts},
        group_tabs::GroupTabs,
        settings::{self, AppSettings, GroupId, SavedFrame},
    },
    session::{Platform, Session, load_error, save_error},
    ui::views::shell::Nav,
};

mod desktop;
mod frame;
mod menu;
#[cfg(test)]
mod tests;

pub use desktop::{Desktop, Front, ManagedWindowOf, ScreenPoint, SessionOf, WindowOf};
pub use frame::{Frame, FrameId, Opening};
pub use menu::{GroupMenuAction, GroupMenuItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum Outcome {
    Unchanged,
    Changed,
}

impl From<bool> for Outcome {
    fn from(changed: bool) -> Self {
        if changed {
            Self::Changed
        } else {
            Self::Unchanged
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropTarget<H> {
    Strip(Gap<H>),
    Desktop(ScreenPoint),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap<H> {
    pub frame: H,
    pub index: usize,
}

#[derive(Clone, Default)]
pub struct WindowManager<D: Desktop> {
    pub frames: Vec<Frame<D>>,
    last_used: Option<FrameId>,
    unmanaged: Vec<(WindowOf<D>, Identity)>,
    desktop: D,
}

#[derive(Clone, Copy)]
struct GroupPosition {
    frame: usize,
    group: usize,
}

impl<D: Desktop> WindowManager<D> {
    pub fn load(desktop: D, store: &settings::Store) -> Result<Self, String> {
        let settings = store.load().map_err(load_error)?;
        Ok(Self::restore(desktop, &settings, store))
    }

    pub fn restore(desktop: D, settings: &AppSettings, store: &settings::Store) -> Self {
        let frame = |saved: SavedFrame| {
            let groups = saved.groups.into_iter();
            let sessions = groups
                .map(|id| Session::new(Group::for_id(id, settings.clone(), store.clone())))
                .collect();
            let opening = saved.bounds.map_or(Opening::Centered, Opening::Saved);
            Frame::new(
                desktop.clone(),
                GroupTabs::new(sessions, saved.current),
                opening,
            )
        };
        let frames: Vec<_> = settings.frames_to_open().into_iter().map(frame).collect();
        let last_used = frames
            .iter()
            .find(|frame| frame.position(&settings.active_group_id).is_some())
            .map(|frame| frame.id);
        Self {
            frames,
            last_used,
            unmanaged: Vec::new(),
            desktop,
        }
    }

    pub fn frame(&self, handle: D::Handle) -> Option<&Frame<D>> {
        self.frames
            .iter()
            .find(|frame| frame.handle == Some(handle))
    }

    pub fn frame_mut(&mut self, handle: D::Handle) -> Option<&mut Frame<D>> {
        self.frames
            .iter_mut()
            .find(|frame| frame.handle == Some(handle))
    }

    pub fn by_id(&self, id: FrameId) -> Option<&Frame<D>> {
        self.frames.iter().find(|frame| frame.id == id)
    }

    pub fn by_id_mut(&mut self, id: FrameId) -> Option<&mut Frame<D>> {
        self.frames.iter_mut().find(|frame| frame.id == id)
    }

    pub fn sessions(&self) -> impl Iterator<Item = &SessionOf<D>> {
        self.frames.iter().flat_map(|frame| frame.groups.groups())
    }

    fn sessions_mut(&mut self) -> impl Iterator<Item = &mut SessionOf<D>> {
        self.frames
            .iter_mut()
            .flat_map(|frame| frame.groups.groups_mut())
    }

    pub fn settings(&self) -> Option<&AppSettings> {
        self.sessions()
            .next()
            .map(|session| session.group.settings())
    }

    pub fn handles(&self) -> impl Iterator<Item = D::Handle> {
        self.frames.iter().filter_map(|frame| frame.handle)
    }

    pub fn last_used(&self) -> Option<D::Handle> {
        self.last_used
            .and_then(|id| self.by_id(id))
            .and_then(|frame| frame.handle)
            .or_else(|| self.handles().next())
    }

    pub fn has_live_member(&self, window: &WindowOf<D>) -> bool {
        self.frames
            .iter()
            .any(|frame| frame.has_live_member(window))
    }

    pub fn has_member(&self, window: &WindowOf<D>) -> bool {
        self.sessions()
            .flat_map(Session::windows)
            .any(|managed| self.desktop.window(managed) == *window)
    }

    fn detached_apps(&self) -> impl Iterator<Item = &App> {
        let tabs = self.sessions().flat_map(|session| session.group.tabs());
        tabs.filter(|t| !t.is_attached()).map(|t| t.app().as_ref())
    }

    pub fn find_unmanaged_windows(&mut self) -> Result<(), String> {
        self.unmanaged.clear();
        if self.detached_apps().next().is_some() {
            let waits = |id: &Identity| self.detached_apps().any(|app| app.identity.matches(id));
            self.unmanaged = self.desktop.ungrouped(waits)?;
        }
        Ok(())
    }

    pub fn is_unmanaged(&self, window: &WindowOf<D>) -> bool {
        self.unmanaged.iter().any(|(w, _)| w == window)
    }

    pub fn has_unmanaged_window_of(&self, app: &App) -> bool {
        self.unmanaged
            .iter()
            .any(|(_, id)| app.identity.matches(id))
    }

    fn is_new_unmanaged(&self, front: &WindowOf<D>) -> bool {
        !self.is_unmanaged(front)
            && self.detached_apps().next().is_some()
            && self.desktop.is_groupable(front)
            && self
                .desktop
                .identity(front)
                .is_some_and(|id| self.detached_apps().any(|app| app.identity.matches(&id)))
    }

    pub fn awaits_window(&self) -> bool {
        self.sessions().any(Session::awaits_window)
    }

    pub fn shows_settings(&self) -> bool {
        self.sessions().any(|session| session.screen.is_settings())
    }

    fn retain_live(&mut self) {
        for frame in &mut self.frames {
            let platform = frame.platform();
            for session in frame.groups.groups_mut() {
                session.retain_live(&platform);
            }
        }
    }

    pub fn set_shortcuts(&mut self, shortcuts: ShortcutRegistration) {
        for session in self.sessions_mut() {
            session.group.set_shortcuts(shortcuts);
        }
    }

    fn share_settings(&mut self, settings: &AppSettings) {
        for session in self.sessions_mut() {
            session.group.apply_settings(settings.clone());
        }
    }

    fn save_settings(&mut self, change: impl FnOnce(&mut AppSettings)) -> Result<(), String> {
        let Some(session) = self.sessions().next() else {
            return Ok(());
        };
        let mut settings = session.group.settings().clone();
        let store = session.group.store().clone();
        change(&mut settings);
        store.save(&settings).map_err(save_error)?;
        self.share_settings(&settings);
        Ok(())
    }

    pub fn with_current_group(
        &mut self,
        handle: D::Handle,
        action: impl FnOnce(&D::Platform, &mut SessionOf<D>) -> Result<(), String>,
    ) -> Result<(), String> {
        let Some(frame) = self.frame(handle) else {
            return Ok(());
        };
        let platform = frame.platform();
        self.last_used = Some(frame.id);
        self.mark_current_group();
        let current = self.frame_mut(handle).and_then(|f| f.groups.current_mut());
        let Some(session) = current else {
            return Ok(());
        };
        let result = action(&platform, session);
        let settings = session.group.settings().clone();
        let (group, opened_settings) = (session.group.id().clone(), session.screen.is_settings());
        self.share_settings(&settings);
        if opened_settings {
            // The settings page keeps one state, so it can be open in one group only.
            for other in self.sessions_mut() {
                if other.screen.is_settings() && *other.group.id() != group {
                    other.cancel();
                }
            }
        }
        result
    }

    pub fn update(&mut self, handle: D::Handle, message: Message) -> Result<(), String> {
        self.with_current_group(handle, |platform, session| {
            session.update(platform, message)
        })
    }

    pub fn navigate(&mut self, handle: D::Handle, nav: Nav) -> Result<Outcome, String> {
        match nav {
            Nav::NewGroup => self.add_group(handle)?,
            Nav::CloseGroup(_) if !self.can_close_group() => return Ok(Outcome::Unchanged),
            Nav::CloseGroup(index) => self.close_group(handle, index)?,
            nav => {
                let session = self.frame(handle).and_then(|f| f.groups.current());
                let Some(message) = session.and_then(|session| nav.group_message(&session.group))
                else {
                    return Ok(Outcome::Unchanged);
                };
                self.update(handle, message)?;
            }
        }
        Ok(Outcome::Changed)
    }

    /// An event can arrive after the user has left the app it is about, so this reads the
    /// foreground itself.
    pub fn follow_foreground(&mut self) -> Result<Outcome, String> {
        let handles: Vec<_> = self.handles().collect();
        let (front, owner) = match self.desktop.front(&handles) {
            Front::Nothing => return Ok(Outcome::Unchanged),
            Front::Frame(handle) => return self.frame_activated(handle).map(|()| Outcome::Changed),
            Front::Window { window, owner } => (window, owner),
        };
        let (desktop, any_frame) = (self.desktop.clone(), self.desktop.platform(None));
        let in_front = |managed: &ManagedWindowOf<D>| {
            let window = desktop.window(managed);
            (window == front || window == owner) && any_frame.live(managed)
        };
        let member = self
            .positions()
            .into_iter()
            .find(|&at| self.session(at).windows().any(in_front));
        let found = match member {
            Some(member) => Some(member),
            None => self.adopt(&front)?,
        };
        let Some(at) = found else {
            return Ok(self.is_new_unmanaged(&front).into());
        };
        let frame = &mut self.frames[at.frame];
        self.last_used = Some(frame.id);
        frame.groups.select(at.group);
        let platform = frame.platform();
        let session = &mut frame.groups.groups_mut()[at.group];
        Ok(session.window_focused(&platform, in_front).into())
    }

    fn frame_activated(&mut self, handle: D::Handle) -> Result<(), String> {
        let Some(frame) = self.frame(handle).cloned() else {
            return Ok(());
        };
        // At launch each frame is activated as it opens.
        if self.frames.iter().all(|frame| frame.handle.is_some()) {
            self.last_used = Some(frame.id);
        }
        // The name field needs the keyboard.
        if frame.renaming.is_none() {
            frame.focus_selected()?;
        }
        Ok(())
    }

    fn session(&self, at: GroupPosition) -> &SessionOf<D> {
        &self.frames[at.frame].groups.groups()[at.group]
    }

    fn positions(&self) -> Vec<GroupPosition> {
        let mut positions: Vec<_> = self
            .frames
            .iter()
            .enumerate()
            .flat_map(|(at, frame)| {
                (0..frame.groups.len()).map(move |group| GroupPosition { frame: at, group })
            })
            .collect();
        positions.sort_by_key(|at| {
            let frame = &self.frames[at.frame];
            (
                at.group != frame.groups.current_index(),
                Some(frame.id) != self.last_used,
            )
        });
        positions
    }

    /// An app saved in several tabs stays out, because any of them could be the wrong one.
    fn adopt(&mut self, front: &WindowOf<D>) -> Result<Option<GroupPosition>, String> {
        let waits = |session: &SessionOf<D>| {
            session.group.auto_rebind_enabled() && session.group.tabs().iter().any(|t| t.is_saved())
        };
        if !self.sessions().any(waits) || !self.desktop.is_groupable(front) {
            return Ok(None);
        }
        let Some(identity) = self.desktop.identity(front) else {
            return Ok(None);
        };
        let [(at, id)] = self.tabs_of(&identity)[..] else {
            return Ok(None);
        };
        let frame = &mut self.frames[at.frame];
        let platform = frame.platform();
        let session = &mut frame.groups.groups_mut()[at.group];
        let connects = session.group.tab(id).is_some_and(|t| t.is_saved());
        if !connects || !platform.visible() {
            return Ok(None);
        }
        session.adopt(&platform, id, front.clone())?;
        Ok(Some(at))
    }

    fn tabs_of(&self, identity: &Identity) -> Vec<(GroupPosition, TabId)> {
        let mut found = Vec::new();
        for at in self.positions() {
            for tab in self.session(at).group.tabs() {
                if tab.app().identity.matches(identity) {
                    found.push((at, tab.id()));
                }
            }
        }
        found
    }

    pub fn window_opened(&mut self, opened: &WindowOf<D>) -> Result<Outcome, String> {
        if !self.awaits_window() || !self.desktop.is_groupable(opened) {
            return Ok(Outcome::Unchanged);
        }
        let Some(identity) = self.desktop.identity(opened) else {
            return Ok(Outcome::Unchanged);
        };
        let mut positions = self.positions();
        positions.sort_by_key(|&at| self.session(at).group.pending_tab().is_none());
        for at in positions {
            let frame = &mut self.frames[at.frame];
            let platform = frame.platform();
            let session = &mut frame.groups.groups_mut()[at.group];
            let launched = session.group.pending_tab().is_some();
            if !session.window_opened(&platform, opened.clone(), &identity)? {
                continue;
            }
            if launched && session.group.pending_tab().is_none() {
                frame.groups.select(at.group);
                self.last_used = Some(frame.id);
            }
            let _ = self.follow_foreground()?;
            return Ok(Outcome::Changed);
        }
        Ok(Outcome::Unchanged)
    }

    pub fn focus_selected(&mut self, handle: D::Handle) -> Result<(), String> {
        let Some(frame) = self.frame(handle).cloned() else {
            return Ok(());
        };
        self.last_used = Some(frame.id);
        frame.focus_selected()
    }

    pub fn select_group(&mut self, handle: D::Handle, index: usize) -> Result<(), String> {
        let Some(frame) = self.frame_mut(handle) else {
            return Ok(());
        };
        frame.renaming = None;
        frame.groups.select(index);
        self.present(handle)
    }

    pub fn present(&mut self, handle: D::Handle) -> Result<(), String> {
        let Some(frame) = self.frame(handle).cloned() else {
            return Ok(());
        };
        self.last_used = Some(frame.id);
        // Raising the frame asks the stored window manager which app belongs in front of it.
        self.desktop.store(self.clone());
        let platform = frame.platform();
        if frame.live_selected().is_none() || !platform.visible() {
            platform.show();
            frame.cover_apps()?;
        }
        frame.focus_selected()
    }

    pub fn add_group(&mut self, handle: D::Handle) -> Result<(), String> {
        let mut added = None;
        self.save_settings(|settings| {
            added = Some(settings.add_group(settings.unused_group_name()));
        })?;
        if let Some(group) = added {
            self.insert_saved_group(handle, group);
            self.desktop.store(self.clone());
            self.update(handle, Message::OpenAppPicker)?;
        }
        Ok(())
    }

    fn insert_saved_group(&mut self, handle: D::Handle, group: GroupId) {
        let Some(session) = self.sessions().next() else {
            return;
        };
        let (settings, store) = (
            session.group.settings().clone(),
            session.group.store().clone(),
        );
        if let Some(frame) = self.frame_mut(handle) {
            let session = Session::new(Group::for_id(group, settings, store));
            frame
                .groups
                .insert(frame.groups.current_index() + 1, session);
        }
    }

    fn open_group(&mut self, handle: D::Handle, group: GroupId) -> Result<(), String> {
        let open = self
            .frames
            .iter()
            .find_map(|frame| frame.position(&group).map(|index| (frame.handle, index)));
        match open {
            Some((Some(handle), index)) => self.select_group(handle, index),
            Some((None, _)) => Ok(()),
            None => {
                self.insert_saved_group(handle, group);
                self.present(handle)
            }
        }
    }

    pub fn start_rename(&mut self, handle: D::Handle, index: usize) {
        let Some(frame) = self.frame_mut(handle) else {
            return;
        };
        frame.groups.select(index);
        frame.renaming = frame
            .groups
            .current()
            .map(|session| session.group.id().clone());
        let (id, platform) = (frame.id, frame.platform());
        self.last_used = Some(id);
        self.desktop.store(self.clone());
        platform.show();
    }

    pub fn rename_group(&mut self, handle: D::Handle, name: Option<String>) -> Result<(), String> {
        let Some(group) = self.frame_mut(handle).and_then(|f| f.renaming.take()) else {
            return Ok(());
        };
        if let Some(name) = name {
            self.save_settings(|settings| {
                if let Some(saved) = settings.group_mut(&group) {
                    saved.name = name;
                }
            })?;
        }
        // Switching to another app also ends the rename, and that app keeps the focus.
        if self.frame(handle).is_some_and(Frame::is_in_front) {
            self.present(handle)?;
        }
        Ok(())
    }

    pub fn apply_settings(
        &mut self,
        handle: D::Handle,
        changed: &AppSettings,
    ) -> Result<(), String> {
        let Some(previous) = self.settings().cloned() else {
            return Ok(());
        };
        let mut result = Ok(());
        self.share_settings(changed);
        if previous.active_group_id != changed.active_group_id {
            let current = self.frame_mut(handle).and_then(|f| f.groups.current_mut());
            if let Some(session) = current {
                session.cancel();
            }
            result = self.open_group(handle, changed.active_group_id.clone());
        }
        for frame in &mut self.frames {
            let platform = frame.platform();
            for index in (0..frame.groups.len()).rev() {
                let group = frame.groups.groups()[index].group.id();
                if changed.group(group).is_none()
                    && let Some(mut deleted) = frame.groups.remove(index)
                {
                    result = result.and(deleted.release_all(&platform));
                }
            }
        }
        result
    }

    /// The last group stays, so that there is always a frame.
    fn can_close_group(&self) -> bool {
        self.sessions().nth(1).is_some()
    }

    pub fn close_group(&mut self, handle: D::Handle, index: usize) -> Result<(), String> {
        let Some(frame) = self.frame_mut(handle) else {
            return Ok(());
        };
        let platform = frame.platform();
        let Some(mut closed) = frame.groups.remove(index) else {
            return Ok(());
        };
        let released = closed.release_all(&platform);
        if !frame.groups.is_empty() {
            self.present(handle)?;
        }
        released
    }

    pub fn discard_frame(&mut self, id: FrameId) -> Result<(), String> {
        let Some(index) = self.frames.iter().position(|frame| frame.id == id) else {
            return Ok(());
        };
        self.frames.remove(index).release_groups()
    }

    pub fn close_frame(&mut self, handle: D::Handle) -> Result<(), String> {
        self.frame_mut(handle).map_or(Ok(()), Frame::release_groups)
    }

    pub fn drop_group(
        &mut self,
        handle: D::Handle,
        index: usize,
        target: DropTarget<D::Handle>,
    ) -> Result<(), String> {
        let Some(source) = self.frame_mut(handle) else {
            return Ok(());
        };
        match target {
            DropTarget::Strip(gap) if gap.frame == handle => {
                source.groups.move_to_gap(index, gap.index);
                Ok(())
            }
            DropTarget::Strip(gap) => {
                let Some(group) = take_group(source, index) else {
                    return Ok(());
                };
                if let Some(target) = self.frame_mut(gap.frame) {
                    target.groups.insert(gap.index, group);
                }
                self.present(gap.frame)
            }
            DropTarget::Desktop(point) if source.groups.len() == 1 => {
                self.desktop.move_under(handle, point)
            }
            DropTarget::Desktop(point) => {
                let size = source.bounds();
                let Some(group) = take_group(source, index) else {
                    return Ok(());
                };
                let opening = size.map_or(Opening::Centered, |b| Opening::Under {
                    point,
                    width: b.right - b.left,
                    height: b.bottom - b.top,
                });
                let groups = GroupTabs::new(vec![group], 0);
                let frame = Frame::new(self.desktop.clone(), groups, opening);
                self.last_used = Some(frame.id);
                self.frames.push(frame);
                Ok(())
            }
        }
    }

    pub fn is_visible(&self) -> bool {
        let mut open = self.frames.iter().filter(|frame| frame.handle.is_some());
        open.any(|frame| frame.platform().visible())
    }

    pub fn toggle_visibility(&self) {
        let (visible, last) = (self.is_visible(), self.last_used());
        for frame in &self.frames {
            let Some(handle) = frame.handle else {
                continue;
            };
            if visible {
                self.desktop.hide(handle);
                frame.minimize_apps();
            } else if Some(handle) != last {
                // The next layout restores the members.
                frame.platform().show();
            }
        }
        if !visible && let Some(frame) = last.and_then(|handle| self.frame(handle)) {
            frame.platform().show();
        }
    }

    fn take_empty_frames(&mut self) -> Vec<D::Handle> {
        let empty = |frame: &Frame<D>| frame.groups.is_empty();
        let closed = self.frames.iter().filter(|frame| empty(frame));
        let closed = closed.filter_map(|frame| frame.handle).collect();
        self.frames.retain(|frame| !empty(frame));
        closed
    }

    fn used_session(&self) -> Option<&SessionOf<D>> {
        self.last_used
            .and_then(|id| self.by_id(id))
            .or(self.frames.first())
            .and_then(|frame| frame.groups.current())
    }

    pub fn wanted_shortcuts(&self) -> WantedShortcuts {
        self.used_session()
            .map(|session| session.group.wanted_shortcuts())
            .unwrap_or_default()
    }

    fn shown_session(&self, group: &GroupId) -> Option<&SessionOf<D>> {
        let mut shown = self.frames.iter().filter_map(|f| f.groups.current());
        shown.find(|session| session.group.id() == group)
    }

    fn mark_current_group(&mut self) {
        let group = self
            .used_session()
            .map(|session| session.group.id().clone());
        let (Some(group), Some(settings)) = (group, self.settings()) else {
            return;
        };
        if settings.active_group_id != group {
            let mut settings = settings.clone();
            settings.active_group_id = group;
            self.share_settings(&settings);
        }
    }

    pub fn save_frames(&mut self) -> Result<(), String> {
        let frames: Vec<_> = self
            .frames
            .iter()
            .map(|frame| SavedFrame {
                groups: group_ids(frame),
                current: frame.groups.current_index(),
                bounds: frame.bounds().or(match frame.opening {
                    Opening::Saved(bounds) => Some(bounds),
                    _ => None,
                }),
            })
            .collect();
        self.mark_current_group();
        self.save_settings(|settings| settings.frames = frames)
    }

    fn frames_changed_since(&self, previous: &Self) -> bool {
        let shape = |manager: &Self| -> Vec<_> {
            let frames = manager.frames.iter();
            frames
                .map(|frame| (group_ids(frame), frame.groups.current_index()))
                .collect()
        };
        shape(self) != shape(previous)
    }

    pub fn settle(&mut self, previous: &Self) -> (Vec<D::Handle>, Result<(), String>) {
        self.retain_live();
        let closed = self.take_empty_frames();
        self.mark_current_group();
        let mut result = self.find_unmanaged_windows();
        if self.frames_changed_since(previous) {
            result = result.and(self.save_frames());
        }
        for frame in &self.frames {
            let Some(session) = frame.groups.current() else {
                continue;
            };
            let row = match previous.shown_session(session.group.id()) {
                Some(before) => session.row_to_reveal(before),
                None => session.group.active_index(),
            };
            if row.is_some() {
                frame.reveal.set(row);
            }
        }
        (closed, result)
    }

    /// Showing the frame lays out the stored frames, so the member's session has to be recorded
    /// first.
    pub fn replace_session(&mut self, handle: D::Handle, session: &SessionOf<D>) {
        if let Some(frame) = self.frame_mut(handle)
            && let Some(index) = frame.position(session.group.id())
        {
            frame.groups.groups_mut()[index] = session.clone();
            frame.groups.select(index);
        }
    }
}

fn take_group<D: Desktop>(frame: &mut Frame<D>, index: usize) -> Option<SessionOf<D>> {
    let mut group = frame.groups.remove(index)?;
    // Pages belong to the frame that opened them.
    if !group.screen.is_group() {
        group.cancel();
    }
    Some(group)
}

fn group_ids<D: Desktop>(frame: &Frame<D>) -> Vec<GroupId> {
    let sessions = frame.groups.groups().iter();
    sessions.map(|session| session.group.id().clone()).collect()
}
