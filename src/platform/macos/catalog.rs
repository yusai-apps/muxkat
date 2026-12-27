//! Installed applications and the open windows that can join a group.
use super::{
    ax,
    managed_window::{self, Window},
};
use muxkat_shared::core::app::{App, Identity};
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSBundle, NSFileManager, NSString, NSURL};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// Frees what the Cocoa calls of the scan leave behind, which only the main thread does by itself.
pub fn run_scan(scan: impl FnOnce()) -> Result<(), String> {
    autoreleasepool(|_| scan());
    Ok(())
}

pub fn app_at(path: &str) -> Option<Arc<App>> {
    let bundle = NSBundle::bundleWithPath(&NSString::from_str(path))?;
    Some(App::new(
        NSFileManager::defaultManager()
            .displayNameAtPath(&NSString::from_str(path))
            .to_string()
            .trim_end_matches(".app")
            .to_string(),
        Identity {
            id: Some(bundle.bundleIdentifier()?.to_string()),
            path: Some(path.into()),
        },
    ))
}

pub fn location(app: &App) -> Option<String> {
    if let Some(path) = &app.identity.path
        && Path::new(path).exists()
    {
        return Some(path.clone());
    }
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(app.identity.id.as_ref()?))?
        .path()
        .map(|p| p.to_string())
}

pub fn launch(app: &App) -> Result<(), String> {
    let path = location(app).ok_or_else(|| format!("{} is no longer installed.", app.name))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path));
    NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(
        &url,
        &NSWorkspaceOpenConfiguration::configuration(),
        None,
    );
    Ok(())
}

pub fn installed() -> Result<Vec<Arc<App>>, String> {
    let mut folders: Vec<PathBuf> = [
        "/Applications",
        "/Applications/Utilities",
        "/System/Applications",
        "/System/Applications/Utilities",
    ]
    .map(PathBuf::from)
    .into();
    folders.extend(std::env::home_dir().map(|home| home.join("Applications")));
    let mut apps: Vec<_> = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "app"))
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
        })
        .filter_map(|path| app_at(&path.to_string_lossy()))
        .collect();
    let own = NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|id| id.to_string());
    apps.retain(|app| app.identity.id != own);
    apps.sort_by_key(|app| app.name.to_lowercase());
    Ok(apps)
}

fn identity(app: &NSRunningApplication) -> Identity {
    Identity {
        id: app.bundleIdentifier().map(|id| id.to_string()),
        path: app
            .bundleURL()
            .and_then(|url| url.path())
            .map(|p| p.to_string()),
    }
}

pub fn identity_of(pid: i32) -> Option<Identity> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid).map(|app| identity(&app))
}

/// The windows of the apps that `wanted` accepts, without the ones that are in a group.
pub fn ungrouped(wanted: impl Fn(&Identity) -> bool) -> Vec<(Window, Identity)> {
    let mut found = Vec::new();
    for app in ax::running_apps() {
        let id = identity(&app);
        if wanted(&id) {
            let pid = app.processIdentifier();
            let windows = ax::windows(pid).into_iter();
            let free = windows.filter(|element| !managed_window::is_managed(element));
            found.extend(free.map(|element| (Window { pid, element }, id.clone())));
        }
    }
    found
}
