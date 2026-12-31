//! What a flyout notification says. The window is in `ui::flyout`.

use crate::notify::BatteryAlert;
use crate::profiles::store::Identity;
use crate::settings::DesktopSettings;
use crate::shell::{ControllerState, Model};
use crate::i18n::Text;
use rust_i18n::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlyoutKind {
    Connected,
    Disconnected,
    BatteryLow,
    BatteryCritical,
    ChargeComplete,
    /// A per-game profile took effect.
    ProfileActivated,
    /// A profile's identity override ended.
    ProfileDeactivated,
    /// The flap breaker stopped identity switching.
    ProfileSwitchingSuspended,
    /// Windows could not reserve USB resources next to the gamepad.
    UsbResources,
}

impl FlyoutKind {
    pub fn enabled(self, settings: &DesktopSettings) -> bool {
        match self {
            Self::Connected => settings.notify_connected,
            Self::Disconnected => settings.notify_disconnected,
            Self::BatteryLow | Self::BatteryCritical => settings.notify_low_battery,
            Self::ChargeComplete => settings.notify_charge_complete,
            Self::ProfileActivated | Self::ProfileDeactivated | Self::ProfileSwitchingSuspended => {
                settings.notify_profile_switch
            }
            Self::UsbResources => settings.notify_usb_resources,
        }
    }
}

