//! Desktop settings, persisted as JSON in the app config directory
//! (`%APPDATA%\com.ds5dongle.desktop\desktop-settings.json`). Autostart is
//! not stored: the registry entry ([`crate::autostart`]) is the source of
//! truth, so the setting cannot drift from what Windows does.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::backend::{App, Event};
use crate::i18n::Language;

const FILE_NAME: &str = "desktop-settings.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// Where notifications appear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight];

    pub fn left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }

    pub fn top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopSettings {
    /// `None` follows Windows.
    #[serde(deserialize_with = "Language::stored")]
    pub language: Option<Language>,
    pub theme: ThemeMode,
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
    /// Flyout when the USB host controller is out of resources.
    pub notify_usb_resources: bool,
    pub notify_corner: Corner,
    /// Master pause for per-game switching (also in the tray menu). Pausing
    /// clears the dongle's runtime overlay.
    pub profiles_paused: bool,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            language: None,
            theme: ThemeMode::System,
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
            notify_usb_resources: true,
            notify_corner: Corner::default(),
            profiles_paused: false,
        }
    }
}

pub struct SettingsStore {
    path: Option<PathBuf>,
    settings: Mutex<DesktopSettings>,
}

impl SettingsStore {
    pub fn load(dir: Option<&Path>) -> Self {
        let path = dir.map(|dir| dir.join(FILE_NAME));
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
        let path = self.path.as_ref().ok_or("no config directory")?;
        write_json(path, settings)
    }
}

/// Replaces a JSON document in one step, so a crash cannot leave half of it.
pub fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, text).map_err(|e| e.to_string())?;
    fs::rename(&temp, path).map_err(|e| e.to_string())
}

/// Current settings including the live autostart state.
pub fn get(app: &App) -> DesktopSettings {
    DesktopSettings { autostart: crate::autostart::enabled(), ..app.settings.snapshot() }
}

/// Changes the current settings, saves and applies them.
pub fn update(app: &App, change: impl FnOnce(&mut DesktopSettings)) -> Result<(), String> {
    let before = get(app);
    let mut settings = before.clone();
    change(&mut settings);
    if !settings.update_checks {
        settings.auto_install = false;
    }
    if !matches!(settings.update_interval_days, 1 | 3 | 7 | 14 | 30) {
        return Err("invalid update interval".into());
    }
    if settings.autostart != before.autostart {
        crate::autostart::set(settings.autostart)?;
    }
    app.settings.store(&settings)?;
    if settings.profiles_paused != before.profiles_paused {
        if let Some(profiles) = app.profiles() {
            profiles.set_paused(settings.profiles_paused);
        }
    }
    app.send(Event::Settings(get(app)));
    Ok(())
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
    fn settings_written_by_1_2_2_still_load() {
        // 1.2.2 knew neither the language nor the theme.
        let settings: DesktopSettings = serde_json::from_str(
            r#"{"updateChecks":true,"autoInstall":true,"updateIntervalDays":3,"autostart":false,"startMinimized":false,
                "closeToTray":true,"notifyConnected":false,"notifyDisconnected":true,"notifyLowBattery":true,
                "notifyChargeComplete":true,"notifyProfileSwitch":true,"profilesPaused":true}"#,
        )
        .unwrap();
        assert!(settings.auto_install && settings.profiles_paused && !settings.notify_connected);
        assert_eq!((settings.language, settings.theme), (None, ThemeMode::System));
        assert!(settings.notify_usb_resources);
        assert_eq!(settings.notify_corner, Corner::BottomRight);
    }
}
