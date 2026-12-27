use super::{
    AppWindow, Desktop, FrameHandle,
    events::{self, Event, UiEvent},
    icons::icons,
    palette,
};
use crate::platform::{self, catalog};
use muxkat_shared::{
    core::{
        app::{App, Identity},
        group::TabId,
    },
    session::{self, Choice, PickerPage},
    ui::{
        geometry::{Point, Rect, Size},
        input::{Hover, Key},
        layout::PickerLayout,
        rendering::Canvas,
        views::picker as picker_view,
    },
    window_manager::Desktop as _,
};
use muxkat_ui::Page;
use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

fn window_choice(window: AppWindow, app: Arc<App>) -> Choice<AppWindow> {
    Choice {
        app,
        title: platform::window_title(&window),
        window: Some(window),
    }
}

/// The windows of an app that no group has yet.
pub fn open_windows(app: &Arc<App>) -> Result<Vec<Choice<AppWindow>>, String> {
    let windows = Desktop::default().ungrouped(|id| app.identity.matches(id))?;
    let windows = windows.into_iter();
    Ok(windows
        .map(|(window, _)| window_choice(window, app.clone()))
        .collect())
}

struct Found(Vec<Choice<AppWindow>>);

// SAFETY: A choice names a window of another process, which any thread may do. It isn't `Send`
// only because the name is a raw pointer.
unsafe impl Send for Found {}

struct CachedLayout {
    panel: Rect,
    query: String,
    offset: f32,
    layout: Rc<PickerLayout>,
}