impl From<BatteryAlert> for FlyoutKind {
    fn from(alert: BatteryAlert) -> Self {
        match alert {
            BatteryAlert::Low => Self::BatteryLow,
            BatteryAlert::Critical => Self::BatteryCritical,
            BatteryAlert::ChargeComplete => Self::ChargeComplete,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlyoutPayload {
    pub kind: FlyoutKind,
    /// The physical controller, when known.
    pub model: Option<Model>,
    /// The model the PC sees, when it differs from the physical one.
    pub presented_model: Option<Model>,
    pub battery_percent: Option<u8>,
    pub charging: bool,
    /// Profile kinds: the profile's name.
    pub profile_name: Option<String>,
    /// Profile kinds: the model the profile presents, `None` for a
    /// mapping-only profile.
    pub emulated_model: Option<Model>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Good,
    Warning,
    Critical,
}

impl FlyoutPayload {
    pub fn new(kind: FlyoutKind, controller: &ControllerState) -> Self {
        let battery = controller.battery().filter(|b| !b.error);
        Self {
            kind,
            model: controller.model(),
            presented_model: controller.presented_model(),
            battery_percent: battery.map(|b| b.percent),
            charging: battery.is_some_and(|b| b.charging),
            profile_name: None,
            emulated_model: None,
        }
    }

    pub fn profile(
        kind: FlyoutKind,
        controller: &ControllerState,
        profile_name: Option<String>,
        emulated: Option<Identity>,
    ) -> Self {
        Self {
            profile_name,
            emulated_model: emulated.and_then(|identity| match identity {
                Identity::Native => None,
                Identity::Dualsense => Some(Model::DualSense),
                Identity::DualsenseEdge => Some(Model::DualSenseEdge),
            }),
            ..Self::new(kind, controller)
        }
    }

    pub fn tone(&self) -> Tone {
        match self.kind {
            FlyoutKind::BatteryLow | FlyoutKind::ProfileSwitchingSuspended | FlyoutKind::UsbResources => Tone::Warning,
            FlyoutKind::BatteryCritical => Tone::Critical,
            FlyoutKind::ChargeComplete => Tone::Good,
            _ => Tone::Neutral,
        }
    }

    /// The battery bar belongs to the controller cards; a profile card is
    /// about the game.
    pub fn battery_bar(&self) -> Option<u8> {
        let kinds =
            [FlyoutKind::Connected, FlyoutKind::BatteryLow, FlyoutKind::BatteryCritical, FlyoutKind::ChargeComplete];
        self.battery_percent.filter(|_| kinds.contains(&self.kind))
    }

    pub fn title(&self) -> Text {
        let name = || self.profile_name.clone().map_or_else(|| t!("flyout.controller"), Text::from);
        match self.kind {
            FlyoutKind::Connected => t!("flyout.connectedTitle", model = model_name(self.model)),
            FlyoutKind::Disconnected => t!("flyout.disconnectedTitle"),
            FlyoutKind::BatteryLow => t!("flyout.batteryLowTitle"),
            FlyoutKind::BatteryCritical => t!("flyout.batteryCriticalTitle"),
            FlyoutKind::ChargeComplete => t!("flyout.chargeCompleteTitle"),
            FlyoutKind::ProfileActivated => t!("flyout.profileActivatedTitle", name = name()),
            FlyoutKind::ProfileDeactivated => t!("flyout.profileDeactivatedTitle", name = name()),
            FlyoutKind::ProfileSwitchingSuspended => t!("flyout.profileSuspendedTitle"),
            FlyoutKind::UsbResources => t!("flyout.usbResourcesTitle"),
        }
    }

    pub fn detail(&self) -> Option<Text> {
        Some(match self.kind {
            FlyoutKind::Connected => {
                let level = self.battery_percent.map(|percent| {
                    let key = if self.charging { "flyout.batteryCharging" } else { "flyout.batteryLevel" };
                    t!(key, percent = percent)
                });
                let presented =
                    self.presented_model.map(|model| t!("flyout.presentedAs", model = model_name(Some(model))));
                let details: Vec<_> = level.into_iter().chain(presented).collect();
                return (!details.is_empty()).then(|| details.join(" · ").into());
            }
            FlyoutKind::Disconnected => t!("flyout.disconnectedDetail"),
            FlyoutKind::BatteryLow | FlyoutKind::BatteryCritical => {
                t!("flyout.batteryRemaining", percent = self.battery_percent?)
            }
            FlyoutKind::ChargeComplete => t!("flyout.chargeCompleteDetail"),
            FlyoutKind::ProfileActivated => match self.emulated_model {
                Some(model) => t!("flyout.profileEmulating", model = model_name(Some(model))),
                None => t!("flyout.profileMapping"),
            },
            FlyoutKind::ProfileDeactivated => match self.model {
                Some(model) => t!("flyout.profileDeactivatedDetail", model = model_name(Some(model))),
                None => t!("flyout.profileDeactivatedDetailUnknown"),
            },
            FlyoutKind::ProfileSwitchingSuspended => t!("flyout.profileSuspendedDetail"),
            FlyoutKind::UsbResources => t!("flyout.usbResourcesDetail"),
        })
    }
}

fn model_name(model: Option<Model>) -> Text {
    model.map_or_else(|| t!("flyout.controller"), Model::name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(kind: FlyoutKind) -> FlyoutPayload {
        FlyoutPayload {
            kind,
            model: Some(Model::DualSenseEdge),
            presented_model: Some(Model::DualSense),
            battery_percent: Some(70),
            charging: true,
            profile_name: Some("Elden Ring".into()),
            emulated_model: Some(Model::DualSense),
        }
    }

    // Tests run in English, the initial language.
    #[test]
    fn the_connected_card_names_the_model_battery_and_identity() {
        let card = payload(FlyoutKind::Connected);
        assert_eq!(card.title(), "DualSense Edge connected");
        assert_eq!(card.detail().unwrap(), "Battery 70%, charging · Shown to the PC as DualSense");
        assert_eq!(card.battery_bar(), Some(70));
        let bare = FlyoutPayload { presented_model: None, battery_percent: None, ..card };
        assert_eq!(bare.detail(), None);
    }

    #[test]
    fn profile_cards_name_the_profile_and_what_the_pc_sees() {
        let on = payload(FlyoutKind::ProfileActivated);
        assert_eq!((on.title().as_ref(), on.battery_bar()), ("Elden Ring: profile on", None));
        assert_eq!(on.detail().unwrap(), "Shown to the PC as DualSense");
        let mapping = FlyoutPayload { emulated_model: None, ..on };
        assert_eq!(mapping.detail().unwrap(), "Its own buttons and shortcuts are in use.");
        let off = payload(FlyoutKind::ProfileDeactivated);
        assert_eq!(off.detail().unwrap(), "The PC sees the DualSense Edge again.");
        assert_eq!(payload(FlyoutKind::ProfileSwitchingSuspended).tone(), Tone::Warning);
    }

    #[test]
    fn every_kind_has_its_own_text_and_switch() {
        use FlyoutKind::*;
        let off = DesktopSettings {
            notify_connected: false,
            notify_disconnected: false,
            notify_low_battery: false,
            notify_charge_complete: false,
            notify_profile_switch: false,
            notify_usb_resources: false,
            ..Default::default()
        };
        for kind in [
            Connected, Disconnected, BatteryLow, BatteryCritical, ChargeComplete, ProfileActivated, ProfileDeactivated,
            ProfileSwitchingSuspended, UsbResources,
        ] {
            assert!(kind.enabled(&DesktopSettings::default()) && !kind.enabled(&off), "{kind:?}");
            for text in [payload(kind).title(), payload(kind).detail().unwrap()] {
                assert!(!text.contains("flyout.") && !text.contains("{{"), "{text}");
            }
        }
    }
}
