mod sections;

use crate::{
    core::settings::{AppSettings, GroupId, SavedGroup},
    ui::{
        components::{
            BUTTON_GAP, button_width, draw_button, draw_toggle, trailing_buttons, wrap_text,
        },
        geometry::{Point, Rect, Size},
        input::{CursorKind, Hover, Key},
        layout::scroll_thumb,
        rendering::{Canvas, FontWeight, Symbol, TextAlign, TextStyle},
        theme::{Color, Palette},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Groups,
}

impl Section {
    pub const ALL: [Self; 2] = [Self::General, Self::Groups];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Groups => "Groups",
        }
    }

    fn symbol(self) -> Symbol {
        match self {
            Self::General => Symbol::Settings,
            Self::Groups => Symbol::Groups,
        }
    }

    fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Back,
    SelectSection(Section),
    SwitchGroup(GroupId),
    CreateGroup,
    DeleteGroup(GroupId),
    CycleTheme,
    ToggleShortcuts,
    CycleModifier,
    ToggleAutoRebind,
    ToggleTaskbarMerge,
}

impl Message {
    pub fn confirmation_prompt(&self) -> Option<&'static str> {
        match self {
            Self::DeleteGroup(_) => {
                Some("Delete this group and its saved apps? Open windows stay open.")
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: Message,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyOutcome {
    None,
    Redraw,
    BackToGroup,
    Action(Message),
}

#[derive(Debug, Clone)]
pub struct State {
    section: Section,
    scroll_y: f32,
    max_scroll: f32,
    hits: Vec<HitRegion>,
    hovered: Option<usize>,
}

#[must_use = "pass it to State::apply_paint_output, or clicks miss what was drawn"]
#[derive(Debug, Clone, Default)]
pub struct PaintOutput {
    hits: Vec<HitRegion>,
    max_scroll: f32,
}

impl State {
    pub fn scroll_y(&self) -> f32 {
        self.scroll_y
    }

    pub fn max_scroll(&self) -> f32 {
        self.max_scroll
    }

    pub fn hits(&self) -> &[HitRegion] {
        &self.hits
    }

    pub fn apply_paint_output(&mut self, output: PaintOutput) {
        self.hits = output.hits;
        self.max_scroll = output.max_scroll;
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll);
    }

    pub fn new(section: Section) -> Self {
        Self {
            section,
            scroll_y: 0.0,
            max_scroll: 0.0,
            hits: Vec::new(),
            hovered: None,
        }
    }

    pub fn reset_to_section(&mut self, section: Section) {
        self.section = section;
        self.scroll_y = 0.0;
        self.hovered = None;
    }

    pub fn scroll_by(&mut self, delta_y: f32) {
        self.scroll_y = (self.scroll_y + delta_y).clamp(0.0, self.max_scroll);
        // Other controls move under the pointer, and the next pointer move finds the new one.
        self.hovered = None;
    }

    pub fn handle_mouse_move(&mut self, point: Point) -> Hover {
        let idx = self.hits.iter().rposition(|hr| hr.rect.contains(point));
        let cursor = if idx.is_some() {
            CursorKind::Pointer
        } else {
            CursorKind::Default
        };
        let changed = self.hovered != idx;
        self.hovered = idx;
        Hover { cursor, changed }
    }

    pub fn hit_action(&self, point: Point) -> Option<Message> {
        self.hits
            .iter()
            .rev()
            .find(|hr| hr.rect.contains(point))
            .map(|hr| hr.action.clone())
    }

    pub fn handle_key(&mut self, key: Key) -> KeyOutcome {
        match key {
            Key::Escape => KeyOutcome::BackToGroup,
            Key::Digit(d) if (1..=9).contains(&d) => {
                if let Some(sec) = Section::from_index((d - 1) as usize) {
                    KeyOutcome::Action(Message::SelectSection(sec))
                } else {
                    KeyOutcome::None
                }
            }
            Key::Down => {
                self.scroll_by(64.0);
                KeyOutcome::Redraw
            }
            Key::Up => {
                self.scroll_by(-64.0);
                KeyOutcome::Redraw
            }
            _ => KeyOutcome::None,
        }
    }

    /// Returns whether the settings changed.
    pub fn update(&mut self, message: Message, settings: &mut AppSettings) -> bool {
        match message {
            Message::Back => return false,
            Message::SelectSection(section) => {
                self.reset_to_section(section);
                return false;
            }
            Message::SwitchGroup(id) => settings.active_group_id = id,
            Message::CreateGroup => {
                let name = settings.unused_group_name();
                settings.active_group_id = settings.add_group(name);
            }
            Message::DeleteGroup(id) => return settings.delete_group(&id),
            Message::CycleTheme => settings.theme = settings.theme.next(),
            Message::ToggleShortcuts => settings.shortcuts_enabled = !settings.shortcuts_enabled,
            Message::CycleModifier => {
                settings.shortcut_modifier = settings.shortcut_modifier.next();
            }
            Message::ToggleAutoRebind => {
                settings.auto_rebind_apps = !settings.auto_rebind_apps;
            }
            Message::ToggleTaskbarMerge => {
                settings.merge_taskbar_buttons = !settings.merge_taskbar_buttons;
            }
        }
        true
    }
}

const LINE_HEIGHT: f32 = 18.0;
const CARD_PADDING: f32 = 14.0;

struct Button<'a> {
    label: &'a str,
    primary: bool,
    action: Message,
}

fn text_style(size: f32, weight: FontWeight, color: Color) -> TextStyle {
    TextStyle::ui(size, weight, color, TextAlign::Left)
}

fn small(color: Color) -> TextStyle {
    text_style(12.0, FontWeight::Regular, color)
}

fn body(color: Color) -> TextStyle {
    text_style(13.0, FontWeight::Regular, color)
}

fn bold(color: Color) -> TextStyle {
    text_style(13.0, FontWeight::SemiBold, color)
}

/// Draws controls and records where they are, so that `State` can find them under the pointer.
struct Painter<'a> {
    canvas: &'a mut dyn Canvas,
    pal: Palette,
    hits: Vec<HitRegion>,
    hovered: Option<usize>,
}

