use crate::ui::{
    geometry::Rect,
    rendering::{Canvas, FontWeight, TextAlign, TextStyle},
    theme::{Color, Palette},
};

const BUTTON_PADDING: f32 = 16.0;
const BUTTON_MIN_WIDTH: f32 = 72.0;
pub const BUTTON_GAP: f32 = 8.0;

fn button_text(color: Color) -> TextStyle {
    TextStyle::ui(12.0, FontWeight::Regular, color, TextAlign::Center)
}

pub fn button_width(canvas: &dyn Canvas, label: &str) -> f32 {
    let text = canvas.measure_text(label, button_text(Color::BLACK)).width;
    (text.ceil() + BUTTON_PADDING * 2.0).max(BUTTON_MIN_WIDTH)
}

pub fn draw_button(
    canvas: &mut dyn Canvas,
    rect: Rect,
    label: &str,
    primary: bool,
    hovered: bool,
    pal: Palette,
) {
    let bg = match (primary, hovered) {
        (true, true) => pal.accent.mix(pal.text, 0.15),
        (true, false) => pal.accent,
        (false, true) => pal.active_bg,
        (false, false) => pal.card_alt,
    };
    let fg = if primary { pal.accent_text } else { pal.text };
    canvas.fill_rounded_rect(rect, 7.0, bg);
    canvas.draw_text(rect, label, button_text(fg));
}

pub fn trailing_buttons(
    canvas: &dyn Canvas,
    right: f32,
    top: f32,
    height: f32,
    labels: &[&str],
) -> Vec<Rect> {
    let mut x = right;
    let mut rects: Vec<_> = labels
        .iter()
        .rev()
        .map(|label| {
            let width = button_width(canvas, label);
            let rect = Rect::new(x - width, top, width, height);
            x -= width + BUTTON_GAP;
            rect
        })
        .collect();
    rects.reverse();
    rects
}

pub fn wrap_text(canvas: &dyn Canvas, text: &str, style: TextStyle, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_inclusive(' ') {
            let candidate = format!("{line}{word}");
            if !line.is_empty() && canvas.measure_text(candidate.trim_end(), style).width > width {
                lines.push(line.trim_end().to_string());
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        lines.push(line.trim_end().to_string());
    }
    lines
}

pub fn draw_toggle(canvas: &mut dyn Canvas, track: Rect, on: bool, pal: Palette) {
    canvas.fill_rounded_rect(
        track,
        track.height * 0.5,
        if on { pal.accent } else { pal.track_off },
    );
    let pad = 4.0;
    let size = track.height - pad * 2.0;
    let x = if on {
        track.right() - pad - size
    } else {
        track.left() + pad
    };
    canvas.fill_rounded_rect(
        Rect::new(x, track.top() + pad, size, size),
        size * 0.5,
        if on { pal.accent_text } else { pal.text },
    );
}
