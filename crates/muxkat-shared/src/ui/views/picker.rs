use crate::ui::{
    components::draw_button,
    geometry::{Point, Rect},
    input::{CursorKind, Hover, Key},
    layout::{
        PickerLayout,
        picker::{Section, Tile},
    },
    rendering::{Canvas, FontWeight, IconId, TextAlign, TextStyle},
    theme::Palette,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    Browse,
    Choose(usize),
    Cancel,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub detail: String,
    pub id_hint: Option<String>,
    pub is_window: bool,
    pub icon: Option<IconId>,
}

impl Entry {
    pub fn matches(&self, query_lower: &str) -> bool {
        self.name.to_lowercase().contains(query_lower)
            || self.detail.to_lowercase().contains(query_lower)
            || self
                .id_hint
                .as_ref()
                .is_some_and(|s| s.to_lowercase().contains(query_lower))
    }

    pub fn has_subtitle(&self) -> bool {
        !self.detail.is_empty() && self.detail != self.name
    }
}

#[derive(Debug, Clone)]
pub struct View {
    pub is_replace: bool,
    pub loading: bool,
    pub loaded_icons: usize,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    query: String,
    offset: f32,
    cursor: Option<usize>,
    hover: Option<Message>,
}

impl State {
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn offset(&self) -> f32 {
        self.offset
    }

    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn reset(&mut self) {
        self.offset = 0.0;
        self.cursor = None;
        self.hover = None;
    }

    pub fn set_query(&mut self, raw: &str) {
        self.query = raw.trim().to_lowercase();
        self.reset();
    }

    pub fn navigating(&self) -> bool {
        self.cursor.is_some()
    }

    pub fn layout(&self, content: Rect, model: &View) -> PickerLayout {
        let section = |title, windows| Section {
            title,
            tiles: model
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.is_window == windows && e.matches(&self.query))
                .map(|(entry, e)| Tile {
                    entry,
                    has_subtitle: e.has_subtitle(),
                })
                .collect(),
        };
        let sections = [section("Open windows", true), section("All apps", false)];
        PickerLayout::new(content, !model.is_replace, &sections, self.offset)
    }

    pub fn scroll_by(&mut self, layout: &PickerLayout, pixels: f32) {
        self.offset = (layout.offset + pixels).clamp(0.0, layout.max_offset);
        self.cursor = None;
    }

    pub fn hit_test(layout: &PickerLayout, point: Point) -> Option<Message> {
        if layout.close.contains(point) {
            return Some(Message::Cancel);
        }
        if let Some(browse) = layout.browse
            && browse.contains(point)
        {
            return Some(Message::Browse);
        }
        if !layout.viewport.contains(point) {
            return None;
        }
        layout
            .tiles
            .iter()
            .find(|t| t.bounds.contains(point))
            .map(|t| Message::Choose(t.entry))
    }

    pub fn handle_hover(&mut self, layout: &PickerLayout, point: Point) -> Hover {
        let hit = Self::hit_test(layout, point);
        let cursor = if hit.is_some() {
            CursorKind::Pointer
        } else {
            CursorKind::Default
        };
        let index = match hit {
            Some(Message::Choose(i)) => Some(i),
            _ => None,
        };
        let changed = self.cursor != index || self.hover != hit;
        self.cursor = index;
        self.hover = hit;
        Hover { cursor, changed }
    }

    pub fn handle_key(&mut self, layout: &PickerLayout, key: Key) -> (Option<Message>, bool) {
        let tiles = &layout.tiles;
        let pos = tiles.iter().position(|t| Some(t.entry) == self.cursor);
        let Some(current) = tiles.get(pos.unwrap_or(0)) else {
            return (None, false);
        };
        if key == Key::Enter {
            return (Some(Message::Choose(current.entry)), false);
        }
        let next = match (pos, key) {
            (None, Key::Up | Key::Down | Key::Left | Key::Right) => current,
            (Some(i), Key::Left) => &tiles[i.saturating_sub(1)],
            (Some(i), Key::Right) => &tiles[(i + 1).min(tiles.len() - 1)],
            (_, Key::Up | Key::Down) => {
                let row = current
                    .row
                    .saturating_add_signed(if key == Key::Up { -1 } else { 1 });
                tiles
                    .iter()
                    .filter(|t| t.row == row)
                    .min_by(|a, b| {
                        (a.bounds.left() - current.bounds.left())
                            .abs()
                            .total_cmp(&(b.bounds.left() - current.bounds.left()).abs())
                    })
                    .unwrap_or(current)
            }
            _ => return (None, false),
        };
        let dy = (next.bounds.top() - layout.viewport.top()).min(0.0)
            + (next.bounds.bottom() - layout.viewport.bottom()).max(0.0);
        self.offset = (layout.offset + dy).clamp(0.0, layout.max_offset);
        self.cursor = Some(next.entry);
        (None, true)
    }
}

