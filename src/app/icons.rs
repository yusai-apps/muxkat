use crate::platform;
use gpui::RenderImage;
use muxkat_shared::{core::app::App, ui::rendering::IconId};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

#[derive(Default)]
struct IconCacheInner {
    by_key: HashMap<String, Option<IconId>>,
    images: Vec<Arc<RenderImage>>,
}

#[derive(Default)]
pub struct IconCache {
    inner: Mutex<IconCacheInner>,
}

/// One cache for the whole app, because GPUI keeps every image it has drawn in GPU memory.
pub fn icons() -> &'static IconCache {
    static ICONS: LazyLock<IconCache> = LazyLock::new(IconCache::default);
    &ICONS
}

impl IconCache {
    pub fn cached_icon(&self, app: &App) -> Option<Option<IconId>> {
        self.inner
            .lock()
            .unwrap()
            .by_key
            .get(&app.icon_cache_key())
            .copied()
    }

    pub fn load_icon(&self, app: &App) -> Option<IconId> {
        if let Some(existing) = self.cached_icon(app) {
            return existing;
        }
        let image = platform::icons::load(app);
        let mut inner = self.inner.lock().unwrap();
        let key = app.icon_cache_key();
        if let Some(&existing) = inner.by_key.get(&key) {
            return existing;
        }
        let id = image.map(|image| {
            inner.images.push(Arc::new(image));
            IconId(inner.images.len() as u64)
        });
        inner.by_key.insert(key, id);
        id
    }

    pub fn image(&self, id: IconId) -> Option<Arc<RenderImage>> {
        let index = usize::try_from(id.0).ok()?.checked_sub(1)?;
        self.inner.lock().unwrap().images.get(index).cloned()
    }
}