impl Painter<'_> {
    /// Returns whether the pointer is on the control.
    fn push_hit(&mut self, rect: Rect, action: Message) -> bool {
        let index = self.hits.len();
        self.hits.push(HitRegion { rect, action });
        self.hovered == Some(index)
    }

    fn button(&mut self, rect: Rect, button: Button<'_>) {
        let hovered = self.push_hit(rect, button.action);
        draw_button(
            self.canvas,
            rect,
            button.label,
            button.primary,
            hovered,
            self.pal,
        );
    }
}

/// Stacks controls below each other in the space between `left` and `right`.
struct Column<'a, 'c> {
    painter: &'a mut Painter<'c>,
    left: f32,
    right: f32,
    y: f32,
}

impl Column<'_, '_> {
    fn space(&mut self, height: f32) {
        self.y += height;
    }

    fn button(&mut self, button: Button<'_>) {
        let width = button_width(self.painter.canvas, button.label);
        let rect = Rect::new(self.left, self.y, width, 34.0);
        self.painter.button(rect, button);
        self.y = rect.bottom() + 12.0;
    }

    fn toggle(&mut self, title: &str, description: &str, on: bool, action: Message) {
        let track = self.setting(title, description, Size::new(42.0, 22.0), action);
        draw_toggle(self.painter.canvas, track, on, self.painter.pal);
    }

    fn value(&mut self, title: &str, description: &str, value: &str, action: Message) {
        let pill = self.setting(title, description, Size::new(126.0, 28.0), action);
        draw_button(
            self.painter.canvas,
            pill,
            value,
            false,
            false,
            self.painter.pal,
        );
    }

    /// Returns where the setting's control goes.
    fn setting(&mut self, title: &str, description: &str, control: Size, action: Message) -> Rect {
        let pal = self.painter.pal;
        let text_left = self.left + CARD_PADDING;
        let text_right = self.right - control.width - CARD_PADDING * 2.0;
        let style = small(pal.muted);
        let lines = wrap_text(
            self.painter.canvas,
            description,
            style,
            text_right - text_left,
        );
        let height = 44.0 + lines.len() as f32 * LINE_HEIGHT;
        let card = Rect::from_ltrb(self.left, self.y, self.right, self.y + height);
        let hovered = self.painter.push_hit(card, action);
        let canvas = &mut *self.painter.canvas;
        let color = if hovered { pal.card_hover } else { pal.card };
        canvas.fill_rounded_rect(card, 9.0, color);
        let line = |top: f32, height: f32| {
            Rect::from_ltrb(
                text_left,
                card.top() + top,
                text_right,
                card.top() + top + height,
            )
        };
        canvas.draw_text(line(11.0, 20.0), title, bold(pal.text));
        for (i, text) in lines.iter().enumerate() {
            let top = 33.0 + i as f32 * LINE_HEIGHT;
            canvas.draw_text(line(top, LINE_HEIGHT), text, style);
        }
        self.y = card.bottom() + 8.0;
        Rect::new(
            self.right - CARD_PADDING - control.width,
            card.center_y() - control.height * 0.5,
            control.width,
            control.height,
        )
    }

