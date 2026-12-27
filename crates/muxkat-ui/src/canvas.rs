use crate::{
    backend::Backend,
    symbols::paint_symbol,
    text::{color, font_for, shape, shape_to_fit},
};
use gpui::{App, Bounds, ContentMask, Pixels, ShapedLine, Window, fill, point, px, size};
use muxkat_shared::ui::{
    geometry::{Rect, Size},
    rendering::{Canvas, IconId, Symbol, TextAlign, TextStyle},
    theme::Color,
    views::shell::look,
};

pub struct GpuiCanvas<'a> {
    pub origin: gpui::Point<Pixels>,
    pub window: &'a mut Window,
    pub cx: &'a mut App,
    pub backend: &'a dyn Backend,
    clips: Vec<Bounds<Pixels>>,
}

impl<'a> GpuiCanvas<'a> {
    pub fn new(
        origin: gpui::Point<Pixels>,
        window: &'a mut Window,
        cx: &'a mut App,
        backend: &'a dyn Backend,
    ) -> Self {
        Self {
            origin,
            window,
            cx,
            backend,
            clips: Vec::new(),
        }
    }

    fn bounds(&self, r: Rect) -> Bounds<Pixels> {
        Bounds::new(
            self.origin + point(px(r.left()), px(r.top())),
            size(px(r.width.max(0.0)), px(r.height.max(0.0))),
        )
    }

    fn clipped(&mut self, draw: impl FnOnce(&mut Window, &mut App)) {
        let mask = self.clips.last().map(|&bounds| ContentMask { bounds });
        let cx = &mut *self.cx;
        self.window
            .with_content_mask(mask, |window| draw(window, cx));
    }

    fn draw_line_of_text(&mut self, rect: Rect, line: ShapedLine, align: TextAlign) {
        let bounds = self.bounds(rect);
        let slack = bounds.size.width - line.width();
        let inset = match align {
            TextAlign::Left => px(0.0),
            TextAlign::Center => slack / 2.0,
            TextAlign::Right => slack,
        };
        let origin = bounds.origin + point(inset, px(0.0));
        self.clipped(|window, cx| {
            let _ = line.paint(
                origin,
                bounds.size.height,
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            );
        });
    }
}

impl Canvas for GpuiCanvas<'_> {
    fn fill_rect(&mut self, rect: Rect, c: Color) {
        let quad = fill(self.bounds(rect), color(c));
        self.clipped(|window, _| window.paint_quad(quad));
    }

    fn fill_rounded_rect(&mut self, rect: Rect, radius: f32, c: Color) {
        let quad = fill(self.bounds(rect), color(c)).corner_radii(px(radius));
        self.clipped(|window, _| window.paint_quad(quad));
    }

    fn draw_text(&mut self, rect: Rect, text: &str, style: TextStyle) {
        let line = shape_to_fit(
            self.window,
            text,
            style.size,
            font_for(style.weight),
            color(style.color),
            px(rect.width),
        );
        self.draw_line_of_text(rect, line, style.align);
    }

    fn measure_text(&self, text: &str, style: TextStyle) -> Size {
        let font = font_for(style.weight);
        let line = shape(self.window, text, style.size, font, color(style.color));
        Size::new(line.width().into(), (line.ascent + line.descent).into())
    }

    fn draw_symbol(&mut self, rect: Rect, symbol: Symbol, size: f32, c: Color) {
        let bounds = self.bounds(rect);
        self.clipped(|window, cx| paint_symbol(symbol, size, bounds, color(c), window, cx));
    }

    fn draw_app_icon(&mut self, rect: Rect, icon: Option<IconId>, fallback: Color) {
        let Some(image) = icon.and_then(|id| self.backend.icon(id)) else {
            let size = look::DEFAULT_APP_SYMBOL_SIZE;
            self.draw_symbol(rect, Symbol::DefaultApp, size, fallback);
            return;
        };
        let bounds = self.bounds(rect);
        self.clipped(|window, _| {
            let _ = window.paint_image(bounds, bounds, px(0.0).into(), image, 0, false);
        });
    }

    fn push_clip(&mut self, rect: Rect) {
        let bounds = self.bounds(rect);
        let clip = self
            .clips
            .last()
            .map_or(bounds, |outer| outer.intersect(&bounds));
        self.clips.push(clip);
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }
}
