use super::scroll_thumb;
use crate::ui::geometry::{Rect, Size};

const TILE_HEIGHT: f32 = 104.0;
const TILE_GAP: f32 = 10.0;
/// The width of a tile and the gap after it, before tiles grow to fill the row.
const TILE_PITCH: f32 = 158.0;
const HEADING_HEIGHT: f32 = 36.0;
pub const TILE_ROW_PITCH: f32 = TILE_HEIGHT + TILE_GAP;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub entry: usize,
    pub has_subtitle: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
    pub tiles: Vec<Tile>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TileLayout {
    pub entry: usize,
    pub row: usize,
    pub bounds: Rect,
    pub icon: Rect,
    pub name: Rect,
    pub subtitle: Option<Rect>,
}

impl TileLayout {
    fn new(tile: Tile, row: usize, bounds: Rect) -> Self {
        const ICON_SIZE: f32 = 32.0;
        const NAME_HEIGHT: f32 = 22.0;
        const SUBTITLE_HEIGHT: f32 = 19.0;
        let subtitle_height = if tile.has_subtitle {
            SUBTITLE_HEIGHT
        } else {
            0.0
        };
        let stack = ICON_SIZE + 6.0 + NAME_HEIGHT + subtitle_height;
        let top = (bounds.center_y() - stack * 0.5).round();
        let line = |y, height| Rect::new(bounds.left() + 9.0, y, bounds.width - 18.0, height);
        let name = line(top + ICON_SIZE + 6.0, NAME_HEIGHT);
        Self {
            entry: tile.entry,
            row,
            bounds,
            icon: Rect::new(
                (bounds.center_x() - ICON_SIZE * 0.5).round(),
                top,
                ICON_SIZE,
                ICON_SIZE,
            ),
            name,
            subtitle: tile
                .has_subtitle
                .then(|| line(name.bottom(), SUBTITLE_HEIGHT)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PickerLayout {
    pub title: Rect,
    pub close: Rect,
    pub search_box: Rect,
    pub search_edit: Rect,
    pub browse: Option<Rect>,
    pub progress: Rect,
    pub viewport: Rect,
    pub empty_msg: Rect,
    pub headings: Vec<(&'static str, Rect)>,
    pub tiles: Vec<TileLayout>,
    pub offset: f32,
    pub max_offset: f32,
    pub scrollbar: Option<Rect>,
}

impl PickerLayout {
    pub fn new(content: Rect, show_browse: bool, sections: &[Section], offset: f32) -> Self {
        const BUTTON_WIDTH: f32 = 108.0;
        let page = Rect::from_ltrb(
            content.left() + 32.0,
            content.top() + 20.0,
            content.right() - 32.0,
            content.bottom() - 16.0,
        );
        let button_left = page.right() - BUTTON_WIDTH;
        let search_top = page.top() + 56.0;
        let browse = show_browse.then(|| Rect::new(button_left, search_top, BUTTON_WIDTH, 40.0));
        let search_right = browse.map_or(page.right(), |browse| browse.left() - 12.0);
        let search_box = Rect::from_ltrb(page.left(), search_top, search_right, search_top + 40.0);
        let progress = Rect::new(page.left(), search_box.bottom() + 5.0, page.width, 2.0);
        let viewport = Rect::from_ltrb(
            page.left(),
            progress.bottom() + 3.0,
            page.right(),
            page.bottom(),
        );

        let filled = || sections.iter().filter(|section| !section.tiles.is_empty());
        let columns = ((viewport.width + TILE_GAP) / TILE_PITCH).floor().max(1.0) as usize;
        let rows_of = |section: &Section| section.tiles.len().div_ceil(columns);
        let height: f32 = filled()
            .map(|section| HEADING_HEIGHT + rows_of(section) as f32 * TILE_ROW_PITCH)
            .sum();
        let max_offset = (height - TILE_GAP - viewport.height).max(0.0);
        let offset = offset.clamp(0.0, max_offset);

        let pitch = (viewport.width + TILE_GAP) / columns as f32;
        // Whole pixels keep the edges of tiles sharp.
        let column = |index: usize| (viewport.left() + pitch * index as f32).round();
        let (mut headings, mut tiles) = (Vec::new(), Vec::new());
        let (mut top, mut first_row) = (viewport.top() - offset, 0);
        for section in filled() {
            let heading = Rect::new(viewport.left(), top, viewport.width, HEADING_HEIGHT);
            headings.push((section.title, heading));
            top += HEADING_HEIGHT;
            for (i, &tile) in section.tiles.iter().enumerate() {
                let (row, i) = (i / columns, i % columns);
                let y = top + row as f32 * TILE_ROW_PITCH;
                let right = column(i + 1) - TILE_GAP;
                let bounds = Rect::from_ltrb(column(i), y, right, y + TILE_HEIGHT);
                tiles.push(TileLayout::new(tile, first_row + row, bounds));
            }
            top += rows_of(section) as f32 * TILE_ROW_PITCH;
            first_row += rows_of(section);
        }

        let scrollbar = (max_offset > 0.0).then(|| {
            let x = viewport.right() + 14.0;
            let track = Rect::new(x, viewport.top(), 4.0, viewport.height);
            scroll_thumb(track, offset, max_offset)
        });

        Self {
            title: Rect::from_ltrb(page.left(), page.top(), button_left, page.top() + 40.0),
            close: Rect::new(button_left, page.top() + 2.0, BUTTON_WIDTH, 36.0),
            search_box,
            search_edit: Rect::from_ltrb(
                search_box.left() + 12.0,
                search_top + 8.0,
                search_box.right() - 12.0,
                search_top + 32.0,
            ),
            browse,
            progress,
            viewport,
            empty_msg: Rect::new(viewport.left(), viewport.top() + 30.0, viewport.width, 36.0),
            headings,
            tiles,
            offset,
            max_offset,
            scrollbar,
        }
    }

    /// Where the search field goes, which doesn't depend on what is listed.
    pub fn search_edit(size: Size, show_browse: bool) -> Rect {
        Self::new(Rect::from_size(size), show_browse, &[], 0.0).search_edit
    }
}
