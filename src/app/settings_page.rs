use super::{
    FrameHandle,
    controller::refresh_all,
    events::{self, Event, UiEvent},
};
use crate::platform::{dialogs, theme};
use muxkat_shared::{
    core::settings::{self, AppSettings},
    session::save_error,
    ui::{
        geometry::{Point, Size},
        input::{Hover, Key},
        rendering::Canvas,
        views::settings_page,
    },
};
use muxkat_ui::Page;
use std::cell::RefCell;

struct OpenPage {
    store: settings::Store,
    settings: AppSettings,
    ui: settings_page::State,
}

thread_local! {
    static PAGE: RefCell<Option<OpenPage>> = const { RefCell::new(None) };
}

pub fn open(store: settings::Store, settings: AppSettings) {
    PAGE.set(Some(OpenPage {
        store,
        settings,
        ui: settings_page::State::new(settings_page::Section::General),
    }));
    refresh_all();
}

pub fn update_settings_if_open(settings: AppSettings) {
    PAGE.with_borrow_mut(|slot| {
        if let Some(page) = slot.as_mut() {
            page.settings = settings;
        }
    });
    refresh_all();
}

pub fn close_if_open() {
    PAGE.take();
}

pub struct SettingsPage(pub FrameHandle);

impl SettingsPage {
    fn send(&self, event: UiEvent) {
        events::post(Event::Ui(self.0, event));
    }

    fn with_ui<T: Default>(f: impl FnOnce(&mut settings_page::State) -> T) -> T {
        PAGE.with_borrow_mut(|slot| {
            slot.as_mut()
                .map(|page| f(&mut page.ui))
                .unwrap_or_default()
        })
    }
}

impl Page for SettingsPage {
    fn id(&self) -> u64 {
        0
    }

    fn paint(&self, canvas: &mut dyn Canvas, size: Size) {
        let Some((settings, ui)) = PAGE.with_borrow(|slot| {
            slot.as_ref()
                .map(|page| (page.settings.clone(), page.ui.clone()))
        }) else {
            return;
        };
        let output =
            settings_page::paint(canvas, size, &ui, &settings, theme::palette(settings.theme));
        Self::with_ui(|ui| ui.apply_paint_output(output));
    }

    fn pointer_moved(&self, at: Point, _: Size) -> Hover {
        Self::with_ui(|ui| ui.handle_mouse_move(at))
    }

    fn clicked(&self, at: Point, _: Size) {
        if let Some(action) = Self::with_ui(|ui| ui.hit_action(at)) {
            self.send(UiEvent::Settings(action));
        }
    }

    fn scrolled(&self, pixels: f32, _: Size) {
        Self::with_ui(|ui| ui.scroll_by(-pixels));
    }

    fn key(&self, key: Key, _: Size) -> bool {
        let outcome = PAGE.with_borrow_mut(|slot| {
            slot.as_mut()
                .map_or(settings_page::KeyOutcome::None, |page| {
                    page.ui.handle_key(key)
                })
        });
        match outcome {
            settings_page::KeyOutcome::None => return false,
            settings_page::KeyOutcome::Redraw => {}
            settings_page::KeyOutcome::BackToGroup => self.send(UiEvent::Cancel),
            settings_page::KeyOutcome::Action(action) => self.send(UiEvent::Settings(action)),
        }
        true
    }
}

/// Returns the settings if the action changed them.
pub fn handle_action(
    frame: FrameHandle,
    action: settings_page::Message,
) -> Result<Option<AppSettings>, String> {
    if matches!(action, settings_page::Message::Back) {
        events::post(Event::Ui(frame, UiEvent::Cancel));
        return Ok(None);
    }
    // Native dialogs keep painting the window while open, which borrows PAGE again.
    if let Some(question) = action.confirmation_prompt()
        && !dialogs::confirm(frame, question)
    {
        return Ok(None);
    }
    let saved = PAGE.with_borrow_mut(|slot| {
        let Some(page) = slot.as_mut() else {
            return Ok(None);
        };
        let mut settings = page.settings.clone();
        if !page.ui.update(action, &mut settings) {
            return Ok(None);
        }
        page.store.save(&settings)?;
        page.settings = settings.clone();
        Ok(Some(settings))
    });
    refresh_all();
    saved.map_err(save_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_leaves_the_page_only_while_it_is_open() {
        open(settings::Store::in_memory(), AppSettings::default());
        let frame: FrameHandle = std::ptr::null_mut();
        let page = SettingsPage(frame);
        assert!(page.key(Key::Escape, Size::default()));
        assert_eq!(
            events::take_posted(),
            Some(Event::Ui(frame, UiEvent::Cancel))
        );
        close_if_open();
        assert!(!page.key(Key::Escape, Size::default()));
    }
}
