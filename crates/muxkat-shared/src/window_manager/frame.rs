use super::{Desktop, Front, ManagedWindowOf, ScreenPoint, SessionOf, WindowOf};
use crate::{
    core::{
        branding,
        group_tabs::GroupTabs,
        settings::{FrameBounds, GroupId},
        window_name::steady_title,
    },
    session::{Platform, Session},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameId(u64);

impl FrameId {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Where a new frame appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    Centered,
    Saved(FrameBounds),
    /// The first tab goes under this point of the screen.
    Under {
        point: ScreenPoint,
        width: i32,
        height: i32,
    },
}

#[derive(Default)]
pub struct Visibility {
    hidden: Cell<bool>,
}

impl Visibility {
    fn mark_hidden(&self) {
        self.hidden.set(true);
    }

    /// Whether the next layout should minimize the frame along with an app the user minimized.
    /// A layout can come before the taskbar's minimize event, so only the first one after the
    /// frame was hidden restores the apps instead.
    pub fn take_minimize_request(&self, member_minimized: impl FnOnce() -> bool) -> bool {
        !self.hidden.replace(false) && member_minimized()
    }
}

pub type WindowTitles<D> = Vec<(WindowOf<D>, String)>;

/// A frame and the groups it shows as tabs. The apps of every group sit behind the frame, except
/// the selected app of the current group.
#[derive(Clone)]
pub struct Frame<D: Desktop> {
    pub id: FrameId,
    /// `None` until its window has opened.
    pub handle: Option<D::Handle>,
    pub groups: GroupTabs<SessionOf<D>>,
    pub renaming: Option<GroupId>,
    pub opening: Opening,
    pub ui: Option<D::Ui>,
    pub requested: Rc<Cell<bool>>,
    pub reveal: Rc<Cell<Option<usize>>>,
    /// The titles that name tabs in the sidebar, as last drawn.
    pub drawn_titles: Rc<RefCell<WindowTitles<D>>>,
    pub visibility: Rc<Visibility>,
    desktop: D,
}

impl<D: Desktop> Frame<D> {
    pub fn new(desktop: D, groups: GroupTabs<SessionOf<D>>, opening: Opening) -> Self {
        Self {
            id: FrameId::next(),
            handle: None,
            groups,
            renaming: None,
            opening,
            ui: None,
            requested: Rc::default(),
            reveal: Rc::default(),
            drawn_titles: Rc::default(),
            visibility: Rc::default(),
            desktop,
        }
    }

    pub fn platform(&self) -> D::Platform {
        self.desktop.platform(self.handle)
    }

    pub fn title(&self) -> String {
        let group = self.groups.current().map(|session| session.group.name());
        format!("{} - {}", group.unwrap_or_default(), branding::APP_NAME)
    }

    pub fn position(&self, group: &GroupId) -> Option<usize> {
        let mut groups = self.groups.groups().iter();
        groups.position(|session| session.group.id() == group)
    }

    pub fn live_windows(&self) -> impl Iterator<Item = &ManagedWindowOf<D>> {
        let platform = self.platform();
        let groups = self.groups.groups().iter();
        groups
            .flat_map(Session::windows)
            .filter(move |managed| platform.live(managed))
    }

    pub fn live_selected(&self) -> Option<&ManagedWindowOf<D>> {
        let selected = self.groups.current()?.selected();
        selected.filter(|managed| self.platform().live(managed))
    }

    /// Whether the sidebar names a tab by a title that the app has changed since.
    pub fn shows_old_title(&self, window: &WindowOf<D>, title: &str) -> bool {
        let titles = self.drawn_titles.borrow();
        let drawn = titles.iter().find(|(w, _)| w == window);
        drawn.is_some_and(|(_, drawn)| steady_title(drawn) != steady_title(title))
    }

    pub fn has_live_member(&self, window: &WindowOf<D>) -> bool {
        self.live_windows()
            .any(|managed| self.desktop.window(managed) == *window)
    }

    pub fn has_minimized_member(&self) -> bool {
        self.live_windows()
            .any(|managed| self.desktop.is_minimized(managed))
    }

    pub fn has_minimized_selected(&self) -> bool {
        self.live_selected()
            .is_some_and(|managed| self.desktop.is_minimized(managed))
    }

    // Minimizing during routine layout can undo an app restore before its foreground event arrives.
    pub fn minimize_apps(&self) {
        self.visibility.mark_hidden();
        for managed in self.live_windows() {
            if !self.desktop.is_minimized(managed) {
                self.desktop.minimize(managed);
            }
        }
    }

    pub fn is_in_front(&self) -> bool {
        matches!(self.desktop.front(self.handle.as_slice()), Front::Frame(_))
    }

    pub fn focus_selected(&self) -> Result<(), String> {
        let platform = self.platform();
        // The frame can be activated because its foreground app was minimized.
        if !platform.visible() || self.has_minimized_selected() {
            return Ok(());
        }
        match self.live_selected() {
            Some(managed) if !platform.has_focus(managed) => platform.activate(managed),
            _ => Ok(()),
        }
    }

    /// A frame that shows a page or an empty group has to hide the apps behind it.
    pub fn cover_apps(&self) -> Result<(), String> {
        match self.handle {
            Some(handle) if self.live_selected().is_none() && self.is_in_front() => {
                self.desktop.raise(handle)
            }
            _ => Ok(()),
        }
    }

    pub(super) fn bounds(&self) -> Option<FrameBounds> {
        self.desktop.bounds(self.handle?)
    }

    pub(super) fn release_groups(&mut self) -> Result<(), String> {
        let platform = self.platform();
        let mut result = Ok(());
        while let Some(mut group) = self.groups.remove(0) {
            result = result.and(group.release_all(&platform));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_restores_the_apps_only_on_the_first_layout() {
        let visibility = Visibility::default();
        assert!(!visibility.take_minimize_request(|| false));
        assert!(visibility.take_minimize_request(|| true));
        visibility.mark_hidden();
        assert!(!visibility.take_minimize_request(|| panic!()));
        assert!(visibility.take_minimize_request(|| true));
    }
}
