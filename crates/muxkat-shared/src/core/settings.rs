use crate::core::{app::App, branding};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const CURRENT_SETTINGS_VERSION: u32 = 2;

const FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GroupId(String);

impl GroupId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

impl Default for GroupId {
    fn default() -> Self {
        Self("default".to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Dark,
            Self::Dark => Self::Light,
            Self::Light => Self::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutModifier {
    #[default]
    Alt,
    CtrlAlt,
    CtrlShift,
}

impl ShortcutModifier {
    pub fn next(self) -> Self {
        match self {
            Self::Alt => Self::CtrlAlt,
            Self::CtrlAlt => Self::CtrlShift,
            Self::CtrlShift => Self::Alt,
        }
    }

    pub fn label(self) -> &'static str {
        let is_mac = cfg!(target_os = "macos");
        match self {
            Self::Alt if is_mac => "Option",
            Self::CtrlAlt if is_mac => "Control + Option",
            Self::CtrlShift if is_mac => "Control + Shift",
            Self::Alt => "Alt",
            Self::CtrlAlt => "Ctrl + Alt",
            Self::CtrlShift => "Ctrl + Shift",
        }
    }

    /// The keys as macOS writes them in front of a digit. Windows has no signs for them.
    pub fn symbols(self) -> &'static str {
        match self {
            _ if !cfg!(target_os = "macos") => "",
            Self::Alt => "⌥",
            Self::CtrlAlt => "⌃⌥",
            Self::CtrlShift => "⌃⇧",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedGroup {
    pub id: GroupId,
    pub name: String,
    pub apps: Vec<App>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameBounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedFrame {
    pub groups: Vec<GroupId>,
    pub current: usize,
    #[serde(default)]
    pub bounds: Option<FrameBounds>,
}

/// The aliases are the names that files from version 0.4.0 and earlier use. Without them those
/// groups would be lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default = "default_true")]
    pub shortcuts_enabled: bool,
    #[serde(default)]
    pub shortcut_modifier: ShortcutModifier,
    #[serde(default)]
    pub compact_sidebar: bool,
    #[serde(alias = "auto_rebind_workspace_apps", default = "default_true")]
    pub auto_rebind_apps: bool,
    #[serde(default)]
    pub merge_taskbar_buttons: bool,
    #[serde(alias = "active_workspace_id", default)]
    pub active_group_id: GroupId,
    #[serde(alias = "workspaces", default)]
    pub groups: Vec<SavedGroup>,
    #[serde(alias = "windows", default)]
    pub frames: Vec<SavedFrame>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            version: CURRENT_SETTINGS_VERSION,
            theme: ThemeMode::System,
            shortcuts_enabled: true,
            shortcut_modifier: ShortcutModifier::Alt,
            compact_sidebar: false,
            auto_rebind_apps: true,
            merge_taskbar_buttons: false,
            active_group_id: GroupId::default(),
            groups: vec![SavedGroup {
                id: GroupId::default(),
                name: "Default".to_string(),
                apps: Vec::new(),
            }],
            frames: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Store {
    backend: StoreBackend,
}

#[derive(Debug, Clone)]
enum StoreBackend {
    Directory(PathBuf),
    Memory,
    #[cfg(test)]
    Failing(String),
}

impl Store {
    /// The app's folder in the user's app data, or the one that `MUXKAT_DATA_DIR` names.
    pub fn in_app_data(app_data: &Path) -> Self {
        let dir = std::env::var_os("MUXKAT_DATA_DIR").map(PathBuf::from);
        Self::in_dir(dir.unwrap_or_else(|| app_data.join(branding::APP_NAME)))
    }

    pub fn in_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            backend: StoreBackend::Directory(dir.into()),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            backend: StoreBackend::Memory,
        }
    }

    #[cfg(test)]
    pub fn failing(reason: impl Into<String>) -> Self {
        Self {
            backend: StoreBackend::Failing(reason.into()),
        }
    }

    pub fn load(&self) -> io::Result<AppSettings> {
        match &self.backend {
            StoreBackend::Directory(dir) => AppSettings::load_from_dir(dir),
            StoreBackend::Memory => Ok(AppSettings::default()),
            #[cfg(test)]
            StoreBackend::Failing(reason) => Err(io::Error::other(reason.clone())),
        }
    }

    pub fn save(&self, settings: &AppSettings) -> io::Result<()> {
        match &self.backend {
            StoreBackend::Directory(dir) => settings.save_to_dir(dir),
            StoreBackend::Memory => Ok(()),
            #[cfg(test)]
            StoreBackend::Failing(reason) => Err(io::Error::other(reason.clone())),
        }
    }
}

impl AppSettings {
    fn load_from_dir(dir: &Path) -> io::Result<Self> {
        let path = dir.join(FILE_NAME);
        let named = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            // Any other failure must not look like a first run, which would replace the saved groups.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(named(e)),
        };
        let mut settings: Self = serde_json::from_slice(&bytes).map_err(|e| named(e.into()))?;
        if settings.version > CURRENT_SETTINGS_VERSION {
            // Saving would drop what this version doesn't know.
            return Err(named(io::Error::other(
                "A newer version of Muxkat saved this file. Update Muxkat to use it.",
            )));
        }
        settings.repair();
        Ok(settings)
    }

    fn repair(&mut self) {
        if self.groups.is_empty() {
            self.groups = Self::default().groups;
        }
        if self.group(&self.active_group_id).is_none() {
            self.active_group_id = self.groups[0].id.clone();
        }
        self.version = CURRENT_SETTINGS_VERSION;
    }

    fn save_to_dir(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let unfinished = dir.join(format!("settings.tmp.{}", std::process::id()));
        let saved = self
            .write_to(&unfinished)
            .and_then(|()| fs::rename(&unfinished, dir.join(FILE_NAME)));
        if saved.is_err() {
            // The first error is the one to report, and the file may not even exist.
            let _ = fs::remove_file(&unfinished);
        }
        saved
    }

    fn write_to(&self, path: &Path) -> io::Result<()> {
        let mut file = fs::File::create(path)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        // The rename can reach the disk before the content, so a power cut would leave an empty file.
        file.sync_all()
    }

    pub fn active_group(&self) -> &SavedGroup {
        self.groups
            .iter()
            .find(|group| group.id == self.active_group_id)
            .unwrap_or(&self.groups[0])
    }

    pub fn group(&self, id: &GroupId) -> Option<&SavedGroup> {
        self.groups.iter().find(|group| &group.id == id)
    }

    pub fn group_mut(&mut self, id: &GroupId) -> Option<&mut SavedGroup> {
        self.groups.iter_mut().find(|group| &group.id == id)
    }

    /// The frames to open at launch. Without saved ones, one frame shows every group.
    pub fn frames_to_open(&self) -> Vec<SavedFrame> {
        let mut seen = Vec::new();
        let frames: Vec<_> = self
            .frames
            .iter()
            .filter_map(|frame| {
                let current = frame.groups.get(frame.current);
                let groups: Vec<_> = frame
                    .groups
                    .iter()
                    .filter(|id| {
                        let show = self.group(id).is_some() && !seen.contains(*id);
                        if show {
                            seen.push((*id).clone());
                        }
                        show
                    })
                    .cloned()
                    .collect();
                let current = groups.iter().position(|id| Some(id) == current);
                (!groups.is_empty()).then(|| SavedFrame {
                    groups,
                    current: current.unwrap_or(0),
                    bounds: frame.bounds,
                })
            })
            .collect();
        if !frames.is_empty() {
            return frames;
        }
        let groups: Vec<_> = self.groups.iter().map(|group| group.id.clone()).collect();
        let current = groups.iter().position(|id| *id == self.active_group_id);
        vec![SavedFrame {
            groups,
            current: current.unwrap_or(0),
            bounds: None,
        }]
    }

    pub fn unused_group_name(&self) -> String {
        (self.groups.len() + 1..)
            .map(|n| format!("Group {n}"))
            .find(|name| self.groups.iter().all(|group| group.name != *name))
            .unwrap_or_default()
    }

    pub fn add_group(&mut self, name: String) -> GroupId {
        let base_id: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect::<String>()
            .to_lowercase();
        let base_id = if base_id.is_empty() {
            "group".to_string()
        } else {
            base_id
        };
        let mut id = GroupId::new(base_id.clone());
        let mut suffix = 2usize;
        while self.groups.iter().any(|group| group.id == id) {
            id = GroupId::new(format!("{base_id}-{suffix}"));
            suffix += 1;
        }
        self.groups.push(SavedGroup {
            id: id.clone(),
            name,
            apps: Vec::new(),
        });
        id
    }

    pub fn delete_group(&mut self, id: &GroupId) -> bool {
        if self.groups.len() <= 1 {
            return false;
        }
        let Some(pos) = self.groups.iter().position(|group| &group.id == id) else {
            return false;
        };
        self.groups.remove(pos);
        if &self.active_group_id == id {
            self.active_group_id = self.groups[0].id.clone();
        }
        true
    }
}

fn default_true() -> bool {
    true
}

fn default_version() -> u32 {
    CURRENT_SETTINGS_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_group_cannot_be_deleted() {
        let mut settings = AppSettings::default();
        let id = settings.add_group("Backend".into());
        assert_eq!(settings.groups.len(), 2);
        settings.active_group_id = id.clone();
        assert_eq!(settings.active_group().name, "Backend");
        assert!(settings.delete_group(&id));
        assert_eq!(settings.groups.len(), 1);
        assert_eq!(settings.active_group_id, GroupId::default());
        assert!(!settings.delete_group(&GroupId::default()));
    }

    #[test]
    fn frames_reopen_with_their_groups_and_skip_deleted_or_repeated_ones() {
        let mut settings = AppSettings::default();
        let work = settings.add_group("Work".into());
        let play = settings.add_group("Play".into());
        let default = GroupId::default();
        settings.active_group_id = work.clone();

        let first_run = settings.frames_to_open();
        assert_eq!(first_run.len(), 1);
        assert_eq!(
            first_run[0].groups,
            [default.clone(), work.clone(), play.clone()]
        );
        assert_eq!(first_run[0].current, 1);

        let frame = |groups: &[&GroupId], current| SavedFrame {
            groups: groups.iter().map(|&id| id.clone()).collect(),
            current,
            bounds: None,
        };
        let gone = GroupId::new("gone");
        settings.frames = vec![
            frame(&[&gone, &work, &default], 2),
            frame(&[&gone], 0),
            frame(&[&work, &play], 0),
        ];
        assert_eq!(
            settings.frames_to_open(),
            [frame(&[&work, &default], 1), frame(&[&play], 0)]
        );
    }

    #[test]
    fn new_groups_get_names_that_are_not_taken() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.unused_group_name(), "Group 2");
        settings.add_group("Group 3".into());
        assert_eq!(settings.unused_group_name(), "Group 4");
    }

