#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// Axis-aligned rectangle in logical display units (points / device-independent pixels).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn from_ltrb(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            x: left,
            y: top,
            width: (right - left).max(0.0),
            height: (bottom - top).max(0.0),
        }
    }

    pub fn from_size(size: Size) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: size.width.max(0.0),
            height: size.height.max(0.0),
        }
    }

    pub const fn left(self) -> f32 {
        self.x
    }

    pub const fn top(self) -> f32 {
        self.y
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn center_x(self) -> f32 {
        self.x + self.width * 0.5
    }

    pub fn center_y(self) -> f32 {
        self.y + self.height * 0.5
    }

    pub fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn center(self) -> Point {
        Point::new(self.center_x(), self.center_y())
    }

    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    pub fn contains(self, p: Point) -> bool {
        p.x >= self.left() && p.x < self.right() && p.y >= self.top() && p.y < self.bottom()
    }

    pub fn inset(self, amount: f32) -> Self {
        Self::from_ltrb(
            self.left() + amount,
            self.top() + amount,
            self.right() - amount,
            self.bottom() - amount,
        )
    }

    pub fn intersect(self, other: Self) -> Self {
        Self::from_ltrb(
            self.left().max(other.left()),
            self.top().max(other.top()),
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        )
    }
}

/// How many physical pixels Windows uses for a logical one. macOS works in logical units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScaleFactor(f32);

impl ScaleFactor {
    pub fn from_dpi(dpi: u32) -> Self {
        if dpi == 0 {
            Self(1.0)
        } else {
            Self(dpi as f32 / 96.0)
        }
    }

    pub const fn value(self) -> f32 {
        self.0
    }

    pub fn to_physical_i32(self, logical: f32) -> i32 {
        (logical * self.0).round() as i32
    }

    pub fn from_physical_i32(self, physical: i32) -> f32 {
        physical as f32 / self.0
    }

    pub fn from_physical_point(self, x: i32, y: i32) -> Point {
        Point::new(self.from_physical_i32(x), self.from_physical_i32(y))
    }

    pub fn to_physical_ltrb(self, rect: Rect) -> (i32, i32, i32, i32) {
        (
            self.to_physical_i32(rect.left()),
            self.to_physical_i32(rect.top()),
            self.to_physical_i32(rect.right()),
            self.to_physical_i32(rect.bottom()),
        )
    }
}