pub fn paint(
    canvas: &mut dyn Canvas,
    model: &View,
    state: &State,
    layout: &PickerLayout,
    pal: Palette,
) {
    let heading_style = TextStyle::ui(24.0, FontWeight::SemiBold, pal.text, TextAlign::Left);
    let body_center = TextStyle::ui(15.0, FontWeight::Medium, pal.text, TextAlign::Center);
    let body_muted_center = TextStyle::ui(15.0, FontWeight::Medium, pal.muted, TextAlign::Center);
    let small_muted_center = TextStyle::ui(12.0, FontWeight::Medium, pal.muted, TextAlign::Center);
    let small_muted_left = TextStyle::ui(12.0, FontWeight::Medium, pal.muted, TextAlign::Left);

    canvas.draw_text(
        layout.title,
        if model.is_replace {
            "Choose a window"
        } else {
            "Add an app"
        },
        heading_style,
    );
    draw_button(
        canvas,
        layout.close,
        "Cancel   Esc",
        false,
        state.hover == Some(Message::Cancel),
        pal,
    );

    canvas.fill_rounded_rect(layout.search_box, 8.0, pal.picker_search_bg);
    if let Some(browse) = layout.browse {
        draw_button(
            canvas,
            browse,
            "Browse…",
            false,
            state.hover == Some(Message::Browse),
            pal,
        );
    }

    let v = layout.viewport;
    if model.loading {
        canvas.draw_text(
            layout.empty_msg,
            "Finding apps and windows…",
            body_muted_center,
        );
    } else if layout.tiles.is_empty() {
        canvas.draw_text(
            layout.empty_msg,
            "No matching apps or windows",
            body_muted_center,
        );
    }

    if model.loaded_icons < model.entries.len() && !model.is_replace && !model.entries.is_empty() {
        let bar = layout.progress;
        canvas.fill_rect(bar, pal.picker_search_bg);
        let fill_w = bar.width * (model.loaded_icons as f32 / model.entries.len() as f32);
        canvas.fill_rect(
            Rect::new(bar.left(), bar.top(), fill_w, bar.height),
            pal.accent,
        );
    }

    if let Some(bar) = layout.scrollbar {
        canvas.fill_rounded_rect(bar, 2.0, pal.picker_scrollbar);
    }

    canvas.push_clip(v);
    for (title, r) in &layout.headings {
        canvas.draw_text(*r, title, small_muted_left);
    }
    for tile in &layout.tiles {
        let r = tile.bounds;
        if r.bottom() <= v.top() || r.top() >= v.bottom() {
            continue;
        }
        let c = &model.entries[tile.entry];
        let selected = state.cursor == Some(tile.entry);
        if selected {
            canvas.fill_rounded_rect(r, 10.0, pal.accent);
        }
        let inner = if selected { r.inset(2.0) } else { r };
        canvas.fill_rounded_rect(
            inner,
            9.0,
            if selected {
                pal.card_selected
            } else {
                pal.card
            },
        );
        canvas.draw_app_icon(tile.icon, c.icon, pal.text);
        canvas.draw_text(tile.name, &c.name, body_center);
        if let Some(sub) = tile.subtitle {
            canvas.draw_text(sub, &c.detail, small_muted_center);
        }
    }
    canvas.pop_clip();
}
