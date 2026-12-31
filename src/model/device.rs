//! What the status of the dongle means to a person.

use super::config::{Config, ConfigField, TouchpadMouse};
use crate::device::protocol::{BatteryStatus, DongleStatus, StatusSource, PID_DUALSENSE_EDGE};
use crate::shell::Model;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerIdentity {
    /// The controller in the user's hands.
    pub real: Model,
    /// What the PC was told it is.
    pub presented: Model,
    /// The two differ, because of the controller identity setting or a profile.
    pub emulated: bool,
    /// `real` comes from the link status. Without it the USB product id, which
    /// is what the PC sees, is the best guess.
    pub confirmed: bool,
}

/// `None` while no controller is connected to the dongle.
pub fn resolve_identity(product_id: u16, status: Option<&DongleStatus>) -> Option<ControllerIdentity> {
    let model = |edge| if edge { Model::DualSenseEdge } else { Model::DualSense };
    let Some(link) = status.and_then(|status| status.link) else {
        let seen = model(product_id == PID_DUALSENSE_EDGE);
        return Some(ControllerIdentity { real: seen, presented: seen, emulated: false, confirmed: false });
    };
    let (real, presented) = (model(link.real_edge), model(link.presented_edge));
    link.controller_connected.then_some(ControllerIdentity {
        real,
        presented,
        emulated: link.emulated || real != presented,
        confirmed: true,
    })
}

/// Whether the firmware has runtime profiles. Unknown without a status.
pub fn supports_runtime_profiles(status: Option<&DongleStatus>) -> Option<bool> {
    status.map(|status| status.source == StatusSource::Extended && status.status_version >= 1)
}

/// How strong the Bluetooth link is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignalQuality {
    /// 1 to 4.
    pub bars: u8,
}

impl SignalQuality {
    /// Locale key.
    pub fn label(self) -> &'static str {
        match self.bars {
            4.. => "signal.excellent",
            3 => "signal.good",
            2 => "signal.fair",
            _ => "signal.weak",
        }
    }
}

