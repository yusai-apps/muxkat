//! What the platform provides to a frame, and what a frame tells it.
use gpui::RenderImage;
use muxkat_shared::ui::{
    geometry::{Point, Rect, Size},
    input::{Hover, Key},
    rendering::{Canvas, IconId},
    theme::Palette,
    views::shell::{self, Nav},
};
use std::{rc::Rc, sync::Arc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Click(Nav),
    ContextMenu(Nav),
    /// A tab was dropped in the place of another one of its group.
    TabMoved {
        from: usize,
        to: usize,
    },
    /// The left button went down on a group's tab, which selects it and may start a drag.
    GroupPressed(usize),
    /// The new name, or `None` to keep the old one.
    GroupRenamed(Option<String>),
    Background,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupStripView {
    pub names: Vec<String>,
    pub current: usize,
    pub renaming: Option<usize>,
    pub dragged: Option<usize>,
    /// The gap a dragged group would go into.
    pub drop_gap: Option<usize>,
}

/// What the platform provides to the frame. Handlers run while GPUI is updating, so they must
/// queue anything that opens a dialog or moves a window.
pub trait Backend {
    fn shell(&self) -> shell::View;
    fn groups(&self) -> GroupStripView;
    fn palette(&self) -> Palette;
    fn icon(&self, id: IconId) -> Option<Arc<RenderImage>>;
    fn page(&self) -> Option<Rc<dyn Page>>;
    fn take_row_to_reveal(&self) -> Option<usize>;
    fn send(&self, event: Event);
    /// Returns whether there was something to cancel.
    fn cancel(&self) -> bool;
}

/// A screen that covers the content area. Coordinates are relative to that area.
pub trait Page {
    fn id(&self) -> u64;
    fn paint(&self, canvas: &mut dyn Canvas, size: Size);
    fn pointer_moved(&self, at: Point, size: Size) -> Hover;
    fn clicked(&self, at: Point, size: Size);
    fn scrolled(&self, pixels: f32, size: Size);
    /// Returns whether the page used the key.
    fn key(&self, key: Key, size: Size) -> bool;
    fn search_box(&self, _size: Size) -> Option<Rect> {
        None
    }
    fn query_changed(&self, _query: &str) {}
}
