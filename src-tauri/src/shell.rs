//! Desktop shell state shared by the tray, the flyout and the commands:
//! translated strings pushed by the webview and the current controller state.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::device::protocol::{DongleStatus, PID_DUALSENSE_EDGE};
use crate::device::DeviceInfo;
use crate::profiles::engine::{EngineState, FirmwareSupport};
use crate::profiles::store::Identity;

pub const MAIN_WINDOW: &str = "main";
/// Sent to the main window when Quit found unsaved edits in it; the webview
/// asks the user and calls `quit_app` (or `set_unsaved_changes` to stay).
pub const EVENT_QUIT_REQUESTED: &str = "ds5://quit-requested";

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
    // Per-game profiles. Optional so a webview that does not send them yet
    // keeps working; English until it does. `{name}` / `{model}` are
    // replaced with the profile name and the emulated model.
    #[serde(default = "default_tray_pause_profiles")]
    pub tray_pause_profiles: String,
    #[serde(default = "default_tray_profile_none")]
    pub tray_profile_none: String,
    #[serde(default = "default_tray_profile_active")]
    pub tray_profile_active: String,
    #[serde(default = "default_tray_profile_emulating")]
    pub tray_profile_emulating: String,
    #[serde(default = "default_tray_profile_paused")]
    pub tray_profile_paused: String,
    #[serde(default = "default_tray_profile_disabled")]
    pub tray_profile_disabled: String,
    #[serde(default = "default_tray_profile_suspended")]
    pub tray_profile_suspended: String,
    #[serde(default = "default_tray_profile_unsupported")]
    pub tray_profile_unsupported: String,
}

fn default_tray_pause_profiles() -> String {
    "Pause per-game switching".into()
}
fn default_tray_profile_none() -> String {
    "No game profile active".into()
}
fn default_tray_profile_active() -> String {
    "Profile: {name}".into()
}
fn default_tray_profile_emulating() -> String {
    "Profile: {name} (as {model})".into()
}
fn default_tray_profile_paused() -> String {
    "Per-game switching paused".into()
}
fn default_tray_profile_disabled() -> String {
    "Per-game switching off".into()
}
fn default_tray_profile_suspended() -> String {
    "Model switching suspended (switched too often)".into()
}
fn default_tray_profile_unsupported() -> String {
    "Per-game profiles need newer dongle firmware".into()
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
            tray_pause_profiles: default_tray_pause_profiles(),
            tray_profile_none: default_tray_profile_none(),
            tray_profile_active: default_tray_profile_active(),
            tray_profile_emulating: default_tray_profile_emulating(),
            tray_profile_paused: default_tray_profile_paused(),
            tray_profile_disabled: default_tray_profile_disabled(),
            tray_profile_suspended: default_tray_profile_suspended(),
            tray_profile_unsupported: default_tray_profile_unsupported(),
        }
    }
}

