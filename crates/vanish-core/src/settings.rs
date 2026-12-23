//! Persistent application settings. These are user preferences, not browsing
//! data. No URLs, cookies or history are stored here.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppSettings {
    /// Master switch for network request filtering.
    pub filtering_enabled: bool,
    pub easylist: bool,
    pub easyprivacy: bool,
    pub peter_lowe: bool,
    /// Extra Adblock Plus syntax rules entered by the user, one per line.
    pub custom_rules: String,
    /// Search engine id used for address-bar searches (for example "google").
    pub search_engine: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            filtering_enabled: true,
            easylist: true,
            easyprivacy: true,
            peter_lowe: true,
            custom_rules: String::new(),
            search_engine: crate::policy::DEFAULT_SEARCH_ENGINE.to_string(),
        }
    }
}

#[derive(Debug)]
pub enum SettingsError {
    Io(std::io::Error),
    Parse(String),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingsError::Io(e) => write!(f, "settings I/O error: {e}"),
            SettingsError::Parse(e) => write!(f, "settings parse error: {e}"),
        }
    }
}

impl AppSettings {
    /// Load settings from `path`. Missing or invalid files fall back to
    /// defaults (invalid files are never executed or partially trusted).
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<AppSettings>(&text) {
                Ok(s) => s,
                Err(_) => {
                    crate::log::event("settings.parse_failed", &[("fallback", "defaults")]);
                    AppSettings::default()
                }
            },
            Err(_) => AppSettings::default(),
        }
    }

    /// Atomically write settings: write a temporary sibling file, then rename.
    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(SettingsError::Io)?;
        }
        let json =
            serde_json::to_string_pretty(self).map_err(|e| SettingsError::Parse(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(SettingsError::Io)?;
        std::fs::rename(&tmp, path).map_err(SettingsError::Io)?;
        Ok(())
    }

    /// Sanitized list of user custom rules (trimmed non-empty lines, length
    /// capped to avoid pathological inputs).
    pub fn custom_rule_lines(&self) -> Vec<String> {
        self.custom_rules
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(5_000)
            .map(|l| l.chars().take(2_048).collect())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_private_and_filtering_on() {
        let s = AppSettings::default();
        assert!(s.filtering_enabled);
        assert!(s.easylist && s.easyprivacy && s.peter_lowe);
        assert!(s.custom_rules.is_empty());
        assert_eq!(s.search_engine, "google");
    }

    #[test]
    fn old_settings_without_search_engine_load_with_default() {
        let dir = std::env::temp_dir().join(format!("vanish-settings-{}", crate::random_id(8)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{\"filtering_enabled\":true,\"easylist\":true}").unwrap();
        let loaded = AppSettings::load(&path);
        assert_eq!(loaded.search_engine, "google");
        assert!(loaded.easyprivacy && loaded.peter_lowe);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn invalid_settings_fall_back_to_defaults() {
        let dir = std::env::temp_dir().join(format!("vanish-settings-{}", crate::random_id(8)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(AppSettings::load(&path), AppSettings::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("vanish-settings-{}", crate::random_id(8)));
        let path = dir.join("config").join("settings.json");
        let mut s = AppSettings::default();
        s.easylist = false;
        s.custom_rules = "||ads.example^\n\n  @@||ok.example^  \n".into();
        s.save(&path).unwrap();
        let loaded = AppSettings::load(&path);
        assert_eq!(loaded, s);
        assert_eq!(
            loaded.custom_rule_lines(),
            vec!["||ads.example^", "@@||ok.example^"]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
