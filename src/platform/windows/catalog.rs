use super::win32::{until_nul, wide};
use muxkat_shared::core::app::{App, Identity};
use std::{
    path::Path,
    ptr::{null, null_mut},
    sync::Arc,
};
use windows::{
    Win32::{
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath},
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

pub fn installed() -> Result<Vec<Arc<App>>, String> {
    start_menu_apps().map_err(|e| e.to_string())
}

fn start_menu_apps() -> windows::core::Result<Vec<Arc<App>>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut apps = Vec::new();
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
            let path = item
                .GetString(&PKEY_Link_TargetParsingPath)
                .map(owned)
                .ok()
                .filter(|p| Path::new(p).is_absolute());
            if id.is_some() || path.is_some() {
                apps.push(App::new(name, Identity { id, path }));
            }
        }
        apps.sort_by_cached_key(|a| a.name.to_lowercase());
        Ok(apps)
    }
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
}