    #[test]
    fn settings_without_groups_get_the_default_one() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(FILE_NAME),
            r#"{"version":1,"shortcuts_enabled":false,"groups":[]}"#,
        )
        .unwrap();
        let loaded = Store::in_dir(dir.path()).load().unwrap();
        assert_eq!(loaded.version, CURRENT_SETTINGS_VERSION);
        assert!(!loaded.shortcuts_enabled);
        assert_eq!(loaded.groups, AppSettings::default().groups);
        assert_eq!(loaded.active_group_id, GroupId::default());
    }

    #[test]
    fn only_a_missing_file_counts_as_a_first_run() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::in_dir(dir.path());
        assert_eq!(store.load().unwrap(), AppSettings::default());

        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "{").unwrap();
        let error = store.load().unwrap_err().to_string();
        assert!(error.contains(&path.display().to_string()), "{error}");

        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(store.load().is_err());
    }

    #[test]
    fn files_with_the_old_field_names_keep_their_groups() {
        let dir = tempfile::tempdir().unwrap();
        let old = r#"{
            "version": 2,
            "auto_rebind_workspace_apps": false,
            "active_workspace_id": "work",
            "workspaces": [{"id": "work", "name": "Work", "apps": []}],
            "windows": [{"groups": ["work"], "current": 0}]
        }"#;
        fs::write(dir.path().join(FILE_NAME), old).unwrap();
        let loaded = Store::in_dir(dir.path()).load().unwrap();
        assert!(!loaded.auto_rebind_apps);
        assert_eq!(loaded.active_group().name, "Work");
        assert_eq!(loaded.frames[0].groups, [GroupId::new("work")]);
    }

    #[test]
    fn a_file_from_a_newer_version_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let newer = format!(r#"{{"version":{}}}"#, CURRENT_SETTINGS_VERSION + 1);
        fs::write(dir.path().join(FILE_NAME), newer).unwrap();
        let error = Store::in_dir(dir.path()).load().unwrap_err();
        assert!(error.to_string().contains("newer version"), "{error}");
    }

    #[test]
    fn a_failed_save_leaves_no_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(FILE_NAME)).unwrap();
        let store = Store::in_dir(dir.path());
        assert!(store.save(&AppSettings::default()).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn saved_settings_load_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::in_dir(dir.path());
        let mut settings = AppSettings {
            compact_sidebar: true,
            ..Default::default()
        };
        settings.groups[0].apps = vec![(*App::new("Claude".into(), Default::default())).clone()];
        store.save(&settings).unwrap();

        assert_eq!(store.load().unwrap(), settings);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
