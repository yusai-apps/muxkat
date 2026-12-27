mod content;
mod elements;
mod group_strip;
mod sidebar;
#[cfg(test)]
mod tests;
mod title_bar;

use crate::{
    backend::{Backend, Event},
    text::{UI_FONT, color},
};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, InteractiveElement, IntoElement,
    KeystrokeEvent, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, WindowOptions, div,
};
use gpui_kit::component::{
    input::{InputEvent, InputState},
    theme::{Theme, ThemeMode},
};
use muxkat_shared::ui::{
    geometry::Size,
    input::{CursorKind, Key},
    layout::ShellLayout,
    theme::Palette,
    views::shell,
};
use std::rc::Rc;

/// Reaches the frame from anywhere on the UI thread, including inside window procedures, where
/// updating GPUI directly could hit a borrow that is already in progress.
#[derive(Clone)]
pub struct Handle(mpsc::UnboundedSender<()>);

impl Handle {
    pub fn refresh(&self) {
        // Fails only after the frame has closed.
        let _ = self.0.unbounded_send(());
    }
}

pub fn open(
    options: WindowOptions,
    backend: Rc<dyn Backend>,
    cx: &mut App,
) -> (Handle, Task<gpui::Result<AnyWindowHandle>>) {
    let (sender, refreshes) = mpsc::unbounded();
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| ShellView::new(backend, refreshes, window, cx))
    });
    let window = cx.spawn(async move |_| opened.await.map(|(window, _)| window));
    (Handle(sender), window)
}

pub struct ShellView {
    backend: Rc<dyn Backend>,
    rows: ScrollHandle,
    search: Entity<InputState>,
    name: Entity<InputState>,
    renaming: Option<usize>,
    page: Option<u64>,
    palette: Palette,
    cursor: CursorKind,
    tab_move: Option<sidebar::TabMove>,
    _subscriptions: [Subscription; 4],
}

impl ShellView {
    fn new(
        backend: Rc<dyn Backend>,
        mut refreshes: mpsc::UnboundedReceiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search apps and windows"));
        let typed = cx.subscribe(&search, |this, search, event, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(page) = this.backend.page()
            {
                page.query_changed(&search.read(cx).value());
                cx.notify();
            }
        });
        let name = cx.new(|cx| InputState::new(window, cx));
        let renamed = cx.subscribe(&name, |this, name, event, cx| {
            if this.renaming.is_some()
                && matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
            {
                let name = name.read(cx).value().trim().to_string();
                this.finish_rename((!name.is_empty()).then_some(name));
            }
        });
        let appearance = cx.observe_window_appearance(window, Self::sync);
        let this = cx.weak_entity();
        let own_window = window.window_handle();
        // The search field binds Escape, Enter and the arrows, so the page has to see them first.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            // Every window's keystrokes come through here.
            if window.window_handle() != own_window {
                return;
            }
            let used = this.update(cx, |this, cx| this.key(event, window, cx));
            if used.unwrap_or(false) {
                cx.stop_propagation();
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            while refreshes.next().await.is_some() {
                if this.update_in(cx, Self::sync).is_err() {
                    break;
                }
            }
        })
        .detach();
        let palette = backend.palette();
        style_text_field(palette, cx);
        Self {
            palette,
            backend,
            rows: ScrollHandle::new(),
            search,
            name,
            renaming: None,
            page: None,
            cursor: CursorKind::Default,
            tab_move: None,
            _subscriptions: [typed, renamed, keys, appearance],
        }
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let palette = self.backend.palette();
        if palette != self.palette {
            self.palette = palette;
            style_text_field(palette, cx);
        }
        let page = self.backend.page();
        let id = page.as_ref().map(|p| p.id());
        if id != self.page {
            self.page = id;
            self.cursor = CursorKind::Default;
            if page.is_some_and(|p| p.search_box(Size::default()).is_some()) {
                self.search.update(cx, |search, cx| {
                    search.set_value("", window, cx);
                    search.focus(window, cx);
                });
            } else {
                window.blur(cx);
            }
        }
        let groups = self.backend.groups();
        if groups.renaming != self.renaming {
            self.renaming = groups.renaming;
            match groups.renaming.and_then(|i| groups.names.get(i)) {
                Some(name) => self.name.update(cx, |input, cx| {
                    input.set_value(name.clone(), window, cx);
                    input.focus(window, cx);
                    input.select_all(window, cx);
                }),
                None => window.blur(cx),
            }
        }
        if let Some(row) = self.backend.take_row_to_reveal()
            && let Some(slot) = self.backend.shell().slot(row)
        {
            self.rows.scroll_to_item(sidebar::row_child_index(slot));
        }
        cx.notify();
    }

    fn finish_rename(&mut self, name: Option<String>) {
        self.renaming = None;
        self.backend.send(Event::GroupRenamed(name));
    }

    fn key(&mut self, event: &KeystrokeEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        if event.keystroke.modifiers.modified() {
            return false;
        }
        if self.renaming.is_some() {
            let cancels = event.keystroke.key == "escape";
            if cancels {
                self.finish_rename(None);
            }
            return cancels;
        }
        let key = match event.keystroke.key.as_str() {
            "escape" => Key::Escape,
            "enter" => Key::Enter,
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            digit => match digit.parse() {
                Ok(n @ 1..=9) => Key::Digit(n),
                _ => return false,
            },
        };
        let used = match self.backend.page() {
            Some(page) => page.key(
                key,
                shell_layout(window, &self.backend.shell()).content.size(),
            ),
            None => key == Key::Escape && self.backend.cancel(),
        };
        if used {
            cx.notify();
        }
        used
    }
}

fn style_text_field(pal: Palette, cx: &mut App) {
    let mode = if pal.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, None, cx);
    Theme::update(cx, |theme| {
        theme.foreground = color(pal.text).into();
        theme.muted_foreground = color(pal.muted).into();
        theme.caret = color(pal.accent).into();
    });
}

fn shell_layout(window: &Window, model: &shell::View) -> ShellLayout {
    let viewport = window.viewport_size();
    ShellLayout::new(
        Size::new(viewport.width.into(), viewport.height.into()),
        model.compact_sidebar,
        model.controls,
    )
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !cx.has_active_drag() {
            self.tab_move = None;
        }
        let model = self.backend.shell();
        let pal = self.palette;
        let layout = shell_layout(window, &model);
        let backend = self.backend.clone();
        div()
            .id("frame")
            .relative()
            .size_full()
            .bg(color(pal.bg))
            .font_family(UI_FONT)
            .text_color(color(pal.text))
            .on_click(move |_, _, _| backend.send(Event::Background))
            .child(self.title_bar(&layout.title_bar, model.maximized, pal))
            .child(self.group_strip(layout.title_bar.title, pal))
            .child(self.sidebar(layout.sidebar, &model, pal, cx))
            .child(self.content(layout.content, &model, pal, cx))
    }
}
