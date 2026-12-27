use crate::ui::{
    geometry::{Rect, Size},
    theme::Color,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    Medium,
    SemiBold,
}

impl FontWeight {
    pub const fn numeric(self) -> u16 {
        match self {
            Self::Regular => 400,
            Self::Medium => 500,
            Self::SemiBold => 600,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: FontWeight,
    pub align: TextAlign,
    pub color: Color,
}

impl TextStyle {
    pub const fn ui(size: f32, weight: FontWeight, color: Color, align: TextAlign) -> Self {
        Self {
            size,
            weight,
            align,
            color,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Symbol {
    Menu,
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    WindowClose,
    AddApp,
    Settings,
    DefaultApp,
    Groups,
}

/// Names an app icon that the platform has loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IconId(pub u64);

/// What pages draw on. GPUI implements it, and so does a recorder for tests.
pub trait Canvas {
    fn fill_rect(&mut self, rect: Rect, color: Color);
    fn fill_rounded_rect(&mut self, rect: Rect, radius: f32, color: Color);
    fn draw_text(&mut self, rect: Rect, text: &str, style: TextStyle);
    fn measure_text(&self, text: &str, style: TextStyle) -> Size;
    fn draw_symbol(&mut self, rect: Rect, symbol: Symbol, size: f32, color: Color);
    fn draw_app_icon(&mut self, rect: Rect, icon: Option<IconId>, fallback: Color);
    fn push_clip(&mut self, rect: Rect);
    fn pop_clip(&mut self);
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawOp {
    FillRect {
        rect: Rect,
        color: Color,
    },
    FillRoundedRect {
        rect: Rect,
        radius: f32,
        color: Color,
    },
    DrawText {
        rect: Rect,
        text: String,
        style: TextStyle,
    },
    DrawSymbol {
        rect: Rect,
        symbol: Symbol,
        size: f32,
        color: Color,
    },
    DrawAppIcon {
        rect: Rect,
        icon: Option<IconId>,
    },
    PushClip {
        rect: Rect,
    },
    PopClip,
}

/// Records what a page draws, for tests.
#[derive(Debug, Default)]
pub struct RecordingCanvas {
    pub ops: Vec<DrawOp>,
}

impl RecordingCanvas {
    pub fn new() -> Self {
        Self { ops: Vec::new() }
    }

    pub fn texts(&self) -> Vec<&str> {
        self.ops
            .iter()
            .filter_map(|op| match op {
                DrawOp::DrawText { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
}

impl Canvas for RecordingCanvas {
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.ops.push(DrawOp::FillRect { rect, color });
    }

    fn fill_rounded_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        self.ops.push(DrawOp::FillRoundedRect {
            rect,
            radius,
            color,
        });
    }

    fn draw_text(&mut self, rect: Rect, text: &str, style: TextStyle) {
        self.ops.push(DrawOp::DrawText {
            rect,
            text: text.to_string(),
            style,
        });
    }

    fn measure_text(&self, text: &str, style: TextStyle) -> Size {
        let char_w = style.size * 0.55;
        Size::new(text.chars().count() as f32 * char_w, style.size * 1.3)
    }

    fn draw_symbol(&mut self, rect: Rect, symbol: Symbol, size: f32, color: Color) {
        self.ops.push(DrawOp::DrawSymbol {
            rect,
            symbol,
            size,
            color,
        });
    }

    fn draw_app_icon(&mut self, rect: Rect, icon: Option<IconId>, _fallback: Color) {
        self.ops.push(DrawOp::DrawAppIcon { rect, icon });
    }

    fn push_clip(&mut self, rect: Rect) {
        self.ops.push(DrawOp::PushClip { rect });
    }

    fn pop_clip(&mut self) {
        self.ops.push(DrawOp::PopClip);
    }
}
