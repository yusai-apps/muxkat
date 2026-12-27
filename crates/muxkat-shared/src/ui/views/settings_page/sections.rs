use super::{Button, Column, Message};
use crate::core::settings::AppSettings;

pub(super) fn draw_general(column: &mut Column<'_, '_>, settings: &AppSettings) {
    column.value(
        "Theme",
        "Follow the system theme, or always use dark or light.",
        settings.theme.label(),
        Message::CycleTheme,
    );
    column.toggle(
        "Global keyboard shortcuts",
        "Switch between the first nine apps of the group you used last, from anywhere.",
        settings.shortcuts_enabled,
        Message::ToggleShortcuts,
    );
    column.value(
        "Shortcut modifier",
        "Modifier keys used with 1 through 9 to switch apps.",
        settings.shortcut_modifier.label(),
        Message::CycleModifier,
    );
}

pub(super) fn draw_groups(column: &mut Column<'_, '_>, settings: &AppSettings) {
    column.button(Button {
        label: "+ New group",
        primary: true,
        action: Message::CreateGroup,
    });
    column.toggle(
        "Bring apps into their group when they open",
        "Put a group's app back in its tab when you open it another way, such as from a notification.",
        settings.auto_rebind_apps,
        Message::ToggleAutoRebind,
    );
    if cfg!(windows) {
        column.toggle(
            "Merge taskbar buttons",
            "Show grouped apps under one Muxkat button on the taskbar. They stay separate in Alt+Tab.",
            settings.merge_taskbar_buttons,
            Message::ToggleTaskbarMerge,
        );
    }
    column.space(6.0);

    for group in &settings.groups {
        let current = group.id == settings.active_group_id;
        let mut buttons = Vec::new();
        if !current {
            buttons.push(Button {
                label: "Open",
                primary: true,
                action: Message::SwitchGroup(group.id.clone()),
            });
        }
        if settings.groups.len() > 1 {
            buttons.push(Button {
                label: "Delete",
                primary: false,
                action: Message::DeleteGroup(group.id.clone()),
            });
        }
        column.group(group, current, buttons);
    }
}