    fn group(&mut self, group: &SavedGroup, current: bool, buttons: Vec<Button<'_>>) {
        let pal = self.painter.pal;
        let card = Rect::from_ltrb(self.left, self.y, self.right, self.y + 74.0);
        let color = if current { pal.active_bg } else { pal.card };
        self.painter.canvas.fill_rounded_rect(card, 10.0, color);

        let labels: Vec<_> = buttons.iter().map(|button| button.label).collect();
        let rects = trailing_buttons(
            self.painter.canvas,
            card.right() - CARD_PADDING,
            card.top() + 21.0,
            32.0,
            &labels,
        );
        for (&rect, button) in rects.iter().zip(buttons) {
            self.painter.button(rect, button);
        }

        let text_right = rects
            .first()
            .map_or(card.right() - CARD_PADDING, |r| r.left() - BUTTON_GAP * 1.5);
        let line = |top: f32| {
            Rect::from_ltrb(
                card.left() + CARD_PADDING,
                card.top() + top,
                text_right,
                card.top() + top + 22.0,
            )
        };
        let suffix = if current { "  (Current)" } else { "" };
        let apps: Vec<_> = group.apps.iter().map(|app| app.name.as_str()).collect();
        let apps = if apps.is_empty() {
            "No apps in this group yet.".to_string()
        } else {
            apps.join("  •  ")
        };
        let canvas = &mut *self.painter.canvas;
        canvas.draw_text(
            line(14.0),
            &format!("{}{suffix}", group.name),
            bold(pal.text),
        );
        canvas.draw_text(line(38.0), &apps, small(pal.muted));
        self.y = card.bottom() + 10.0;
    }
}

pub fn paint(
    canvas: &mut dyn Canvas,
    viewport_size: Size,
    state: &State,
    settings: &AppSettings,
    pal: Palette,
) -> PaintOutput {
    let w = viewport_size.width.max(1.0);
    let ht = viewport_size.height.max(1.0);
    canvas.fill_rect(Rect::from_size(viewport_size), pal.bg);

    let mut painter = Painter {
        canvas,
        pal,
        hits: Vec::new(),
        hovered: state.hovered,
    };

    let compact = w < 760.0;
    let sidebar_width = if compact { 58.0 } else { 200.0 };
    painter.button(
        Rect::from_ltrb(10.0, 10.0, sidebar_width - 10.0, 42.0),
        Button {
            label: if compact { "←" } else { "← Back   Esc" },
            primary: false,
            action: Message::Back,
        },
    );
    let mut nav_y = 50.0;
    let row_h = 42.0;
    for sec in Section::ALL {
        let row = Rect::from_ltrb(10.0, nav_y, sidebar_width - 10.0, nav_y + row_h - 3.0);
        let hovered = painter.push_hit(row, Message::SelectSection(sec));
        let active = sec == state.section;
        if active || hovered {
            painter.canvas.fill_rounded_rect(
                row,
                8.0,
                if active {
                    pal.active_bg
                } else {
                    pal.card_hover
                },
            );
        }
        let icon = if compact {
            row
        } else {
            Rect::from_ltrb(
                row.left() + 10.0,
                row.top(),
                row.left() + 34.0,
                row.bottom(),
            )
        };
        painter.canvas.draw_symbol(
            icon,
            sec.symbol(),
            15.0,
            if active { pal.accent } else { pal.muted },
        );
        if !compact {
            let rect = Rect::from_ltrb(
                row.left() + 40.0,
                row.top(),
                row.right() - 8.0,
                row.bottom(),
            );
            let style = if active { bold } else { body };
            painter.canvas.draw_text(rect, sec.label(), style(pal.text));
        }
        nav_y += row_h;
    }

    let panel = Rect::from_ltrb(sidebar_width, 10.0, w - 12.0, ht - 12.0);
    painter.canvas.fill_rounded_rect(panel, 12.0, pal.panel);

    let pad_x = if compact { 12.0 } else { 26.0 };
    let content_left = panel.left() + pad_x;
    let content_right = panel.right() - pad_x;
    let header_h = 62.0;

    painter.canvas.draw_text(
        Rect::from_ltrb(
            content_left,
            panel.top() + 14.0,
            content_right,
            panel.top() + 50.0,
        ),
        state.section.label(),
        text_style(22.0, FontWeight::SemiBold, pal.text),
    );
    let viewport = Rect::from_ltrb(
        panel.left() + 4.0,
        panel.top() + header_h,
        panel.right() - 4.0,
        panel.bottom() - 10.0,
    );

    painter.canvas.push_clip(viewport);

    let fixed_hits = painter.hits.len();
    let start_y = viewport.top() + 4.0 - state.scroll_y;
    let mut column = Column {
        painter: &mut painter,
        left: content_left,
        right: content_right,
        y: start_y,
    };
    match state.section {
        Section::General => sections::draw_general(&mut column, settings),
        Section::Groups => sections::draw_groups(&mut column, settings),
    }
    let content_height = (column.y - start_y).max(0.0);

    // Clip hit rectangles for scrolled content so offscreen controls cannot overlap the header.
    for hit in &mut painter.hits[fixed_hits..] {
        hit.rect = hit.rect.intersect(viewport);
    }
    painter.canvas.pop_clip();

    let vp_height = viewport.height.max(1.0);
    let max_scroll = (content_height - vp_height + 20.0).max(0.0);

    if max_scroll > 0.0 {
        let track = Rect::new(panel.right() - 8.0, viewport.top(), 4.0, vp_height);
        let thumb = scroll_thumb(track, state.scroll_y, max_scroll);
        painter.canvas.fill_rounded_rect(thumb, 2.0, pal.muted);
    }

    PaintOutput {
        hits: painter.hits,
        max_scroll,
    }
}
