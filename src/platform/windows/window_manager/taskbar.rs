use crate::app::{Session, WindowManager};
use muxkat_shared::core::branding;
use windows::{
    Win32::{
        Foundation::{HWND as ShellHwnd, PROPERTYKEY},
        Storage::EnhancedStorage::{
            PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand,
            PKEY_AppUserModel_RelaunchDisplayNameResource, PKEY_AppUserModel_RelaunchIconResource,
        },
        System::Com::StructuredStorage::PROPVARIANT,
        UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
    },
    core::{GUID, Result},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    Storage::Packaging::Appx::{
        APPLICATION_USER_MODEL_ID_MAX_LENGTH, GetCurrentApplicationUserModelId,
    },
    UI::WindowsAndMessaging::{EnumWindows, IsWindow},
};

pub(super) struct Label {
    pub(super) key: PROPERTYKEY,
    // Records live on the window itself, so they survive a Muxkat crash and vanish with the window.
    pub(super) original: PROPERTYKEY,
    pub(super) applied: PROPERTYKEY,
}

const fn label(key: PROPERTYKEY, record: u32) -> Label {
    const RECORDS: GUID = GUID::from_u128(0x6c1a3b52_7c0e_4c64_9d0b_5a8e2f4b7d11);
    Label {
        key,
        original: PROPERTYKEY {
            fmtid: RECORDS,
            pid: record,
        },
        applied: PROPERTYKEY {
            fmtid: RECORDS,
            pid: record + 1,
        },
    }
}

// Without the relaunch labels, hiding Muxkat leaves the shared button with another app's icon,
// and pinning that button pins the other app. Explorer reads them when the ID changes, so the ID is last.
pub(super) const LABELS: [Label; 4] = [
    label(PKEY_AppUserModel_RelaunchCommand, 2),
    label(PKEY_AppUserModel_RelaunchDisplayNameResource, 4),
    label(PKEY_AppUserModel_RelaunchIconResource, 6),
    label(PKEY_AppUserModel_ID, 8),
];

fn package_app_id() -> Option<String> {
    let mut id = [0; APPLICATION_USER_MODEL_ID_MAX_LENGTH as usize + 1];
    let mut len = id.len() as u32;
    let found = unsafe { GetCurrentApplicationUserModelId(&mut len, id.as_mut_ptr()) } == 0;
    found.then(|| String::from_utf16_lossy(&id[..len as usize - 1]))
}

/// The ID has to match the one Windows gives a pinned Muxkat button.
pub(super) fn group_labels(exe: &str, package_app_id: Option<&str>) -> [String; 4] {
    let (relaunch, id) = match package_app_id {
        // Running a Store app by its path starts it without its package, and so without its settings.
        Some(id) => (format!(r"explorer.exe shell:AppsFolder\{id}"), id),
        // Without a package Windows falls back to the executable path as the ID.
        None => (format!("\"{exe}\""), exe),
    };
    [
        relaunch,
        branding::APP_NAME.into(),
        format!("{exe},-1"),
        id.into(),
    ]
}

fn group() -> Result<[PROPVARIANT; 4]> {
    let exe = std::env::current_exe()?;
    let labels = group_labels(&exe.to_string_lossy(), package_app_id().as_deref());
    Ok(labels.map(|label| label.as_str().into()))
}

pub(super) fn store(window: HWND) -> Result<IPropertyStore> {
    unsafe { SHGetPropertyStoreForWindow(ShellHwnd(window)) }
}

pub fn merge(window: HWND) -> Result<()> {
    separate(window)?;
    let store = store(window)?;
    for (label, value) in LABELS.iter().zip(group()?) {
        unsafe {
            store.SetValue(&label.original, &store.GetValue(&label.key)?)?;
            store.SetValue(&label.applied, &value)?;
            store.SetValue(&label.key, &value)?;
        }
    }
    Ok(())
}

pub fn separate(window: HWND) -> Result<()> {
    let store = store(window)?;
    for label in &LABELS {
        unsafe {
            let applied = store.GetValue(&label.applied)?;
            if applied.is_empty() {
                continue;
            }
            // An app that has since set its own label keeps it.
            if store.GetValue(&label.key)? == applied {
                store.SetValue(&label.key, &store.GetValue(&label.original)?)?;
            }
            store.SetValue(&label.original, &PROPVARIANT::default())?;
            store.SetValue(&label.applied, &PROPVARIANT::default())?;
        }
    }
    Ok(())
}

pub(super) fn members(manager: &WindowManager) -> Vec<HWND> {
    if !manager.settings().is_some_and(|s| s.merge_taskbar_buttons) {
        return Vec::new();
    }
    let apps = manager
        .sessions()
        .flat_map(Session::windows)
        .map(|t| t.handle);
    manager.handles().chain(apps).collect()
}

/// Merges the taskbar buttons of the apps in groups, if the user wants that.
pub fn update_taskbar(
    previous: &WindowManager,
    current: &WindowManager,
) -> std::result::Result<(), String> {
    sync(&members(previous), &members(current))
}

pub(super) fn sync(before: &[HWND], after: &[HWND]) -> std::result::Result<(), String> {
    let mut outcome = Ok(());
    let mut apply = |windows: &[HWND], unchanged: &[HWND], change: fn(HWND) -> Result<()>| {
        for &window in windows.iter().filter(|window| !unchanged.contains(window)) {
            // Closing a window takes its labels with it.
            if let Err(error) = change(window)
                && unsafe { IsWindow(window) } != 0
            {
                outcome = Err(format!("Could not update a taskbar button. {error}"));
            }
        }
    };
    apply(before, after, separate);
    apply(after, before, merge);
    outcome
}

pub fn separate_leftovers() {
    unsafe extern "system" fn visit(window: HWND, _: LPARAM) -> i32 {
        // Windows that refuse access here also refused to be merged.
        let _ = separate(window);
        1
    }
    unsafe {
        EnumWindows(Some(visit), 0);
    }
}
