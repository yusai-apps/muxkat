use super::{Desktop, DropTarget, ScreenPoint, WindowManager};
use crate::core::menu::MenuItem;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupMenuAction {
    Rename,
    MoveToNewWindow,
    Close,
}

pub type GroupMenuItem = MenuItem<'static, GroupMenuAction>;

impl<D: Desktop> WindowManager<D> {
    pub fn group_menu(&self, handle: D::Handle) -> [GroupMenuItem; 3] {
        let can_move = self.frame(handle).is_some_and(|f| f.groups.len() > 1);
        let item = |action, label, enabled, starts_group| MenuItem {
            action,
            label,
            enabled,
            starts_group,
        };
        [
            item(GroupMenuAction::Rename, "Rename", true, false),
            item(
                GroupMenuAction::MoveToNewWindow,
                "Move to new window",
                can_move,
                false,
            ),
            item(
                GroupMenuAction::Close,
                "Close group",
                self.can_close_group(),
                true,
            ),
        ]
    }

    pub fn choose_from_group_menu(
        &mut self,
        handle: D::Handle,
        index: usize,
        action: GroupMenuAction,
        pointer: ScreenPoint,
    ) -> Result<(), String> {
        match action {
            GroupMenuAction::Rename => {
                self.start_rename(handle, index);
                Ok(())
            }
            GroupMenuAction::MoveToNewWindow => {
                self.drop_group(handle, index, DropTarget::Desktop(pointer))
            }
            GroupMenuAction::Close => self.close_group(handle, index),
        }
    }
}
