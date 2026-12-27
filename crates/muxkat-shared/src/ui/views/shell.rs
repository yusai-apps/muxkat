use crate::{
    core::{
        app::App,
        group::{self, Message},
        window_name::window_labels,
    },
    ui::{
        geometry::{Point, Size},
        layout::{ShellLayout, WindowControls},
        rendering::IconId,
    },
};

pub mod look;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Tab(usize),
    AddApp,
    Group(usize),
    CloseGroup(usize),
    NewGroup,
    Settings,
    ToggleSidebar,
    Minimize,
    Maximize,
    Close,
}

impl Nav {
    /// What the control asks of its group, or `None` for one that acts on the frame or its groups.
    pub fn message<W>(self, group: &group::Group<W>) -> Option<Message> {
        match self {
            Self::ToggleSidebar => Some(Message::ToggleSidebar),
            Self::Settings => Some(Message::OpenSettings),
            Self::AddApp => Some(Message::OpenAppPicker),
            Self::Tab(i) => Some(Message::SelectTab(group.tab_id_at(i)?)),
            Self::Group(_)
            | Self::CloseGroup(_)
            | Self::NewGroup
            | Self::Minimize
            | Self::Maximize
            | Self::Close => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChromeHit {
    TopLeft,
    TopRight,
    Top,
    Caption,
    Client,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Group,
    Picker { tab: Option<usize> },
    Settings,
}

#[derive(Debug, Clone)]
pub struct TabView {
    pub name: String,
    /// The smaller line under the name.
    pub detail: Option<String>,
    pub icon: Option<IconId>,
    /// Selecting a tab that is not open launches its app.
    pub is_open: bool,
    pub shortcut: Option<String>,
}

/// What only the platform knows about the apps and windows behind the tabs.
pub trait Windows<W> {
    fn icon(&mut self, app: &App) -> Option<IconId>;
    fn title(&mut self, window: &W) -> String;
    /// Whether an app without a window in the group has one outside it.
    fn is_open(&mut self, app: &App) -> bool;
}

fn sidebar_tabs<W>(group: &group::Group<W>, windows: &mut impl Windows<W>) -> Vec<TabView> {
    let tabs = group.tabs();
    let shows_names = !group.compact_sidebar();
    let modifier = group.shortcut_modifier().symbols();
    tabs.iter()
        .enumerate()
        .map(|(i, tab)| {
            let app = tab.app();
            let same_app = |t: &&group::Tab<W>| t.app().identity.matches(&app.identity);
            let title = tab
                .window()
                .filter(|_| shows_names)
                .map(|window| windows.title(window));
            let several = tabs.iter().filter(same_app).count() > 1;
            let (name, detail) = window_labels(&app.name, title.as_deref(), several);
            TabView {
                name: name.to_string(),
                detail: detail.map(str::to_string),
                icon: windows.icon(app),
                is_open: tab.is_attached() || windows.is_open(app),
                shortcut: group
                    .has_shortcut(i)
                    .then(|| format!("{modifier}{}", i + 1)),
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct View {
    pub compact_sidebar: bool,
    pub maximized: bool,
    pub screen: Screen,
    pub active_tab: Option<usize>,
    pub pending_tab: Option<usize>,
    pub has_selected_window: bool,
    pub tabs: Vec<TabView>,
    pub controls: WindowControls,
}

/// Where a tab is in the sidebar, which lists closed apps after the open ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub position: usize,
    pub is_closed: bool,
}

/// What a group shows where its selected app would be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmptyMessage {
    pub title: String,
    pub hint: &'static str,
}

impl View {
    pub fn empty_message(&self) -> Option<EmptyMessage> {
        if self.screen != Screen::Group || self.has_selected_window {
            return None;
        }
        let pending = self.pending_tab.and_then(|i| self.tabs.get(i));
        let (title, hint) = match pending {
            Some(tab) => (
                format!("Opening {}\u{2026}", tab.name),
                "Waiting for a window. Press Esc to cancel.",
            ),
            None if self.tabs.is_empty() => (
                "Add your first app".into(),
                "Choose + Add an app to get started, or open Settings below.",
            ),
            None => (
                "Your group".into(),
                "Select an app to open it. Drag to reorder, or right-click to detach or remove.",
            ),
        };
        Some(EmptyMessage { title, hint })
    }

    /// The sidebar row that is highlighted, either a tab or "Add an app".
    pub fn active_row(&self) -> Option<Nav> {
        match self.screen {
            Screen::Picker { tab } => Some(tab.map_or(Nav::AddApp, Nav::Tab)),
            Screen::Settings => None,
            Screen::Group => self.pending_tab.or(self.active_tab).map(Nav::Tab),
        }
    }

    pub fn slot(&self, index: usize) -> Option<Slot> {
        let is_open = self.tabs.get(index)?.is_open;
        let alike = |tabs: &[TabView]| tabs.iter().filter(|t| t.is_open == is_open).count();
        let before = alike(&self.tabs[..index]);
        Some(Slot {
            position: if is_open {
                before
            } else {
                self.tabs.len() - alike(&self.tabs) + before
            },
            is_closed: !is_open,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FrameContext {
    pub screen: Screen,
    pub maximized: bool,
    pub has_selected_window: bool,
    pub controls: WindowControls,
}

pub fn view<W>(
    group: &group::Group<W>,
    frame: FrameContext,
    windows: &mut impl Windows<W>,
) -> View {
    let tabs = sidebar_tabs(group, windows);
    View {
        compact_sidebar: group.compact_sidebar(),
        maximized: frame.maximized,
        screen: frame.screen,
        active_tab: group.active_index(),
        pending_tab: group.pending_index(),
        has_selected_window: frame.has_selected_window,
        tabs,
        controls: frame.controls,
    }
}

/// What is under a point of the title bar or the top edge. The system resizes and moves the frame
/// with them.
pub fn hit_chrome(
    layout: &ShellLayout,
    viewport: Size,
    is_maximized: bool,
    point: Point,
) -> ChromeHit {
    if !is_maximized {
        let border = 5.0;
        if point.y < border {
            return if point.x < border {
                ChromeHit::TopLeft
            } else if point.x >= viewport.width - border {
                ChromeHit::TopRight
            } else {
                ChromeHit::Top
            };
        }
    }
    let title_bar = &layout.title_bar;
    if title_bar.bounds.contains(point) && !title_bar.is_button(point) {
        ChromeHit::Caption
    } else {
        ChromeHit::Client
    }
}
