use gpui::{Font, Pixels, Rgba, ShapedLine, SharedString, TextRun, Window, font, px, rgba};
use muxkat_shared::ui::{rendering::FontWeight, theme::Color};

#[cfg(windows)]
pub const UI_FONT: &str = "Segoe UI";
#[cfg(not(windows))]
pub const UI_FONT: &str = ".SystemUIFont";

pub fn color(c: Color) -> Rgba {
    rgba(u32::from_be_bytes([c.r, c.g, c.b, c.a]))
}

pub fn weight(weight: FontWeight) -> gpui::FontWeight {
    gpui::FontWeight(f32::from(weight.numeric()))
}

pub fn font_for(w: FontWeight) -> Font {
    Font {
        weight: weight(w),
        ..font(UI_FONT)
    }
}

pub fn shape(window: &Window, text: &str, size: f32, font: Font, color: Rgba) -> ShapedLine {
    let text: SharedString = text.replace(['\n', '\r'], " ").into();
    let run = TextRun {
        len: text.len(),
        font,
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text, px(size), &[run], None)
}

pub fn shape_to_fit(
    window: &Window,
    text: &str,
    size: f32,
    font: Font,
    color: Rgba,
    width: Pixels,
) -> ShapedLine {
    let whole = shape(window, text, size, font.clone(), color);
    if whole.width() <= width {
        return whole;
    }
    let ends: Vec<usize> = text.char_indices().map(|(end, _)| end).collect();
    let shortened = |end: usize| {
        let kept = text[..end].trim_end();
        shape(
            window,
            &format!("{kept}\u{2026}"),
            size,
            font.clone(),
            color,
        )
    };
    let fitting = ends.partition_point(|&end| shortened(end).width() <= width);
    shortened(ends[..fitting].last().copied().unwrap_or(0))
}
