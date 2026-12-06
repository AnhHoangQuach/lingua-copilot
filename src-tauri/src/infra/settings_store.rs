//! Settings: plain options in a JSON file, API keys in the OS keychain
//! (macOS Keychain, Windows Credential Manager, Linux Secret Service).
//! If the keychain is unavailable the keys fall back to the settings file.

use crate::app::ports::SettingsRepository;
use crate::domain::settings::Settings;
use std::{fs, path::PathBuf};

const SERVICE: &str = "app.linguacopilot.desktop";

pub struct SettingsStore {
    file: PathBuf,
}

fn keychain_get(name: &str) -> Option<String> {
    keyring::Entry::new(SERVICE, name).ok()?.get_password().ok()
}

fn keychain_set(name: &str, value: &str) -> bool {
    let Ok(entry) = keyring::Entry::new(SERVICE, name) else {
        return false;
    };
    if value.is_empty() {
        let _ = entry.delete_credential();
        true
    } else {
        entry.set_password(value).is_ok()
    }
}

impl SettingsStore {
    pub fn new(config_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&config_dir);
        Self {
            file: config_dir.join("settings.json"),
        }
    }
}

/// Secret fields kept in the keychain: (keychain entry, field accessor).
fn secrets(s: &mut Settings) -> [(&'static str, &mut String); 3] {
    [
        ("anthropic", &mut s.anthropic_key),
        ("soniox", &mut s.soniox_key),
        ("openai_compatible", &mut s.local_api_key),
    ]
}

impl SettingsRepository for SettingsStore {
    fn load(&self) -> Settings {
        let mut s: Settings = fs::read_to_string(&self.file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        for (name, value) in secrets(&mut s) {
            if value.is_empty() {
                *value = keychain_get(name).unwrap_or_default();
            }
        }
        s
    }

    fn save(&self, s: &Settings) -> Result<(), String> {
        let mut disk = s.clone();
        for (name, value) in secrets(&mut disk) {
            if keychain_set(name, value) {
                value.clear();
            }
        }
        let text = serde_json::to_string_pretty(&disk).map_err(|e| e.to_string())?;
        fs::write(&self.file, text).map_err(|e| format!("Không lưu được cài đặt: {e}"))
    }
}
