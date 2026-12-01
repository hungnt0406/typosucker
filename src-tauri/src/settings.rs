//! Settings file (JSON, no secrets) and the API key (system keyring).

use crate::ai_client::{AiConfig, IDLE_TIMEOUT, TOTAL_TIMEOUT};
use crate::types::AppError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

const KEYRING_SERVICE: &str = "dev.typosucker.app";
const KEYRING_USER: &str = "api-key";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub base_url: String,
    pub model: String,
    pub explanation_languages: Vec<String>,
    pub hotkey: String,
    pub save_history: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            base_url: String::new(),
            model: String::new(),
            explanation_languages: vec!["English".into()],
            hotkey: if cfg!(target_os = "macos") { "Alt+Command+G" } else { "Control+Alt+G" }.into(),
            save_history: true,
        }
    }
}

impl Settings {
    /// The request config for these settings; `NotConfigured` without a base URL and model.
    pub fn ai_config(&self, api_key: Option<String>) -> Result<AiConfig, AppError> {
        if self.base_url.is_empty() || self.model.is_empty() {
            return Err(AppError::NotConfigured);
        }
        Ok(AiConfig {
            base_url: self.base_url.clone(),
            api_key,
            model: self.model.clone(),
            explanation_languages: self.explanation_languages.clone(),
            idle_timeout: IDLE_TIMEOUT,
            total_timeout: TOTAL_TIMEOUT,
        })
    }
}

/// What the Settings window gets: the settings and whether a key is saved (never the key).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SettingsView {
    #[serde(flatten)]
    pub settings: Settings,
    pub has_key: bool,
}

pub trait SecretStore: Send + Sync {
    fn get(&self) -> Result<Option<String>, AppError>;
    fn set(&self, key: Option<&str>) -> Result<(), AppError>;
}

/// The OS keyring, as seen by `KeyringStore`. Errors are plain text.
trait KeyBackend: Send + Sync {
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, key: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
}

struct OsKeyring;

impl OsKeyring {
    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())
    }
}

