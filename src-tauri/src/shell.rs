//! Desktop shell state shared by the tray, the flyout and the commands:
//! translated strings pushed by the webview and the current controller state.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::device::protocol::{DongleStatus, PID_DUALSENSE_EDGE};
use crate::device::DeviceInfo;

pub const MAIN_WINDOW: &str = "main";

/// Strings the Rust side shows (tray menu and tooltip). The webview pushes
/// them through `set_shell_strings` whenever the language changes, so the
/// tray follows i18next. English until then.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellStrings {
    pub app_name: String,
    pub tray_open: String,
    pub tray_quit: String,
    pub tray_autostart: String,
    pub tray_no_controller: String,
    pub model_dual_sense: String,
    pub model_dual_sense_edge: String,
    pub charging: String,
    pub full: String,
}

impl Default for ShellStrings {
    fn default() -> Self {
        Self {
            app_name: "DS5 Bridge".into(),
            tray_open: "Open DS5 Bridge".into(),
            tray_quit: "Quit".into(),
            tray_autostart: "Start with Windows".into(),
            tray_no_controller: "No controller connected".into(),
            model_dual_sense: "DualSense".into(),
            model_dual_sense_edge: "DualSense Edge".into(),
            charging: "Charging".into(),
            full: "Fully charged".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    DualSense,
    DualSenseEdge,
}

impl Model {
    pub fn key(self) -> &'static str {
        match self {
            Model::DualSense => "dualsense",
            Model::DualSenseEdge => "dualsense-edge",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ControllerState {
    pub connected: bool,
    pub product_id: u16,
    pub status: Option<DongleStatus>,
}

impl ControllerState {
    pub fn from_info(info: &DeviceInfo) -> Self {
        Self { connected: true, product_id: info.product_id, status: info.status.clone() }
    }

    /// The physical controller when the firmware says, else what the PC sees.
    pub fn model(&self) -> Option<Model> {
        if !self.connected {
            return None;
        }
        let edge = match self.status.as_ref().and_then(|s| s.link) {
            Some(link) => link.real_edge,
            None => self.product_id == PID_DUALSENSE_EDGE,
        };
        Some(if edge { Model::DualSenseEdge } else { Model::DualSense })
    }

    /// The model the PC sees, when it differs from the physical one.
    pub fn presented_model(&self) -> Option<Model> {
        let link = self.status.as_ref()?.link?;
        link.emulated
            .then_some(if link.presented_edge { Model::DualSenseEdge } else { Model::DualSense })
    }

    pub fn battery(&self) -> Option<crate::device::protocol::BatteryStatus> {
        self.status.as_ref()?.battery
    }

    /// "DualSense Edge · 80% · Charging", or the no-controller text.
    pub fn summary(&self, strings: &ShellStrings) -> String {
        let Some(model) = self.model() else {
            return strings.tray_no_controller.clone();
        };
        let mut parts = vec![match model {
            Model::DualSense => strings.model_dual_sense.clone(),
            Model::DualSenseEdge => strings.model_dual_sense_edge.clone(),
        }];
        if let Some(battery) = self.battery().filter(|b| !b.error) {
            parts.push(format!("{}%", battery.percent));
            if battery.full {
                parts.push(strings.full.clone());
            } else if battery.charging {
                parts.push(strings.charging.clone());
            }
        }
        parts.join(" · ")
    }
}

#[derive(Default)]
pub struct Shell {
    pub strings: Mutex<ShellStrings>,
    pub controller: Mutex<ControllerState>,
    quitting: AtomicBool,
}

impl Shell {
    pub fn strings(&self) -> ShellStrings {
        self.strings.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn controller(&self) -> ControllerState {
        self.controller.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn set_controller(&self, state: ControllerState) {
        if let Ok(mut guard) = self.controller.lock() {
            *guard = state;
        }
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    /// Quit (tray, or closing the window without close-to-tray): clears the
    /// runtime overlay first, best effort and bounded by
    /// [`crate::profiles::QUIT_TIMEOUT`].
    pub fn quit(&self, app: &AppHandle) {
        if self.quitting.swap(true, Ordering::SeqCst) {
            return;
        }
        crate::profiles::shutdown(app);
        app.exit(0);
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::protocol::{battery_from, parse_extended_status, PID_DUALSENSE};

    fn state(product_id: u16, status: &[u8]) -> ControllerState {
        let mut payload = [0u8; 63];
        payload[..status.len()].copy_from_slice(status);
        ControllerState { connected: true, product_id, status: parse_extended_status(&payload) }
    }

    #[test]
    fn summary_uses_the_real_model_and_battery() {
        let strings = ShellStrings::default();
        // Real Edge presented as DualSense, 80 %, charging.
        let edge = state(PID_DUALSENSE, &[0xC4, 0x80, 1, 0x0B, 8, 1, 0, 0, 1, 20, 1, 0]);
        assert_eq!(edge.model(), Some(Model::DualSenseEdge));
        assert_eq!(edge.presented_model(), Some(Model::DualSense));
        assert_eq!(edge.summary(&strings), "DualSense Edge · 80% · Charging");

        let full = state(PID_DUALSENSE, &[0xC4, 0x80, 1, 0x01, 10, 2, 0, 0xFF, 0, 0, 0, 0]);
        assert_eq!(full.summary(&strings), "DualSense · 100% · Fully charged");
        assert_eq!(full.presented_model(), None);
    }

    #[test]
    fn summary_falls_back_to_the_product_id() {
        let strings = ShellStrings::default();
        let mut legacy = ControllerState { connected: true, product_id: PID_DUALSENSE_EDGE, status: None };
        assert_eq!(legacy.summary(&strings), "DualSense Edge");
        legacy.status = Some(crate::device::protocol::parse_legacy_status(&[0xC4, 0x80], None));
        legacy.status.as_mut().unwrap().battery = Some(battery_from(3, 0));
        assert_eq!(legacy.summary(&strings), "DualSense Edge · 30%");
        assert_eq!(ControllerState::default().summary(&strings), "No controller connected");
    }
}