pub struct Picker {
    frame: FrameHandle,
    view: RefCell<Option<Rc<picker_view::View>>>,
    layout: RefCell<Option<CachedLayout>>,
    entries: OnceCell<Vec<Choice<AppWindow>>>,
    scan: Option<mpsc::Receiver<Result<Found, String>>>,
    /// Dropped with the picker, which stops the discovery thread from loading more icons.
    alive: Arc<()>,
    target_tab: Option<TabId>,
    ui: RefCell<picker_view::State>,
    id: u64,
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Picker {
    pub fn windows(frame: FrameHandle, target_tab: TabId, entries: Vec<Choice<AppWindow>>) -> Self {
        for choice in &entries {
            icons().load_icon(&choice.app);
        }
        Self {
            frame,
            entries: entries.into(),
            scan: None,
            alive: Arc::default(),
            view: RefCell::default(),
            layout: RefCell::default(),
            target_tab: Some(target_tab),
            ui: RefCell::default(),
            id: next_id(),
        }
    }

    pub fn entries(&self) -> &[Choice<AppWindow>] {
        self.entries.get().map_or(&[], Vec::as_slice)
    }

    pub fn loading(&self) -> bool {
        self.entries.get().is_none()
    }

    pub fn receive(&self) -> Result<(), String> {
        self.view.take();
        if let Some(scan) = &self.scan
            && self.loading()
        {
            let result = match scan.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("App discovery stopped unexpectedly.".into());
                }
            };
            let Found(entries) = result?;
            self.layout.take();
            self.entries.get_or_init(|| entries);
        }
        Ok(())
    }

    pub fn new(frame: FrameHandle, excluded: Vec<Identity>) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let picker = Self {
            frame,
            entries: OnceCell::new(),
            scan: Some(rx),
            alive: Arc::default(),
            view: RefCell::default(),
            layout: RefCell::default(),
            target_tab: None,
            ui: RefCell::default(),
            id: next_id(),
        };
        let alive = Arc::downgrade(&picker.alive);
        let notify = platform::catalog_notifier();
        std::thread::Builder::new()
            .name("App discovery".into())
            .spawn(move || {
                let scan = || {
                    let result = Self::discover(&excluded);
                    let found = result.iter().flatten().map(|c| c.app.clone());
                    let apps: Vec<_> = found.collect();
                    if tx.send(result.map(Found)).is_err() {
                        return;
                    }
                    notify();
                    for batch in apps.chunks(12) {
                        for app in batch {
                            if alive.strong_count() == 0 {
                                return;
                            }
                            icons().load_icon(app);
                        }
                        notify();
                    }
                };
                if let Err(error) = catalog::run_scan(scan) {
                    let _ = tx.send(Err(error));
                    notify();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(picker)
    }

    fn discover(excluded: &[Identity]) -> Result<Vec<Choice<AppWindow>>, String> {
        let installed = catalog::installed()?;
        let mut entries = vec![];
        for (window, id) in Desktop::default().ungrouped(|_| true)? {
            let app = installed
                .iter()
                .find(|a| a.identity.matches(&id))
                .cloned()
                .or_else(|| catalog::app_at(id.path.as_deref()?))
                .or_else(|| Some(App::new(id.id.clone()?, id)));
            if let Some(app) = app {
                entries.push(window_choice(window, app))
            }
        }
        Ok(session::catalog(entries, installed, excluded))
    }

    fn layout(
        &self,
        panel: Rect,
        ui: &picker_view::State,
        view: &picker_view::View,
    ) -> Rc<PickerLayout> {
        if let Some(cache) = self.layout.borrow().as_ref()
            && cache.panel == panel
            && cache.query == ui.query()
            && cache.offset == ui.offset()
        {
            return cache.layout.clone();
        }
        let layout = Rc::new(ui.layout(panel, view));
        self.layout.replace(Some(CachedLayout {
            panel,
            query: ui.query().to_string(),
            offset: ui.offset(),
            layout: layout.clone(),
        }));
        layout
    }

    fn view(&self) -> Rc<picker_view::View> {
        if let Some(view) = self.view.borrow().as_ref() {
            return view.clone();
        }
        let cache = icons();
        let entries = self.entries();
        let mut loaded_icons = 0;
        let items = session::entries(entries, |app| {
            let cached = cache.cached_icon(app);
            loaded_icons += usize::from(cached.is_some());
            cached.flatten()
        });
        let view = Rc::new(picker_view::View {
            is_replace: self.target_tab.is_some(),
            loading: self.loading(),
            loaded_icons,
            entries: items,
        });
        self.view.replace(Some(view.clone()));
        view
    }
}

impl Picker {
    fn send(&self, event: UiEvent) {
        events::post(Event::Ui(self.frame, event));
    }

    pub fn view_and_layout(&self, size: Size) -> (Rc<picker_view::View>, Rc<PickerLayout>) {
        let view = self.view();
        let layout = self.layout(Rect::from_size(size), &self.ui.borrow(), &view);
        (view, layout)
    }
}

impl Page for Picker {
    fn id(&self) -> u64 {
        self.id
    }

    fn paint(&self, canvas: &mut dyn Canvas, size: Size) {
        let (view, layout) = self.view_and_layout(size);
        let ui = self.ui.borrow().clone();
        picker_view::paint(canvas, &view, &ui, &layout, palette());
    }

    fn pointer_moved(&self, at: Point, size: Size) -> Hover {
        let (_, layout) = self.view_and_layout(size);
        self.ui.borrow_mut().handle_hover(&layout, at)
    }

    fn clicked(&self, at: Point, size: Size) {
        let (_, layout) = self.view_and_layout(size);
        if let Some(message) = picker_view::State::hit_test(&layout, at) {
            self.send(UiEvent::Picker(message));
        }
    }

    fn scrolled(&self, pixels: f32, size: Size) {
        let (_, layout) = self.view_and_layout(size);
        self.ui.borrow_mut().scroll_by(&layout, -pixels);
    }

    fn key(&self, key: Key, size: Size) -> bool {
        match key {
            Key::Escape => {
                self.send(UiEvent::Cancel);
                return true;
            }
            Key::Enter | Key::Up | Key::Down => {}
            // The search field moves its caret with these until a tile is highlighted.
            Key::Left | Key::Right if self.ui.borrow().navigating() => {}
            _ => return false,
        }
        let (_, layout) = self.view_and_layout(size);
        let (message, _) = self.ui.borrow_mut().handle_key(&layout, key);
        if let Some(message) = message {
            self.send(UiEvent::Picker(message));
        }
        true
    }

    fn search_box(&self, size: Size) -> Option<Rect> {
        let show_browse = self.target_tab.is_none();
        Some(PickerLayout::search_edit(size, show_browse))
    }

    fn query_changed(&self, query: &str) {
        self.ui.borrow_mut().set_query(query);
    }
}

impl PickerPage for Picker {
    type Window = AppWindow;

    fn target_tab(&self) -> Option<TabId> {
        self.target_tab
    }

    fn choice(&self, index: usize) -> Option<Choice<AppWindow>> {
        self.entries().get(index).cloned()
    }
}
