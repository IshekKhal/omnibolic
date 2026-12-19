use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::app_paths;
use crate::models::AppSettings;

pub struct SettingsManager {
    settings: Mutex<AppSettings>,
    config_path: PathBuf,
}

impl SettingsManager {
    pub fn new() -> Self {
        let config_dir = app_paths::config_dir();

        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("settings.json");

        let initial_settings = if config_path.exists() {
            if let Ok(content) = fs::read_to_string(&config_path) {
                serde_json::from_str::<AppSettings>(content.trim_start_matches('\u{FEFF}')).unwrap_or_default()
            } else {
                AppSettings::default()
            }
        } else {
            let def = AppSettings::default();
            if let Ok(serialized) = serde_json::to_string_pretty(&def) {
                let _ = fs::write(&config_path, serialized);
            }
            def
        };

        crate::downloader::Downloader::set_allow_system_path(initial_settings.toolchain_mode == "system");

        Self {
            settings: Mutex::new(initial_settings),
            config_path,
        }
    }

    pub fn get(&self) -> AppSettings {
        self.settings.lock().unwrap().clone()
    }

    pub fn update(&self, new_settings: AppSettings) -> Result<(), String> {
        let serialized = serde_json::to_string_pretty(&new_settings)
            .map_err(|e| format!("Failed to serialize settings: {}", e))?;

        fs::write(&self.config_path, serialized)
            .map_err(|e| format!("Failed to write settings to {}: {}", self.config_path.display(), e))?;

        crate::downloader::Downloader::set_allow_system_path(new_settings.toolchain_mode == "system");

        let mut lock = self.settings.lock().unwrap();
        *lock = new_settings;
        Ok(())
    }
}
