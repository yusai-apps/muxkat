pub mod group_strip;
pub mod picker;
pub mod shell;

pub use group_strip::GroupStripLayout;
pub use picker::{PickerLayout, TileLayout};
pub use shell::{
    CaptionButtons, DETAIL_HEIGHT, FRAME_MARGIN, NAME_HEIGHT, ROW_GAP, ROW_ITEM_GAP,
    ROW_PADDING_LEFT, ROW_PADDING_RIGHT, ShellLayout, TITLE_BAR_GAP, TitleBarLayout,
    WindowControls, row_height, row_icon_size, sidebar_padding,
};

use crate::ui::geometry::{Point, Rect, Size};

pub const MIN_FRAME_SIZE: Size = Size {
    width: 780.0,
    height: 480.0,
};

/// Where a frame without a saved position opens, with even margins around it.
pub fn first_frame_bounds(work_area: Rect) -> Rect {
    let (dx, dy) = (
        (work_area.width / 16.0).floor(),
        (work_area.height / 16.0).floor(),
    );
    Rect::from_ltrb(
        work_area.left() + dx,
        work_area.top() + dy,
        work_area.right() - dx,
        work_area.bottom() - dy,
    )
}

/// The point of a frame that goes under the pointer when the frame opens for a dragged group.
pub fn first_tab_grip(viewport: Size, controls: WindowControls) -> Point {
    let title = ShellLayout::new(viewport, false, controls).title_bar.title;
    GroupStripLayout::compute(title, 1).tabs[0].center()
}

/// The part of a scrollbar's track that shows which part of the content is visible.
pub fn scroll_thumb(track: Rect, offset: f32, max_offset: f32) -> Rect {
    let height = (track.height * track.height / (track.height + max_offset)).max(24.0);
    let progress = offset.clamp(0.0, max_offset) / max_offset;
    let top = track.top() + (track.height - height) * progress;
    Rect::new(track.left(), top, track.width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_group_is_held_by_its_tab_whoever_draws_the_window_buttons() {
        for controls in [
            WindowControls::Drawn,
            WindowControls::Native { inset_width: 72 },
        ] {
            let grip = first_tab_grip(MIN_FRAME_SIZE, controls);
            let title_bar = ShellLayout::new(MIN_FRAME_SIZE, false, controls).title_bar;
            assert!(GroupStripLayout::compute(title_bar.title, 1).tabs[0].contains(grip));
            assert!(!title_bar.is_button(grip));
        }
    }

    #[test]
    fn the_first_frame_has_even_whole_margins_on_a_monitor_to_the_left() {
        assert_eq!(
            first_frame_bounds(Rect::new(-1921.0, 40.0, 1921.0, 1040.0)),
            Rect::new(-1801.0, 105.0, 1681.0, 910.0)
        );
    }
}
