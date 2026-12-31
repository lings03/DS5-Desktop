//! The connected controller as the tray, the flyout and the pages describe it.

use crate::device::protocol::{DongleStatus, PID_DUALSENSE_EDGE};
use crate::device::DeviceInfo;
use crate::profiles::engine::{EngineState, FirmwareSupport};
use crate::profiles::store::Identity;
use crate::i18n::Text;
use rust_i18n::t;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    #[serde(rename = "dualsense")]
    DualSense,
    #[serde(rename = "dualsense-edge")]
    DualSenseEdge,
}

impl Model {
    pub fn name(self) -> Text {
        match self {
            Model::DualSense => t!("device.modelDualSense"),
            Model::DualSenseEdge => t!("device.modelDualSenseEdge"),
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

}

/// "DualSense Edge · 80% · Charging", or the no-controller text.
pub fn controller_summary(controller: &ControllerState) -> Text {
    let Some(model) = controller.model() else { return t!("tray.noController") };
    let mut parts = vec![model.name()];
    if let Some(battery) = controller.battery().filter(|b| !b.error) {
        parts.push(format!("{}%", battery.percent).into());
        if battery.full {
            parts.push(t!("battery.full"));
        } else if battery.charging {
            parts.push(t!("battery.charging"));
        }
    }
    parts.join(" · ").into()
}

/// The tray's per-game profile line.
pub fn profile_summary(state: &EngineState) -> Text {
    if state.firmware == FirmwareSupport::Unsupported {
        return t!("tray.profileUnsupported");
    }
    if !state.enabled {
        return t!("tray.profileDisabled");
    }
    if state.paused {
        return t!("tray.profilePaused");
    }
    if state.suspended.is_some() {
        return t!("tray.profileSuspended");
    }
    if let (Some(name), Some(model)) = (&state.identity_profile_name, state.desired.identity) {
        let model = if model == Identity::DualsenseEdge { Model::DualSenseEdge } else { Model::DualSense };
        return t!("tray.profileEmulating", name = name, model = model.name());
    }
    match state.mapping_profile_name.as_ref().or(state.identity_profile_name.as_ref()) {
        Some(name) => t!("tray.profileActive", name = name),
        None => t!("tray.profileNone"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::protocol::{battery_from, parse_extended_status, parse_legacy_status, PID_DUALSENSE};

    fn state(product_id: u16, status: &[u8]) -> ControllerState {
        let mut payload = [0u8; 63];
        payload[..status.len()].copy_from_slice(status);
        ControllerState { connected: true, product_id, status: parse_extended_status(&payload) }
    }

    // Tests run in English, the initial language.
    #[test]
    fn summary_uses_the_real_model_and_battery() {
        // Real Edge presented as DualSense, 80 %, charging.
        let edge = state(PID_DUALSENSE, &[0xC4, 0x80, 1, 0x0B, 8, 1, 0, 0, 1, 20, 1, 0]);
        assert_eq!(edge.model(), Some(Model::DualSenseEdge));
        assert_eq!(edge.presented_model(), Some(Model::DualSense));
        assert_eq!(controller_summary(&edge), "DualSense Edge · 80% · Charging");
        let full = state(PID_DUALSENSE, &[0xC4, 0x80, 1, 0x01, 10, 2, 0, 0xFF, 0, 0, 0, 0]);
        assert!(controller_summary(&full).starts_with("DualSense · 100% · "));
        assert_eq!(full.presented_model(), None);
    }

    #[test]
    fn summary_falls_back_to_the_product_id() {
        let mut legacy = ControllerState { connected: true, product_id: PID_DUALSENSE_EDGE, status: None };
        assert_eq!(controller_summary(&legacy), "DualSense Edge");
        legacy.status = Some(parse_legacy_status(&[0xC4, 0x80], None));
        legacy.status.as_mut().unwrap().battery = Some(battery_from(3, 0));
        assert_eq!(controller_summary(&legacy), "DualSense Edge · 30%");
        assert_eq!(controller_summary(&ControllerState::default()), t!("tray.noController"));
    }

    #[test]
    fn profile_summary_lines() {
        use crate::profiles::engine::{Engine, OverlayParts, SuspendReason};
        let idle = Engine::new().state();
        assert_eq!(profile_summary(&idle), t!("tray.profileNone"));
        let emulating = EngineState {
            identity_profile_id: Some("a".into()),
            identity_profile_name: Some("Elden Ring".into()),
            desired: OverlayParts { identity: Some(Identity::Dualsense), ..Default::default() },
            ..idle.clone()
        };
        let line = profile_summary(&emulating);
        assert!(line.contains("Elden Ring") && line.contains("DualSense") && !line.contains('{'), "{line}");
        let suspended = EngineState { suspended: Some(SuspendReason::IdentityFlapping), ..emulating };
        assert_eq!(profile_summary(&suspended), t!("tray.profileSuspended"));
        let paused = EngineState { paused: true, ..suspended };
        assert_eq!(profile_summary(&paused), t!("tray.profilePaused"));
        let old = EngineState { firmware: FirmwareSupport::Unsupported, ..paused };
        assert_eq!(profile_summary(&old), t!("tray.profileUnsupported"));
    }
}
