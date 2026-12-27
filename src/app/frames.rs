//! Opens the windows of frames and lays them out.
use super::{
    Frame, FrameHandle, WindowManager,
    backend::FrameBackend,
    events::{self, Event},
    manager, with_gpui,
};
use crate::platform::{frame_window, theme};
use gpui::{TitlebarOptions, WindowOptions, point, px, size};
use muxkat_shared::{
    core::branding,
    ui::{
        geometry::Point,
        layout::{GroupStripLayout, MIN_FRAME_SIZE, ShellLayout},
        views::shell::{self, ChromeHit},
    },
    window_manager::FrameId,
};
use muxkat_ui::Handle;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

pub struct OpenedFrame {
    pub id: FrameId,
    ui: Handle,
    handle: Result<FrameHandle, String>,
}

thread_local! {
    static OPENED: RefCell<VecDeque<OpenedFrame>> = RefCell::default();
    static LAYOUT_ERROR: Cell<Option<String>> = const { Cell::new(None) };
    static LAYING_OUT: Cell<bool> = const { Cell::new(false) };
}

pub fn take_opened() -> Option<OpenedFrame> {
    OPENED.with_borrow_mut(VecDeque::pop_front)
}

fn window_options() -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(branding::APP_NAME.into()),
            appears_transparent: true,
            // Centers the buttons that macOS draws. Windows has none.
            traffic_light_position: Some(point(px(14.0), px(15.0))),
        }),
        show: false,
        focus: false,
        // The app beside the sidebar has the focus, so the frame is almost always inactive.
        inactive_frame_interval: None,
        window_min_size: Some(size(px(MIN_FRAME_SIZE.width), px(MIN_FRAME_SIZE.height))),
        ..frame_window::options()
    }
}

/// Opens a hidden window for a frame. `Event::FrameOpened` reports that `take_opened` has it.
pub fn open(id: FrameId) {
    with_gpui(move |cx| {
        let (ui, opened) = muxkat_ui::open(window_options(), Rc::new(FrameBackend(id)), cx);
        cx.spawn(async move |cx| {
            let handle = async {
                let window = opened.await.map_err(|e| e.to_string())?;
                window
                    .update(cx, |_, window, cx| frame_window::handle(window, cx))
                    .map_err(|e| e.to_string())?
            }
            .await;
            OPENED.with_borrow_mut(|frames| frames.push_back(OpenedFrame { id, ui, handle }));
            events::post(Event::FrameOpened);
        })
        .detach();
    });
}

/// Gives a frame the window that was opened for it, and shows it.
pub fn attach(manager: &mut WindowManager, opened: OpenedFrame) -> Result<(), String> {
    let handle = opened.handle?;
    let theme = manager.settings().map(|s| s.theme).unwrap_or_default();
    let Some(frame) = manager.by_id_mut(opened.id) else {
        // Its last group moved away before it opened.
        frame_window::close(handle);
        return Ok(());
    };
    frame.handle = Some(handle);
    frame.ui = Some(opened.ui);
    let frame = frame.clone();
    let shown = frame_window::adopt(handle).and_then(|()| {
        frame_window::set_title(handle, &frame.title());
        theme::apply(handle, theme);
        // Moving and showing the frame lays out the stored frames.
        manager::store(manager.clone());
        frame_window::show_first(handle, &frame)
    });
    if shown.is_err() {
        frame_window::close(handle);
        return shown;
    }
    if let Some(front) = manager.last_used().filter(|&front| front != handle) {
        frame_window::focus(front);
    }
    Ok(())
}

pub fn layout(frame: FrameHandle) -> ShellLayout {
    let compact = manager::read(|manager| manager.settings().is_some_and(|s| s.compact_sidebar));
    ShellLayout::new(frame_window::size(frame), compact, frame_window::CONTROLS)
}

/// What a press at a point of the frame does to its window.
pub fn hit_test(frame: FrameHandle, point: Point) -> ChromeHit {
    let layout = layout(frame);
    let maximized = frame_window::is_maximized(frame);
    let hit = shell::hit_chrome(&layout, frame_window::size(frame), maximized, point);
    let groups = manager::read(|manager| manager.frame(frame).map_or(0, |f| f.groups.len()));
    let strip = GroupStripLayout::compute(layout.title_bar.title, groups);
    if hit == ChromeHit::Caption && strip.is_control(point) {
        ChromeHit::Client
    } else {
        hit
    }
}

pub fn relayout(handle: FrameHandle) {
    // The system can report a move or resize while a window is being placed.
    if LAYING_OUT.replace(true) {
        return;
    }
    let frame = manager::read(|manager| manager.frame(handle).cloned());
    let result = frame.map_or(Ok(()), |frame: Frame| frame_window::lay_out(handle, &frame));
    LAYING_OUT.set(false);
    if let Err(error) = result {
        report_layout_error(error);
    }
}

/// Shows the error once the layout is over. A frame can close before then, so the controller
/// does it.
pub fn report_layout_error(error: String) {
    if LAYOUT_ERROR.replace(Some(error)).is_none() {
        events::post(Event::LayoutFailed);
    }
}

pub fn take_layout_error() -> Option<String> {
    LAYOUT_ERROR.take()
}
