use super::win32::{until_nul, wide};
use muxkat_shared::core::app::{App, Identity};
use std::{
    path::Path,
    ptr::{null, null_mut},
    sync::Arc,
};
use windows::{
    Win32::{
        Storage::EnhancedStorage::{
            PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath,
        },
        UI::Shell::*,
    },
    core::{Interface, PWSTR},
};
use windows_sys::{
    Win32::{
        Foundation::HWND,
        Storage::FileSystem::*,
        System::Com::*,
        UI::{Shell as shell, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::w,
};

pub struct Apartment;

impl Apartment {
    pub fn enter() -> Result<Self, String> {
        let status = unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) };
        if status < 0 {
            return Err(format!("Shell initialization failed (0x{status:08X})"));
        }
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub fn app_destination(app: &App) -> String {
    if let Some(id) = &app.identity.id {
        format!(r"shell:AppsFolder\{id}")
    } else {
        app.identity.path.clone().unwrap_or_default()
    }
}

/// Shell objects must stay in the apartment that enumerated them, so the scan needs its own.
pub fn run_scan(scan: impl FnOnce()) -> Result<(), String> {
    let _apartment = Apartment::enter()?;
    scan();
    Ok(())
}

pub fn app_at(path: &str) -> Option<Arc<App>> {
    Some(app_from_executable(path.into()))
}

pub fn app_from_executable(path: String) -> Arc<App> {
    let resolved = product(&wide(&path));
    App::from_path(path, resolved)
}

pub fn launch_app(app: &App, h: HWND) -> Result<(), String> {
    let result = unsafe {
        shell::ShellExecuteW(
            h,
            null(),
            wide(&app_destination(app)).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        return Err(format!(
            "Windows could not open {} (Shell error {result}).",
            app.name
        ));
    }
    Ok(())
}

fn owned(s: PWSTR) -> String {
    unsafe {
        let text = String::from_utf16_lossy(s.as_wide());
        CoTaskMemFree(s.0.cast());
        text
    }
}

const FILE_EXPLORER: &str = "Microsoft.Windows.Explorer";

struct Shortcut {
    app: Arc<App>,
    has_arguments: bool,
}

fn in_matching_order(mut shortcuts: Vec<Shortcut>) -> Vec<Arc<App>> {
    // Several shortcuts can start one program, and arguments make it open something specific.
    shortcuts.sort_by_cached_key(|s| (s.has_arguments, s.app.name.to_lowercase()));
    shortcuts.into_iter().map(|s| s.app).collect()
}

pub fn installed() -> Result<Vec<Arc<App>>, String> {
    start_menu_apps().map_err(|e| e.to_string())
}

fn start_menu_apps() -> windows::core::Result<Vec<Arc<App>>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut shortcuts = Vec::new();
        loop {
            let mut next = [None];
            items.Next(&mut next, None)?;
            let [Some(item)] = next else { break };
            let item: IShellItem2 = item.cast()?;
            let Ok(name) = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(owned) else {
                continue;
            };
            let id = item
                .GetString(&PKEY_AppUserModel_ID)
                .map(owned)
                .ok()
                .filter(|s| !s.is_empty());
            let path = if id.as_deref() == Some(FILE_EXPLORER) {
                // Its shortcut names a shell folder, which can't be matched to its windows.
                Some(file_explorer_path()?)
            } else {
                item.GetString(&PKEY_Link_TargetParsingPath)
                    .map(owned)
                    .ok()
                    .filter(|p| Path::new(p).is_absolute())
            };
            if id.is_some() || path.is_some() {
                shortcuts.push(Shortcut {
                    app: App::new(name, Identity { id, path }),
                    has_arguments: item
                        .GetString(&PKEY_Link_Arguments)
                        .map(owned)
                        .is_ok_and(|arguments| !arguments.trim().is_empty()),
                });
            }
        }
        Ok(in_matching_order(shortcuts))
    }
}

fn file_explorer_path() -> windows::core::Result<String> {
    let folder = unsafe { SHGetKnownFolderPath(&FOLDERID_Windows, KF_FLAG_DEFAULT, None)? };
    Ok(format!(r"{}\explorer.exe", owned(folder)))
}

fn product(path: &[u16]) -> Option<String> {
    unsafe {
        let len = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if len == 0 {
            return None;
        }
        let mut data = vec![0u32; (len as usize).div_ceil(4)];
        if GetFileVersionInfoW(path.as_ptr(), 0, len, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut ptr = null_mut();
        let mut size = 0;
        if VerQueryValueW(
            data.as_ptr().cast(),
            w!("\\VarFileInfo\\Translation"),
            &mut ptr,
            &mut size,
        ) == 0
            || size < 4
        {
            return None;
        }
        let lang = ptr.cast::<u16>();
        let base = format!("\\StringFileInfo\\{:04x}{:04x}", *lang, *lang.add(1));
        ["ProductName", "FileDescription"]
            .into_iter()
            .filter_map(|field| {
                let key = wide(&format!("{base}\\{field}"));
                if VerQueryValueW(data.as_ptr().cast(), key.as_ptr(), &mut ptr, &mut size) == 0
                    || size == 0
                {
                    return None;
                }
                // Some files store a wrong length, which reaches into the fields that follow.
                let text = ptr.cast::<u16>();
                let end = data.as_ptr_range().end.cast::<u16>();
                let available = end.offset_from(text) as usize;
                let length = available.min(size as usize);
                let name = until_nul(std::slice::from_raw_parts(text, length));
                (!name.trim().is_empty()).then_some(name)
            })
            .min_by_key(|name| name.chars().count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::icons::IconCache;

    #[test]
    fn shell_lists_launchable_apps_with_icons() {
        let _com = Apartment::enter().unwrap();
        let apps = installed().unwrap();
        let cache = IconCache::default();
        assert!(apps.iter().any(|a| cache.load_icon(a).is_some()));
    }

    fn app_of_window<'a>(apps: &'a [Arc<App>], path: &str) -> Option<&'a Arc<App>> {
        let window = App::from_path(path.into(), None).identity.clone();
        apps.iter().find(|app| app.identity.matches(&window))
    }

    #[test]
    fn file_explorer_windows_belong_to_the_file_explorer_entry() {
        let _com = Apartment::enter().unwrap();
        let apps = installed().unwrap();
        let path = format!(r"{}\explorer.exe", std::env::var("windir").unwrap());
        let explorer = app_of_window(&apps, &path).unwrap();
        assert_eq!(explorer.identity.id.as_deref(), Some(FILE_EXPLORER));
    }

    #[test]
    fn windows_belong_to_the_shortcut_that_only_starts_the_program() {
        let shortcut = |name: &str, has_arguments| Shortcut {
            app: App::from_path(r"C:\cmd.exe".into(), Some(name.into())),
            has_arguments,
        };
        let apps = in_matching_order(vec![
            shortcut("Build tools prompt", true),
            shortcut("Command Prompt", false),
        ]);
        let prompt = app_of_window(&apps, r"C:\cmd.exe").unwrap();
        assert_eq!(prompt.name, "Command Prompt");
    }
}
