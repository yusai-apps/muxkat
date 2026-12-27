//! What a frame's view reads and sends.
use super::{
    AppWindow, Desktop, Frame, ManagedWindow, Session, drag,
    events::{self, Event, UiEvent},
    icons::icons,
    manager, palette,
    settings_page::SettingsPage,
};
use crate::platform::{self, frame_window};
use gpui::RenderImage;
use muxkat_shared::{
    core::app::App,
    session::Screen,
    ui::{rendering::IconId, theme::Palette, views::shell},
    window_manager::{Desktop as _, FrameId},
};
use muxkat_ui::{Backend, GroupStripView, Page};
use std::{rc::Rc, sync::Arc};

pub struct FrameBackend(pub FrameId);

impl FrameBackend {
    fn read<R>(&self, f: impl FnOnce(&Frame) -> R) -> Option<R> {
        manager::read(|manager| manager.by_id(self.0).map(f))
    }

    fn post(&self, event: UiEvent) {
        if let Some(handle) = self.read(|frame| frame.handle).flatten() {
            events::post(Event::Ui(handle, event));
        }
    }
}

#[derive(Default)]
struct SidebarWindows(Vec<(AppWindow, String)>);

impl shell::Windows<ManagedWindow> for SidebarWindows {
    fn icon(&mut self, app: &App) -> Option<IconId> {
        icons().cached_icon(app).flatten()
    }

    fn title(&mut self, managed: &ManagedWindow) -> String {
        let window = Desktop::default().window(managed);
        let title = platform::window_title(&window);
        self.0.push((window, title.clone()));
        title
    }

    fn is_open(&mut self, app: &App) -> bool {
        manager::read(|manager| manager.has_unmanaged_window_of(app))
    }
}

impl Backend for FrameBackend {
    fn shell(&self) -> shell::View {
        let frame = self.read(|frame| {
            let session = frame.groups.current().cloned().unwrap_or_default();
            (frame.handle, session, frame.live_selected().is_some())
        });
        let (handle, session, has_selected_window) =
            frame.unwrap_or_else(|| (None, Session::default(), false));
        let mut windows = SidebarWindows::default();
        let view = shell::view(
            &session.group,
            shell::FrameContext {
                screen: session.screen_view(),
                maximized: handle.is_some_and(frame_window::is_maximized),
                has_selected_window,
                controls: frame_window::CONTROLS,
            },
            &mut windows,
        );
        self.read(|frame| frame.drawn_titles.replace(windows.0));
        view
    }

    fn groups(&self) -> GroupStripView {
        self.read(|frame| {
            let preview = frame.handle.map(drag::preview).unwrap_or_default();
            let drag::Preview { dragged, drop_gap } = preview;
            let sessions = frame.groups.groups().iter();
            GroupStripView {
                names: sessions
                    .map(|session| session.group.name().to_string())
                    .collect(),
                current: frame.groups.current_index(),
                renaming: frame.renaming.as_ref().and_then(|id| frame.position(id)),
                dragged,
                drop_gap,
            }
        })
        .unwrap_or_default()
    }

    fn palette(&self) -> Palette {
        palette()
    }

    fn icon(&self, id: IconId) -> Option<Arc<RenderImage>> {
        icons().image(id)
    }

    fn page(&self) -> Option<Rc<dyn Page>> {
        self.read(|frame| match &frame.groups.current()?.screen {
            Screen::Group => None,
            Screen::Picker(picker) => Some(picker.clone() as Rc<dyn Page>),
            Screen::Settings => Some(Rc::new(SettingsPage(frame.handle?)) as _),
        })
        .flatten()
    }

    fn take_row_to_reveal(&self) -> Option<usize> {
        self.read(|frame| frame.reveal.take()).flatten()
    }

    fn send(&self, event: muxkat_ui::Event) {
        self.post(UiEvent::Frame(event));
    }

    fn cancel(&self) -> bool {
        let can_cancel = self.read(|w| w.groups.current().is_some_and(Session::can_cancel));
        let can_cancel = can_cancel.unwrap_or(false);
        if can_cancel {
            self.post(UiEvent::Cancel);
        }
        can_cancel
    }
}
