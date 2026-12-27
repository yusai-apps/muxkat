use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Identity {
    pub id: Option<String>,
    pub path: Option<String>,
}

impl Identity {
    pub fn matches(&self, other: &Self) -> bool {
        // Several packaged apps can share a host executable.
        if let (Some(a), Some(b)) = (&self.id, &other.id) {
            return a.eq_ignore_ascii_case(b);
        }
        self.path
            .as_ref()
            .zip(other.path.as_ref())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub name: String,
    pub identity: Identity,
}

impl App {
    pub fn new(name: String, identity: Identity) -> Arc<Self> {
        Arc::new(Self { name, identity })
    }

    pub fn from_path(path: String, resolved_name: Option<String>) -> Arc<Self> {
        let name = resolved_name.unwrap_or_else(|| {
            Path::new(&path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
        Self::new(
            name,
            Identity {
                id: None,
                path: Some(path),
            },
        )
    }

    pub fn icon_cache_key(&self) -> String {
        if let Some(id) = &self.identity.id {
            format!("id:{id}")
        } else {
            format!("path:{}", self.identity.path.as_deref().unwrap_or_default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_app_is_still_the_same_app() {
        let packaged = Identity {
            id: Some("package!app".into()),
            path: None,
        };
        for app in [
            App::new("Packaged".into(), packaged),
            App::from_path("second.exe".into(), None),
        ] {
            let json = serde_json::to_string(&*app).unwrap();
            let loaded: App = serde_json::from_str(&json).unwrap();
            assert_eq!(loaded, *app);
            assert!(loaded.identity.matches(&app.identity));
        }
    }
}
