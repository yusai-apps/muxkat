use super::{Group, Message, TabId, TabMenuAction};
use crate::core::menu::MenuItem;

pub type TabMenuItem = MenuItem<'static, TabMenuAction>;

impl<W> Group<W> {
    pub fn tab_menu(&self, id: TabId) -> Vec<TabMenuItem> {
        let Some((index, tab)) = self.tab_index(id).zip(self.tab(id)) else {
            return Vec::new();
        };
        let item = |action, label, enabled, starts_group| MenuItem {
            action,
            label,
            enabled,
            starts_group,
        };
        vec![
            item(
                TabMenuAction::Detach,
                "Detach window",
                tab.is_attached(),
                false,
            ),
            item(TabMenuAction::MoveUp, "Move tab up", index > 0, true),
            item(
                TabMenuAction::MoveDown,
                "Move tab down",
                index + 1 < self.tabs().len(),
                false,
            ),
            item(TabMenuAction::Remove, "Remove from group", true, true),
        ]
    }

    pub fn tab_menu_message(&self, id: TabId, action: TabMenuAction) -> Option<Message> {
        let index = self.tab_index(id)?;
        Some(match action {
            TabMenuAction::Detach => Message::DetachTab(id),
            TabMenuAction::MoveUp => Message::MoveTab {
                id,
                position: index.checked_sub(1)?,
            },
            TabMenuAction::MoveDown => Message::MoveTab {
                id,
                position: index + 1,
            },
            TabMenuAction::Remove => Message::RemoveTab(id),
        })
    }
}
