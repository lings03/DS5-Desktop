//! Desktop settings, persisted as JSON in the app config directory
//! (`%APPDATA%\com.ds5dongle.desktop\desktop-settings.json`). Autostart is
//! not stored: the registry entry managed by tauri-plugin-autostart is the
//! source of truth, so the setting cannot drift from what Windows does.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

pub const EVENT_SETTINGS_CHANGED: &str = "ds5://settings-changed";
const FILE_NAME: &str = "desktop-settings.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopSettings {
    /// Mirrors the autostart registry entry; ignored when read from disk.
    pub autostart: bool,
    /// When launched by autostart, stay in the tray instead of opening the window.
    pub start_minimized: bool,
    /// Closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    pub notify_connected: bool,
    pub notify_disconnected: bool,
    pub notify_low_battery: bool,
    pub notify_charge_complete: bool,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            autostart: false,
            start_minimized: true,
            close_to_tray: true,
            notify_connected: true,
            notify_disconnected: true,
            notify_low_battery: true,
            notify_charge_complete: true,
        }
    }
}

pub struct SettingsStore {
    path: Option<PathBuf>,
    settings: Mutex<DesktopSettings>,
}

impl SettingsStore {
    pub fn load(app: &AppHandle) -> Self {
        let path = app.path().app_config_dir().ok().map(|dir| dir.join(FILE_NAME));
        let settings = path
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self { path, settings: Mutex::new(settings) }
    }

    /// Stored settings, without the live autostart state.
    pub fn snapshot(&self) -> DesktopSettings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn store(&self, settings: &DesktopSettings) -> Result<(), String> {
        if let Ok(mut guard) = self.settings.lock() {
            *guard = settings.clone();
        }
        let Some(path) = &self.path else {
            return Err("no config directory".into());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, text).map_err(|e| e.to_string())?;
        fs::rename(&temp, path).map_err(|e| e.to_string())
    }
}

/// Current settings including the live autostart state.
pub fn get(app: &AppHandle) -> DesktopSettings {
    let mut settings = app.state::<SettingsStore>().snapshot();
    settings.autostart = app.autolaunch().is_enabled().unwrap_or(false);
    settings
}

pub fn set(app: &AppHandle, settings: DesktopSettings) -> Result<DesktopSettings, String> {
    let current = get(app);
    if settings.autostart != current.autostart {
        crate::tray::set_autostart(app, settings.autostart)?;
    }
    app.state::<SettingsStore>().store(&settings)?;
    crate::tray::refresh(app);
    notify_changed(app);
    Ok(get(app))
}

pub fn notify_changed(app: &AppHandle) {
    let _ = app.emit(EVENT_SETTINGS_CHANGED, get(app));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults() {
        let settings: DesktopSettings = serde_json::from_str(r#"{"closeToTray": false}"#).unwrap();
        assert!(!settings.close_to_tray);
        assert!(settings.start_minimized);
        assert!(settings.notify_low_battery);
    }

    #[test]
    fn serializes_in_camel_case() {
        let json = serde_json::to_value(DesktopSettings::default()).unwrap();
        assert_eq!(json["startMinimized"], true);
        assert_eq!(json["notifyChargeComplete"], true);
    }
}
