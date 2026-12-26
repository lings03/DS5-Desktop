//! Desktop settings, persisted as JSON in the app config directory
//! (`%APPDATA%\com.ds5dongle.desktop\desktop-settings.json`). Autostart is
//! not stored: the registry entry managed by tauri-plugin-autostart is the
//! source of truth, so the setting cannot drift from what Windows does.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

pub const EVENT_SETTINGS_CHANGED: &str = "ds5://settings-changed";
const FILE_NAME: &str = "desktop-settings.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopSettings {
    pub update_checks: bool,
    pub auto_install: bool,
    pub update_interval_days: u8,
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
    /// Flyouts for per-game profile activation / deactivation / suspension.
    pub notify_profile_switch: bool,
    /// Master pause for per-game switching (also in the tray menu). Pausing
    /// clears the dongle's runtime overlay.
    pub profiles_paused: bool,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            update_checks: false,
            auto_install: false,
            update_interval_days: 7,
            autostart: false,
            start_minimized: true,
            close_to_tray: true,
            notify_connected: true,
            notify_disconnected: true,
            notify_low_battery: true,
            notify_charge_complete: true,
            notify_profile_switch: true,
            profiles_paused: false,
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

pub fn set(app: &AppHandle, mut settings: DesktopSettings) -> Result<DesktopSettings, String> {
    if !settings.update_checks {
        settings.auto_install = false;
    }
    if !matches!(settings.update_interval_days, 1 | 3 | 7 | 14 | 30) {
        return Err("invalid update interval".into());
    }
    let current = get(app);
    if settings.autostart != current.autostart {
        crate::tray::set_autostart(app, settings.autostart)?;
    }
    app.state::<SettingsStore>().store(&settings)?;
    crate::profiles::set_paused(app, settings.profiles_paused);
    crate::tray::refresh(app);
    notify_changed(app);
    Ok(get(app))
}

/// Applies the fields present in `patch` over the current settings, so a
/// caller that does not know a newer field leaves it as it is.
pub fn update(app: &AppHandle, patch: Value) -> Result<DesktopSettings, String> {
    let current = serde_json::to_value(get(app)).map_err(|e| e.to_string())?;
    let merged = merge(current, patch)?;
    let settings = serde_json::from_value(merged).map_err(|e| format!("invalid settings: {e}"))?;
    set(app, settings)
}

fn merge(mut current: Value, patch: Value) -> Result<Value, String> {
    let (Value::Object(base), Value::Object(patch)) = (&mut current, patch) else {
        return Err("settings must be an object".into());
    };
    for (key, value) in patch {
        base.insert(key, value);
    }
    Ok(current)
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
        assert_eq!(settings.update_interval_days, 7);
        assert!(!settings.update_checks && !settings.auto_install);
    }

    #[test]
    fn serializes_in_camel_case() {
        let json = serde_json::to_value(DesktopSettings::default()).unwrap();
        assert_eq!(json["startMinimized"], true);
        assert_eq!(json["notifyChargeComplete"], true);
        assert_eq!(json["notifyProfileSwitch"], true);
        assert_eq!(json["profilesPaused"], false);
    }

    #[test]
    fn a_partial_update_keeps_fields_the_caller_does_not_know() {
        let current = DesktopSettings { profiles_paused: true, notify_profile_switch: false, ..Default::default() };
        let older_ui = serde_json::json!({
            "autostart": false, "startMinimized": false, "closeToTray": true, "notifyConnected": true,
            "notifyDisconnected": true, "notifyLowBattery": false, "notifyChargeComplete": true
        });
        let merged = merge(serde_json::to_value(&current).unwrap(), older_ui).unwrap();
        let settings: DesktopSettings = serde_json::from_value(merged).unwrap();
        assert!(settings.profiles_paused && !settings.notify_profile_switch, "kept");
        assert!(!settings.start_minimized && !settings.notify_low_battery, "applied");
        assert!(merge(serde_json::to_value(&current).unwrap(), serde_json::json!([1])).is_err());
    }
}