/// From an RSSI in dBm, in the usual ranges of Bluetooth Classic: a controller
/// across the room is around -60, below about -80 the link starts to stutter.
pub fn signal_quality(rssi: Option<i8>) -> Option<SignalQuality> {
    let bars = match rssi? {
        1.. => return None,
        -60..=0 => 4,
        -70..=-61 => 3,
        -80..=-71 => 2,
        _ => 1,
    };
    Some(SignalQuality { bars })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryTone {
    Normal,
    Low,
    Critical,
    Charging,
    Full,
    Unknown,
}

pub fn battery_tone(battery: Option<&BatteryStatus>) -> BatteryTone {
    match battery {
        None => BatteryTone::Unknown,
        Some(battery) if battery.error => BatteryTone::Unknown,
        Some(battery) if battery.full => BatteryTone::Full,
        Some(battery) if battery.charging => BatteryTone::Charging,
        Some(battery) => match battery.percent {
            0..=10 => BatteryTone::Critical,
            11..=20 => BatteryTone::Low,
            _ => BatteryTone::Normal,
        },
    }
}

/// Settings the firmware only reads while it builds its USB descriptors or
/// sets up polling, so a change needs the dongle to re-enumerate.
pub const USB_RECONNECT_FIELDS: [ConfigField; 6] = [
    ConfigField::PollingRateMode,
    ConfigField::ControllerMode,
    ConfigField::EnableUsbSn,
    ConfigField::EnableKeyboard,
    ConfigField::EnableWake,
    ConfigField::TouchpadMouse,
];

pub fn needs_usb_reconnect(field: ConfigField) -> bool {
    USB_RECONNECT_FIELDS.contains(&field)
}

/// USB settings that are stored differently from what the dongle enumerated with.
pub fn pending_usb_fields(enumerated: &Config, stored: &Config) -> Vec<ConfigField> {
    let mut fields = USB_RECONNECT_FIELDS.to_vec();
    fields.retain(|&field| match field {
        // The descriptors only know whether the mouse is there, not its mode.
        ConfigField::TouchpadMouse => {
            (enumerated.touchpad_mouse == TouchpadMouse::Off) != (stored.touchpad_mouse == TouchpadMouse::Off)
        }
        _ => !enumerated.same(stored, field),
    });
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::protocol::{
        battery_from, parse_extended_status, parse_legacy_status, PID_DUALSENSE, POWER_CHARGING, POWER_DISCHARGING,
        POWER_FULL,
    };
    use crate::i18n::lookup;
    use crate::model::config::PollingRate;

    fn extended(link: u8) -> DongleStatus {
        parse_extended_status(&[0xC4, 0x80, 1, link, 6, 0, 0, 0xFF, 0, 0, 0, 0]).unwrap()
    }

    #[test]
    fn an_edge_presented_as_a_dualsense_is_emulated() {
        let expected = ControllerIdentity {
            real: Model::DualSenseEdge,
            presented: Model::DualSense,
            emulated: true,
            confirmed: true,
        };
        for link in [0x01 | 0x02 | 0x08, 0x01 | 0x02] {
            assert_eq!(resolve_identity(PID_DUALSENSE, Some(&extended(link))), Some(expected), "{link:#x}");
        }
    }

    #[test]
    fn without_a_link_status_the_product_id_is_the_best_guess() {
        let expected = ControllerIdentity {
            real: Model::DualSenseEdge,
            presented: Model::DualSenseEdge,
            emulated: false,
            confirmed: false,
        };
        let legacy = parse_legacy_status(&[0xC4, 0x80], None);
        assert_eq!(resolve_identity(PID_DUALSENSE_EDGE, None), Some(expected));
        assert_eq!(resolve_identity(PID_DUALSENSE_EDGE, Some(&legacy)), Some(expected));
        assert_eq!(resolve_identity(PID_DUALSENSE, Some(&extended(0))), None, "no controller");
    }

    #[test]
    fn runtime_profiles_need_the_extended_status() {
        assert_eq!(supports_runtime_profiles(Some(&extended(1))), Some(true));
        assert_eq!(supports_runtime_profiles(Some(&parse_legacy_status(&[0xC4, 0x80], None))), Some(false));
        assert_eq!(supports_runtime_profiles(None), None);
    }

    #[test]
    fn rssi_maps_to_bars_and_a_word() {
        for (rssi, bars, label) in [
            (-50, 4, "signal.excellent"),
            (-60, 4, "signal.excellent"),
            (-61, 3, "signal.good"),
            (-70, 3, "signal.good"),
            (-75, 2, "signal.fair"),
            (-80, 2, "signal.fair"),
            (-90, 1, "signal.weak"),
        ] {
            let quality = signal_quality(Some(rssi)).unwrap();
            assert_eq!((quality.bars, quality.label()), (bars, label), "{rssi} dBm");
            assert!(lookup(label).is_some());
        }
        assert_eq!((signal_quality(None), signal_quality(Some(5))), (None, None));
    }

    #[test]
    fn battery_tones() {
        let tone = |level, power| battery_tone(Some(&battery_from(level, power)));
        assert_eq!(tone(1, POWER_DISCHARGING), BatteryTone::Critical);
        assert_eq!(tone(2, POWER_DISCHARGING), BatteryTone::Low);
        assert_eq!(tone(3, POWER_DISCHARGING), BatteryTone::Normal);
        assert_eq!(tone(1, POWER_CHARGING), BatteryTone::Charging);
        assert_eq!(tone(9, POWER_FULL), BatteryTone::Full);
        assert_eq!((tone(5, 0x0B), battery_tone(None)), (BatteryTone::Unknown, BatteryTone::Unknown));
    }

    #[test]
    fn lists_stored_values_the_dongle_has_not_enumerated_with() {
        let enumerated = Config::default();
        let stored = Config {
            polling_rate_mode: PollingRate::Hz1000,
            haptics_gain: 1.5,
            enable_wake: true,
            // The sleep command goes out over a temporary device.
            sleep_on_dock: true,
            ..enumerated
        };
        let expected = [ConfigField::PollingRateMode, ConfigField::EnableWake];
        assert_eq!(pending_usb_fields(&enumerated, &stored), expected);
        assert!(needs_usb_reconnect(ConfigField::EnableWake) && !needs_usb_reconnect(ConfigField::SleepOnDock));
    }

    #[test]
    fn the_touchpad_mouse_needs_a_reconnect_only_when_turned_on_or_off() {
        let off = Config::default();
        let shared = Config { touchpad_mouse: TouchpadMouse::Shared, ..off };
        let exclusive = Config { touchpad_mouse: TouchpadMouse::Exclusive, ..off };
        assert_eq!(pending_usb_fields(&off, &shared), [ConfigField::TouchpadMouse]);
        assert_eq!(pending_usb_fields(&shared, &exclusive), []);
    }
}
