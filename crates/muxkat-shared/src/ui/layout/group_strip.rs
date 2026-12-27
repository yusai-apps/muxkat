use crate::ui::geometry::{Point, Rect};

const TAB_HEIGHT: f32 = 36.0;
const TAB_MAX_WIDTH: f32 = 170.0;
const ADD_SIZE: f32 = 28.0;
/// Keeps the curves at the foot of the outer tabs clear of the buttons beside them.
const MARGIN: f32 = 8.0;
/// Title bar that stays free to drag the window, however many groups it shows.
const WINDOW_GRIP: f32 = 60.0;

#[derive(Debug, Clone, PartialEq)]
pub struct GroupStripLayout {
    pub bounds: Rect,
    pub tabs: Vec<Rect>,
    pub add: Rect,
}

impl GroupStripLayout {
    /// `title` is the part of the title bar between its buttons.
    pub fn compute(title: Rect, count: usize) -> Self {
        let room = title.width - WINDOW_GRIP - ADD_SIZE - MARGIN * 2.0;
        let width = (room / count.max(1) as f32).clamp(0.0, TAB_MAX_WIDTH);
        let top = title.bottom() - TAB_HEIGHT;
        let left = |index: usize| title.left() + MARGIN + width * index as f32;
        Self {
            bounds: title,
            tabs: (0..count)
                .map(|i| Rect::new(left(i), top, width, TAB_HEIGHT))
                .collect(),
            add: Rect::new(
                left(count) + MARGIN,
                top + (TAB_HEIGHT - ADD_SIZE) * 0.5,
                ADD_SIZE,
                ADD_SIZE,
            ),
        }
    }

    pub fn is_control(&self, point: Point) -> bool {
        self.add.contains(point) || self.tabs.iter().any(|tab| tab.contains(point))
    }

    /// The gap between tabs that a group dropped at `x` goes into.
    pub fn gap_at(&self, x: f32) -> usize {
        self.tabs.iter().filter(|tab| tab.center_x() < x).count()
    }

    pub fn gap_x(&self, gap: usize) -> f32 {
        self.tabs
            .get(gap)
            .map_or(self.add.left() - MARGIN, |next| next.left())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_shrink_to_leave_room_to_drag_the_window() {
        let title = Rect::new(60.0, 0.0, 570.0, 44.0);
        for count in 1..40 {
            let strip = GroupStripLayout::compute(title, count);
            assert!(strip.add.right() <= title.right() - WINDOW_GRIP + 0.01);
            assert!(
                strip
                    .tabs
                    .windows(2)
                    .all(|t| (t[0].right() - t[1].left()).abs() < 0.01)
            );
            assert_eq!(strip.tabs[0].bottom(), title.bottom());
            assert!(strip.tabs[0].width <= TAB_MAX_WIDTH);
            assert!(!strip.is_control(Point::new(title.right() - WINDOW_GRIP * 0.5, 22.0)));
        }
    }

    #[test]
    fn a_drop_goes_to_the_nearest_gap() {
        let strip = GroupStripLayout::compute(Rect::new(60.0, 0.0, 900.0, 44.0), 3);
        assert_eq!(strip.gap_at(0.0), 0);
        for (i, tab) in strip.tabs.iter().enumerate() {
            assert_eq!(strip.gap_at(tab.left() + 1.0), i);
            assert_eq!(strip.gap_at(tab.right() - 1.0), i + 1);
            assert_eq!(
                (strip.gap_x(i), strip.gap_x(i + 1)),
                (tab.left(), tab.right())
            );
        }
        assert_eq!(strip.gap_at(5000.0), 3);
    }
}
