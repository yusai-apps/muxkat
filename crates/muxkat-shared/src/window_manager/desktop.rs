use super::WindowManager;
use crate::{
    core::{app::Identity, settings::FrameBounds},
    session::{Platform, Session},
};

pub type SessionOf<D> = Session<<D as Desktop>::Platform>;
pub type WindowOf<D> = <<D as Desktop>::Platform as Platform>::Window;
pub type ManagedWindowOf<D> = <<D as Desktop>::Platform as Platform>::ManagedWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Front<H, W> {
    /// Also when the window in front is minimized or hidden, and about to lose its place.
    Nothing,
    Frame(H),
    Window {
        window: W,
        /// The window a dialog belongs to, or `window` itself.
        owner: W,
    },
}

/// What the window manager needs from the operating system, besides the `Platform` of each frame.
pub trait Desktop: Clone {
    /// Names a frame that is open.
    type Handle: Copy + PartialEq;
    type Platform: Platform;
    /// What draws a frame.
    type Ui: Clone;

    /// `None` stands for a frame that has not opened yet, which is not visible.
    fn platform(&self, frame: Option<Self::Handle>) -> Self::Platform;

    /// Makes this the window manager that the operating system's callbacks read. Raising or
    /// showing a frame can call back before the action that did it is over.
    fn store(&self, manager: WindowManager<Self>);

    /// Has to look once and then decide, because the front can change between two looks.
    fn front(&self, frames: &[Self::Handle]) -> Front<Self::Handle, WindowOf<Self>>;

    /// Whether the user could switch to the window and no group has it yet.
    fn is_groupable(&self, window: &WindowOf<Self>) -> bool;
    fn identity(&self, window: &WindowOf<Self>) -> Option<Identity>;
    /// The groupable windows of the apps that `wanted` accepts.
    fn ungrouped(
        &self,
        wanted: impl Fn(&Identity) -> bool,
    ) -> Result<Vec<(WindowOf<Self>, Identity)>, String>;

    fn window(&self, managed: &ManagedWindowOf<Self>) -> WindowOf<Self>;
    fn is_minimized(&self, managed: &ManagedWindowOf<Self>) -> bool;
    fn minimize(&self, managed: &ManagedWindowOf<Self>);

    fn hide(&self, frame: Self::Handle);
    /// Puts a frame above the apps behind it.
    fn raise(&self, frame: Self::Handle) -> Result<(), String>;
    /// Where the frame is, or returns to when it is no longer maximized.
    fn bounds(&self, frame: Self::Handle) -> Option<FrameBounds>;
    /// Moves a frame so that its first tab is under a point of the screen.
    fn move_under(&self, frame: Self::Handle, point: ScreenPoint) -> Result<(), String>;
}