impl KeyBackend for OsKeyring {
    fn get(&self) -> Result<Option<String>, String> {
        match Self::entry()?.get_password() {
            Ok(k) => Ok(Some(k)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn set(&self, key: &str) -> Result<(), String> {
        Self::entry()?.set_password(key).map_err(|e| e.to_string())
    }
    fn delete(&self) -> Result<(), String> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Keeps the key in the system keyring. When the keyring fails, the key lives in
/// memory until quit and `set` reports `AppError::Keyring` so the UI can warn.
pub struct KeyringStore {
    backend: Box<dyn KeyBackend>,
    in_memory: Mutex<Option<String>>,
}

impl KeyringStore {
    pub fn new() -> Self {
        Self::with_backend(Box::new(OsKeyring))
    }

    fn with_backend(backend: Box<dyn KeyBackend>) -> Self {
        KeyringStore { backend, in_memory: Mutex::new(None) }
    }
}

impl SecretStore for KeyringStore {
    fn get(&self) -> Result<Option<String>, AppError> {
        if let Some(k) = self.in_memory.lock().unwrap().clone() {
            return Ok(Some(k));
        }
        // An unusable keyring reads as "no key": the settings window must still open.
        Ok(self.backend.get().unwrap_or(None))
    }

    fn set(&self, key: Option<&str>) -> Result<(), AppError> {
        let mut memory = self.in_memory.lock().unwrap();
        match key {
            Some(k) => match self.backend.set(k) {
                Ok(()) => {
                    *memory = None;
                    Ok(())
                }
                Err(e) => {
                    *memory = Some(k.to_string());
                    Err(AppError::Keyring(e))
                }
            },
            None => {
                *memory = None;
                self.backend.delete().map_err(AppError::Keyring)
            }
        }
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore(Mutex<Option<String>>);

#[cfg(test)]
impl SecretStore for MemoryStore {
    fn get(&self) -> Result<Option<String>, AppError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn set(&self, key: Option<&str>) -> Result<(), AppError> {
        *self.0.lock().unwrap() = key.map(String::from);
        Ok(())
    }
}

pub struct SettingsStore {
    path: PathBuf,
    secrets: Box<dyn SecretStore>,
}

impl SettingsStore {
    pub fn new(path: PathBuf, secrets: Box<dyn SecretStore>) -> Self {
        SettingsStore { path, secrets }
    }

    /// Defaults when the file is missing or unreadable.
    pub fn load(&self) -> Settings {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, settings: &Settings) -> Result<(), AppError> {
        if !(1..=2).contains(&settings.explanation_languages.len()) {
            return Err(AppError::Other("choose one or two languages".into()));
        }
        let other = |e: &dyn std::fmt::Display| AppError::Other(format!("cannot save settings: {e}"));
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| other(&e))?;
        }
        let text = serde_json::to_string_pretty(settings).map_err(|e| other(&e))?;
        std::fs::write(&self.path, text).map_err(|e| other(&e))
    }

    pub fn is_configured(&self) -> bool {
        let s = self.load();
        !s.base_url.is_empty() && !s.model.is_empty()
    }

    pub fn api_key(&self) -> Result<Option<String>, AppError> {
        self.secrets.get()
    }

    pub fn view(&self) -> SettingsView {
        let has_key = matches!(self.secrets.get(), Ok(Some(_)));
        SettingsView { settings: self.load(), has_key }
    }

    /// Saves the settings, then the key: `clear_key` removes it (an explicit
    /// removal wins over any typed key), else a non-empty `api_key` replaces it,
    /// otherwise the saved key stays.
    pub fn save_with_key(&self, settings: &Settings, api_key: Option<&str>, clear_key: bool) -> Result<(), AppError> {
        self.save(settings)?;
        if clear_key {
            return self.secrets.set(None);
        }
        match api_key.filter(|k| !k.is_empty()) {
            Some(k) => self.secrets.set(Some(k)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn store(dir: &TempDir) -> SettingsStore {
        SettingsStore::new(dir.path().join("settings.json"), Box::new(MemoryStore::default()))
    }

    fn configured() -> Settings {
        Settings {
            base_url: "http://localhost:8317/v1".into(),
            model: "gpt-x".into(),
            ..Settings::default()
        }
    }

    #[test]
    fn load_without_a_file_gives_defaults() {
        let dir = TempDir::new().unwrap();
        let s = store(&dir).load();
        assert_eq!(s.base_url, "");
        assert_eq!(s.model, "");
        assert_eq!(s.explanation_languages, vec!["English".to_string()]);
        assert!(s.save_history);
        let want = if cfg!(target_os = "macos") { "Alt+Command+G" } else { "Control+Alt+G" };
        assert_eq!(s.hotkey, want);
    }

    #[test]
    fn save_then_load_round_trips_and_creates_the_directory() {
        let dir = TempDir::new().unwrap();
        let st = SettingsStore::new(dir.path().join("nested/settings.json"), Box::new(MemoryStore::default()));
        let want = Settings {
            explanation_languages: vec!["Vietnamese".into(), "English".into()],
            hotkey: "Control+Shift+K".into(),
            save_history: false,
            ..configured()
        };
        st.save(&want).unwrap();
        assert_eq!(st.load(), want);
    }

    #[test]
    fn the_json_file_never_contains_the_key() {
        let dir = TempDir::new().unwrap();
        let st = store(&dir);
        st.save_with_key(&configured(), Some("sk-very-secret"), false).unwrap();
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(!text.contains("sk-very-secret"));
        assert_eq!(st.api_key().unwrap().as_deref(), Some("sk-very-secret"));
    }

    #[test]
    fn is_configured_needs_base_url_and_model() {
        let dir = TempDir::new().unwrap();
        let st = store(&dir);
        assert!(!st.is_configured());
        st.save(&Settings { base_url: "http://x/v1".into(), ..Settings::default() }).unwrap();
        assert!(!st.is_configured());
        st.save(&Settings { model: "m".into(), ..Settings::default() }).unwrap();
        assert!(!st.is_configured());
        st.save(&configured()).unwrap();
        assert!(st.is_configured());
    }

    #[test]
    fn corrupt_json_gives_defaults() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("settings.json"), "{not json").unwrap();
        assert_eq!(store(&dir).load(), Settings::default());
    }

    #[test]
    fn save_rejects_zero_or_three_languages() {
        let dir = TempDir::new().unwrap();
        let st = store(&dir);
        for langs in [vec![], vec!["English", "Vietnamese", "Japanese"]] {
            let s = Settings {
                explanation_languages: langs.into_iter().map(String::from).collect(),
                ..configured()
            };
            assert_eq!(st.save(&s), Err(AppError::Other("choose one or two languages".into())));
        }
        assert!(!dir.path().join("settings.json").exists());
    }

    #[test]
    fn view_has_key_follows_set_and_clear() {
        let dir = TempDir::new().unwrap();
        let st = store(&dir);
        assert!(!st.view().has_key);
        st.save_with_key(&configured(), Some("k"), false).unwrap();
        let v = st.view();
        assert!(v.has_key);
        assert_eq!(v.settings, configured());
        st.save_with_key(&configured(), None, false).unwrap();
        assert!(st.view().has_key, "no new key and no clear keeps the saved key");
        st.save_with_key(&configured(), None, true).unwrap();
        assert!(!st.view().has_key);
    }

    #[test]
    fn an_explicit_removal_wins_over_a_typed_key() {
        let dir = TempDir::new().unwrap();
        let st = store(&dir);
        st.save_with_key(&configured(), Some("k1"), false).unwrap();
        st.save_with_key(&configured(), Some("k2"), false).unwrap();
        assert_eq!(st.api_key().unwrap().as_deref(), Some("k2"));
        st.save_with_key(&configured(), Some("k2"), true).unwrap();
        assert!(!st.view().has_key, "clear_key removes the key even when the same key is sent again");
        assert_eq!(st.api_key().unwrap(), None);
        st.save_with_key(&configured(), Some("k3"), false).unwrap();
        assert!(st.view().has_key, "a later save can set a key again");
    }

    #[test]
    fn view_serializes_flat_with_has_key_and_no_key() {
        let dir = TempDir::new().unwrap();
        let st = store(&dir);
        st.save_with_key(&configured(), Some("sk-secret"), false).unwrap();
        let text = serde_json::to_string(&st.view()).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["base_url"], "http://localhost:8317/v1");
        assert_eq!(v["has_key"], true);
        assert!(!text.contains("sk-secret"));
    }

    #[test]
    fn ai_config_needs_base_url_and_model() {
        let cfg = configured().ai_config(Some("k".into())).unwrap();
        assert_eq!(cfg.base_url, "http://localhost:8317/v1");
        assert_eq!(cfg.model, "gpt-x");
        assert_eq!(cfg.api_key.as_deref(), Some("k"));
        assert_eq!(cfg.explanation_languages, vec!["English".to_string()]);
        assert_eq!(cfg.idle_timeout, crate::ai_client::IDLE_TIMEOUT);
        assert_eq!(cfg.total_timeout, crate::ai_client::TOTAL_TIMEOUT);
        assert_eq!(Settings::default().ai_config(None).unwrap_err(), AppError::NotConfigured);
    }

    struct Backend {
        broken: bool,
        value: Mutex<Option<String>>,
    }

    impl KeyBackend for Backend {
        fn get(&self) -> Result<Option<String>, String> {
            if self.broken { Err("no secret service".into()) } else { Ok(self.value.lock().unwrap().clone()) }
        }
        fn set(&self, key: &str) -> Result<(), String> {
            if self.broken { return Err("no secret service".into()); }
            *self.value.lock().unwrap() = Some(key.into());
            Ok(())
        }
        fn delete(&self) -> Result<(), String> {
            if self.broken { return Err("no secret service".into()); }
            *self.value.lock().unwrap() = None;
            Ok(())
        }
    }

    fn keyring(broken: bool) -> KeyringStore {
        KeyringStore::with_backend(Box::new(Backend { broken, value: Mutex::new(None) }))
    }

    #[test]
    fn a_broken_keyring_keeps_the_key_in_memory_and_reports_it() {
        let ks = keyring(true);
        assert_eq!(ks.set(Some("k")), Err(AppError::Keyring("no secret service".into())));
        assert_eq!(ks.get().unwrap().as_deref(), Some("k"));
        assert!(matches!(ks.set(None), Err(AppError::Keyring(_))));
        assert_eq!(ks.get().unwrap(), None, "clearing also drops the in-memory key");
    }

    #[test]
    fn a_working_keyring_stores_and_clears_the_key() {
        let ks = keyring(false);
        assert_eq!(ks.get().unwrap(), None);
        ks.set(Some("k")).unwrap();
        assert_eq!(ks.get().unwrap().as_deref(), Some("k"));
        ks.set(None).unwrap();
        assert_eq!(ks.get().unwrap(), None);
    }
}
