mod backend;
mod canvas;
mod shell_view;
mod symbols;
mod text;

pub use backend::{Backend, Event, GroupStripView, Page};
pub use gpui_kit::init;
pub use shell_view::{Handle, open};
