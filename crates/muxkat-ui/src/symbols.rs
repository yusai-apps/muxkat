//! Draws symbols with the icon font of Windows, or with the shapes below where there is none.
use gpui::{App, Bounds, IntoElement, Pixels, Rgba, Styled, Window, canvas, px};
use muxkat_shared::ui::rendering::Symbol;

/// Takes the text color of the element around it.
pub fn symbol(symbol: Symbol, size: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let color = window.text_style().color.into();
            paint_symbol(symbol, size, bounds, color, window, cx);
        },
    )
    .flex_none()
    .size(px(size))
}

/// Draws a symbol in the middle of `bounds`.
#[cfg(windows)]
pub fn paint_symbol(
    symbol: Symbol,
    size: f32,
    bounds: Bounds<Pixels>,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let glyph = match symbol {
        Symbol::Menu => "\u{e700}",
        Symbol::WindowMinimize => "\u{e921}",
        Symbol::WindowMaximize => "\u{e922}",
        Symbol::WindowRestore => "\u{e923}",
        Symbol::WindowClose => "\u{e8bb}",
        Symbol::AddApp => "\u{e710}",
        Symbol::Settings => "\u{e713}",
        Symbol::DefaultApp => "\u{e8a5}",
        Symbol::Groups => "\u{e737}",
    };
    let font = gpui::font("Segoe MDL2 Assets");
    let line = crate::text::shape(window, glyph, size, font, color);
    let inset = (bounds.size.width - line.width()) / 2.0;
    let origin = bounds.origin + gpui::point(inset, px(0.0));
    let align = gpui::TextAlign::Left;
    let _ = line.paint(origin, bounds.size.height, align, None, window, cx);
}

/// Draws a symbol in the middle of `bounds`.
#[cfg(not(windows))]
pub fn paint_symbol(
    symbol: Symbol,
    size: f32,
    bounds: Bounds<Pixels>,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let (name, shape) = match symbol {
        Symbol::Menu => ("menu", "M1.5 3.5h13M1.5 8h13M1.5 12.5h13"),
        Symbol::WindowMinimize => ("minimize", "M1.5 8h13"),
        Symbol::WindowMaximize => ("maximize", "M2 2h12v12h-12z"),
        Symbol::WindowRestore => ("restore", "M2 5h9v9h-9zM5 5V2h9v9h-3"),
        Symbol::WindowClose => ("close", "M2 2l12 12M14 2l-12 12"),
        Symbol::AddApp => ("add", "M8 1.5v13M1.5 8h13"),
        Symbol::Settings => (
            "settings",
            "M6.59 2.89L6.83 1.2L9.17 1.2L9.41 2.89L10.61 3.39L11.98 2.37L13.63 4.02L12.61 5.39\
             L13.11 6.59L14.8 6.83L14.8 9.17L13.11 9.41L12.61 10.61L13.63 11.98L11.98 13.63\
             L10.61 12.61L9.41 13.11L9.17 14.8L6.83 14.8L6.59 13.11L5.39 12.61L4.02 13.63\
             L2.37 11.98L3.39 10.61L2.89 9.41L1.2 9.17L1.2 6.83L2.89 6.59L3.39 5.39L2.37 4.02\
             L4.02 2.37L5.39 3.39zM10.3 8a2.3 2.3 0 1 1-4.6 0a2.3 2.3 0 1 1 4.6 0z",
        ),
        Symbol::DefaultApp => ("app", "M3.5 1.5h6l3 3v10h-9zM9.5 1.5v3h3"),
        Symbol::Groups => ("groups", "M1.5 2.5h13v11h-13zM1.5 6h13M6.5 2.5v3.5"),
    };
    // One thickness on screen, whatever the size of the symbol.
    let stroke = 16.0 * 1.2 / size;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="{shape}" fill="none" stroke="#000" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
    );
    let square = Bounds::centered_at(bounds.center(), gpui::size(px(size), px(size)));
    // GPUI keeps the drawing under this name and its size in pixels.
    let name = format!("muxkat-{name}-{size}").into();
    let transformation = gpui::TransformationMatrix::default();
    let _ = window.paint_svg(
        square,
        name,
        Some(svg.as_bytes()),
        transformation,
        color.into(),
        cx,
    );
}
