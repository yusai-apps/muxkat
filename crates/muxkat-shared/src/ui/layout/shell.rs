use crate::ui::geometry::{Point, Rect, Size};

const TITLE_BAR_HEIGHT: f32 = 44.0;
const CAPTION_BUTTON_WIDTH: f32 = 46.0;
/// Between the title bar and what is below it.
pub const TITLE_BAR_GAP: f32 = 4.0;
/// Below the content and the sidebar, and right of the content.
pub const FRAME_MARGIN: f32 = 10.0;
pub const ROW_GAP: f32 = 2.0;
pub const ROW_PADDING_LEFT: f32 = 10.0;
pub const ROW_PADDING_RIGHT: f32 = 12.0;
/// Between the icon, the label and the shortcut of a row.
pub const ROW_ITEM_GAP: f32 = 11.0;
pub const NAME_HEIGHT: f32 = 17.0;
pub const DETAIL_HEIGHT: f32 = 15.0;

pub const fn sidebar_padding(compact: bool) -> f32 {
    if compact { 8.0 } else { 10.0 }
}

pub const fn row_height(compact: bool) -> f32 {
    if compact { 48.0 } else { 46.0 }
}

pub const fn row_icon_size(compact: bool) -> f32 {
    if compact { 28.0 } else { 24.0 }
}

/// Where the buttons that minimize, maximize and close the window are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowControls {
    /// Muxkat draws them at the right end of the title bar.
    Drawn,
    /// The system draws them at the left end, inside `inset_width`.
    Native { inset_width: u16 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionButtons {
    pub minimize: Rect,
    pub maximize: Rect,
    pub close: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TitleBarLayout {
    pub bounds: Rect,
    pub toggle_sidebar: Rect,
    /// The part between the buttons.
    pub title: Rect,
    pub caption_buttons: Option<CaptionButtons>,
}

impl TitleBarLayout {
    fn new(width: f32, controls: WindowControls) -> Self {
        let bounds = Rect::new(0.0, 0.0, width, TITLE_BAR_HEIGHT);
        let toggle_left = match controls {
            WindowControls::Drawn => 14.0,
            WindowControls::Native { inset_width } => f32::from(inset_width) + 8.0,
        };
        let toggle_sidebar = Rect::new(toggle_left, 6.0, 36.0, 32.0);
        let button = |from_right: f32| {
            let x = width - CAPTION_BUTTON_WIDTH * from_right;
            Rect::new(x, 0.0, CAPTION_BUTTON_WIDTH, TITLE_BAR_HEIGHT)
        };
        let caption_buttons = (controls == WindowControls::Drawn).then(|| CaptionButtons {
            minimize: button(3.0),
            maximize: button(2.0),
            close: button(1.0),
        });
        let title_right = caption_buttons
            .as_ref()
            .map_or(width - 14.0, |buttons| buttons.minimize.left() - 10.0);
        Self {
            bounds,
            toggle_sidebar,
            title: Rect::from_ltrb(
                toggle_sidebar.right() + 10.0,
                0.0,
                title_right,
                TITLE_BAR_HEIGHT,
            ),
            caption_buttons,
        }
    }

    pub fn is_button(&self, point: Point) -> bool {
        let caption = self.caption_buttons.iter();
        caption
            .flat_map(|buttons| [buttons.minimize, buttons.maximize, buttons.close])
            .chain([self.toggle_sidebar])
            .any(|button| button.contains(point))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShellLayout {
    pub title_bar: TitleBarLayout,
    pub sidebar: Rect,
    /// Where the selected app's window or a page goes.
    pub content: Rect,
    /// The settings button.
    pub settings: Rect,
}

impl ShellLayout {
    pub fn new(viewport: Size, compact: bool, controls: WindowControls) -> Self {
        let (width, height) = (viewport.width.max(0.0), viewport.height.max(0.0));
        let sidebar_width = if compact { 64.0 } else { 224.0 };
        let content = Rect::from_ltrb(
            sidebar_width,
            TITLE_BAR_HEIGHT + TITLE_BAR_GAP,
            width - FRAME_MARGIN,
            height - FRAME_MARGIN,
        );
        let padding = sidebar_padding(compact);
        let row = row_height(compact);
        let settings_width = if compact {
            sidebar_width - padding * 2.0
        } else {
            row
        };
        Self {
            title_bar: TitleBarLayout::new(width, controls),
            sidebar: Rect::from_ltrb(0.0, TITLE_BAR_HEIGHT, sidebar_width, height),
            content,
            settings: Rect::new(
                sidebar_width - padding - settings_width,
                height - FRAME_MARGIN - row,
                settings_width,
                row,
            ),
        }
    }
}