/// The tray's per-game profile line.
pub fn profile_summary(state: &EngineState, strings: &ShellStrings) -> String {
    if state.firmware == FirmwareSupport::Unsupported {
        return strings.tray_profile_unsupported.clone();
    }
    if !state.enabled {
        return strings.tray_profile_disabled.clone();
    }
    if state.paused {
        return strings.tray_profile_paused.clone();
    }
    if state.suspended.is_some() {
        return strings.tray_profile_suspended.clone();
    }
    if let (Some(name), Some(model)) = (&state.identity_profile_name, state.desired.identity) {
        let model = match model {
            Identity::DualsenseEdge => &strings.model_dual_sense_edge,
            _ => &strings.model_dual_sense,
        };
        return strings.tray_profile_emulating.replace("{name}", name).replace("{model}", model);
    }
    match state.mapping_profile_name.as_ref().or(state.identity_profile_name.as_ref()) {
        Some(name) => strings.tray_profile_active.replace("{name}", name),
        None => strings.tray_profile_none.clone(),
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
            Some(link) if !link.controller_connected => return None,
            Some(link) => link.real_edge,
            None => self.product_id == PID_DUALSENSE_EDGE,
        };
        Some(if edge { Model::DualSenseEdge } else { Model::DualSense })
    }

    /// The model the PC sees, when it differs from the physical one.
    pub fn presented_model(&self) -> Option<Model> {
        let link = self.status.as_ref()?.link?;
        (link.controller_connected && link.emulated)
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
    /// The main window holds edits that are not applied / saved yet.
    unsaved: AtomicBool,
    /// The user was already asked about them for this Quit; a second Quit
    /// goes through, so a webview that cannot answer never blocks quitting.
    quit_asked: AtomicBool,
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

    pub fn has_unsaved(&self) -> bool {
        self.unsaved.load(Ordering::SeqCst)
    }

    /// Set by the webview whenever its unsaved state changes. Also re-arms
    /// the question after the user chose to keep the app open.
    pub fn set_unsaved(&self, unsaved: bool) {
        self.unsaved.store(unsaved, Ordering::SeqCst);
        self.quit_asked.store(false, Ordering::SeqCst);
    }

    /// Quit (tray, or closing the window without close-to-tray). With unsaved
    /// edits the window is shown and the user asked first, once; otherwise
    /// as [`Shell::quit_now`].
    pub fn quit(&self, app: &AppHandle) {
        if self.unsaved.load(Ordering::SeqCst) && !self.quit_asked.swap(true, Ordering::SeqCst) {
            show_main(app);
            if app.emit_to(MAIN_WINDOW, EVENT_QUIT_REQUESTED, ()).is_ok() {
                return;
            }
        }
        self.quit_now(app);
    }

    /// Quits without asking: clears the runtime overlay first, best effort
    /// and bounded by [`crate::profiles::QUIT_TIMEOUT`].
    pub fn quit_now(&self, app: &AppHandle) {
        let updates = app.state::<crate::updates::Updates>();
        let Some(_guard) = updates.try_quit() else {
            show_main(app);
            return;
        };
        self.exit(app, false);
    }

    /// Also used after an installer has been launched under the update lock.
    pub fn exit(&self, app: &AppHandle, restart: bool) {
        if self.quitting.swap(true, Ordering::SeqCst) {
            return;
        }
        crate::profiles::shutdown(app);
        if restart {
            app.request_restart();
        } else {
            app.exit(0);
        }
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

    #[test]
    fn new_strings_are_optional() {
        let strings: ShellStrings = serde_json::from_value(serde_json::json!({
            "appName": "DS5 桥", "trayOpen": "打开", "trayQuit": "退出", "trayAutostart": "开机启动",
            "trayNoController": "未连接手柄", "modelDualSense": "DualSense", "modelDualSenseEdge": "DualSense Edge",
            "charging": "充电中", "full": "已充满", "trayProfileNone": "无"
        }))
        .unwrap();
        assert_eq!(strings.tray_quit, "退出");
        assert_eq!(strings.tray_profile_none, "无");
        assert_eq!(strings.tray_pause_profiles, "Pause per-game switching");
    }

    #[test]
    fn profile_summary_lines() {
        use crate::profiles::engine::{Engine, OverlayParts, SuspendReason};
        let strings = ShellStrings::default();
        let idle = Engine::new().state();
        assert_eq!(profile_summary(&idle, &strings), "No game profile active");

        let emulating = EngineState {
            identity_profile_id: Some("a".into()),
            identity_profile_name: Some("Elden Ring".into()),
            desired: OverlayParts { identity: Some(Identity::Dualsense), ..Default::default() },
            ..idle.clone()
        };
        assert_eq!(profile_summary(&emulating, &strings), "Profile: Elden Ring (as DualSense)");

        let mapping = EngineState { mapping_profile_name: Some("Photoshop".into()), ..idle.clone() };
        assert_eq!(profile_summary(&mapping, &strings), "Profile: Photoshop");

        let suspended = EngineState { suspended: Some(SuspendReason::IdentityFlapping), ..emulating.clone() };
        assert_eq!(profile_summary(&suspended, &strings), "Model switching suspended (switched too often)");
        let paused = EngineState { paused: true, ..suspended.clone() };
        assert_eq!(profile_summary(&paused, &strings), "Per-game switching paused");
        let old = EngineState { firmware: FirmwareSupport::Unsupported, ..paused };
        assert_eq!(profile_summary(&old, &strings), "Per-game profiles need newer dongle firmware");
    }
}
