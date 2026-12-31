//! Settings stored on the dongle: the firmware's `Config_body`, read with
//! report 0xF7 and written with command 0x01.

use std::ops::RangeInclusive;

use rust_i18n::t;

use super::buttons::{BUTTON_DISABLE, BUTTON_HOME, BUTTON_PAD};
use super::client::ClientError;
use crate::device::protocol::CONFIG_BODY_MIN_LEN;
use crate::i18n::Text;
use crate::shell::Model;

pub const CONFIG_VERSION: u8 = 5;
/// Through the RGB battery display, including presence markers. Firmware that
/// predates a field copies only the bytes it knows and leaves the rest of a
/// report zeroed. Everything after [`CONFIG_BODY_MIN_LEN`] was added within
/// version 5.
pub const CONFIG_BODY_SIZE: usize = 45;

pub const HAPTICS_GAIN: RangeInclusive<f32> = 1.0..=2.0;
pub const VOLUME: RangeInclusive<u8> = 0..=127;
pub const SPEAKER_GAIN: RangeInclusive<u8> = 0..=7;
pub const SPEAKER_SCALE: RangeInclusive<u8> = 0..=100;
pub const INACTIVE_TIME: RangeInclusive<u8> = 0..=60;
pub const AUDIO_BUFFER_LENGTH: RangeInclusive<u8> = 16..=128;
pub const TRIGGER_REDUCE: RangeInclusive<u8> = 0..=10;
pub const TOUCHPAD_MOUSE_SPEED: RangeInclusive<u8> = 1..=20;
pub const TOUCHPAD_MOUSE_SPEED_DEFAULT: u8 = 10;
pub const TOUCHPAD_MOUSE_ACCEL: RangeInclusive<u8> = 0..=10;
pub const TOUCHPAD_MOUSE_ACCEL_DEFAULT: u8 = 3;
pub const LIGHTBAR_COLOR_DEFAULT: u32 = 0xFFD700;
const LIGHTBAR_COLOR_MAX: u32 = 0xFFFFFF;
/// Below this length the double-packet default tends to stutter.
pub const SINGLE_PACKET_BUFFER_THRESHOLD: u8 = 32;
const STATUS_GPIO_DISABLED: u8 = 0xFF;

/// The Pico 2 W pins the firmware can drive. The board reserves 23/24/25/29
/// for CYW43 and VSYS, the firmware 0/1 for the UART.
pub fn status_gpio_pins() -> impl Iterator<Item = u8> {
    (2..=22).chain(26..=28)
}

/// The pad itself cannot be the modifier. `BUTTON_DISABLE` turns the toggle off.
pub fn is_mouse_toggle_button(button: u8) -> bool {
    button <= BUTTON_DISABLE && button != BUTTON_PAD
}

/// A setting with a few choices, numbered from 0 on the wire.
macro_rules! choice {
    ($($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident),+ })+) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($(#[$variant_doc])* $variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
        }
    )+};
}

choice! {
    PollingRate { Hz250, Hz500, Hz1000, RealTime }
    /// What the PC is told the controller is.
    ControllerMode { DualSense, DualSenseEdge, Auto }
    AudioDevice { Auto, Builtin, Headphone, Disabled }
    /// Whose volume changes are ignored.
    LockVolume { Off, Game, System }
    StatusGpioMode { Connected, Pulse }
    /// Audio frames per Bluetooth packet.
    PacketMode { Double, Single }
    TouchpadMouse {
        Off,
        /// Mouse and gamepad.
        Shared,
        /// Mouse only: the gamepad sees an idle touchpad.
        Exclusive
    }
}

impl PollingRate {
    pub fn label(self) -> Text {
        match self {
            Self::Hz250 => "250 Hz".into(),
            Self::Hz500 => "500 Hz".into(),
            Self::Hz1000 => "1000 Hz".into(),
            Self::RealTime => t!("dongle.pollingRateMode.realTime"),
        }
    }
}

impl ControllerMode {
    pub fn label(self) -> Text {
        match self {
            Self::DualSense => Model::DualSense.name(),
            Self::DualSenseEdge => Model::DualSenseEdge.name(),
            Self::Auto => t!("dongle.controllerMode.auto"),
        }
    }
}

impl AudioDevice {
    pub fn label(self) -> Text {
        match self {
            Self::Auto => t!("dongle.audioDevice.auto"),
            Self::Builtin => t!("dongle.audioDevice.builtin"),
            Self::Headphone => t!("dongle.audioDevice.headphone"),
            Self::Disabled => t!("dongle.audioDevice.disabled"),
        }
    }
}

impl LockVolume {
    pub fn label(self) -> Text {
        match self {
            Self::Off => t!("dongle.lockVolume.off"),
            Self::Game => t!("dongle.lockVolume.game"),
            Self::System => t!("dongle.lockVolume.system"),
        }
    }
}

impl StatusGpioMode {
    pub fn label(self) -> Text {
        match self {
            Self::Connected => t!("dongle.statusGpioMode.connected"),
            Self::Pulse => t!("dongle.statusGpioMode.pulse"),
        }
    }
}

impl TouchpadMouse {
    pub fn label(self) -> Text {
        match self {
            Self::Off => t!("dongle.touchpadMouse.off"),
            Self::Shared => t!("dongle.touchpadMouse.shared"),
            Self::Exclusive => t!("dongle.touchpadMouse.exclusive"),
        }
    }
}

/// Declares [`Config`] and everything that goes through it field by field.
macro_rules! config {
    ($($(#[$doc:meta])* $field:ident: $type:ty = $default:expr, $name:ident $key:literal;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Config { $($(#[$doc])* pub $field: $type),+ }

        impl Default for Config {
            fn default() -> Self {
                Self { $($field: $default),+ }
            }
        }

        /// Names one setting, so a change or a problem can point at it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ConfigField { $($name),+ }

        impl ConfigField {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            /// Its name in the locale files, under `dongle` and `validation`.
            pub fn key(self) -> &'static str {
                match self { $(Self::$name => $key),+ }
            }
        }

        impl Config {
            fn equal(&self, other: &Self, field: ConfigField) -> bool {
                match field { $(ConfigField::$name => self.$field == other.$field),+ }
            }

            pub fn copy_field(&mut self, from: &Self, field: ConfigField) {
                match field { $(ConfigField::$name => self.$field = from.$field),+ }
            }
        }
    };
}

config! {
    haptics_gain: f32 = 1.0, HapticsGain "hapticsGain";
    speaker_volume: u8 = 100, SpeakerVolume "speakerVolume";
    headset_volume: u8 = 100, HeadsetVolume "headsetVolume";
    speaker_gain: u8 = 2, SpeakerGain "speakerGain";
    /// PCM amplitude in percent. `None` on firmware without this control.
    speaker_scale: Option<u8> = Some(100), SpeakerScale "speakerScale";
    /// Minutes, 0 for never.
    inactive_time: u8 = 30, InactiveTime "inactiveTime";
    disable_pico_led: bool = false, DisablePicoLed "disablePicoLed";
    polling_rate_mode: PollingRate = PollingRate::Hz500, PollingRateMode "pollingRateMode";
    audio_buffer_length: u8 = 48, AudioBufferLength "audioBufferLength";
    controller_mode: ControllerMode = ControllerMode::Auto, ControllerMode "controllerMode";
    enable_usb_sn: bool = false, EnableUsbSn "enableUsbSn";
    enable_keyboard: bool = false, EnableKeyboard "enableKeyboard";
    mic_select: AudioDevice = AudioDevice::Auto, MicSelect "micSelect";
    speaker_select: AudioDevice = AudioDevice::Auto, SpeakerSelect "speakerSelect";
    enable_wake: bool = false, EnableWake "enableWake";
    trigger_reduce: u8 = 0, TriggerReduce "triggerReduce";
    lock_volume: LockVolume = LockVolume::Off, LockVolume "lockVolume";
    /// `None` when off.
    status_gpio_pin: Option<u8> = None, StatusGpioPin "statusGpioPin";
    status_gpio_mode: StatusGpioMode = StatusGpioMode::Connected, StatusGpioMode "statusGpioMode";
    packet_mode: PacketMode = PacketMode::Double, PacketMode "packetMode";
    disconnect_on_dock: bool = false, DisconnectOnDock "disconnectOnDock";
    /// Put the PC to sleep after the controller rests on the dock for 2 s.
    sleep_on_dock: bool = false, SleepOnDock "sleepOnDock";
    touchpad_mouse: TouchpadMouse = TouchpadMouse::Off, TouchpadMouse "touchpadMouse";
    touchpad_mouse_speed: u8 = TOUCHPAD_MOUSE_SPEED_DEFAULT, TouchpadMouseSpeed "touchpadMouseSpeed";
    touchpad_mouse_scroll_speed: u8 = TOUCHPAD_MOUSE_SPEED_DEFAULT, TouchpadMouseScrollSpeed "touchpadMouseScrollSpeed";
    touchpad_mouse_scroll_invert: bool = false, TouchpadMouseScrollInvert "touchpadMouseScrollInvert";
    touchpad_mouse_tap: bool = true, TouchpadMouseTap "touchpadMouseTap";
    touchpad_mouse_accel: u8 = TOUCHPAD_MOUSE_ACCEL_DEFAULT, TouchpadMouseAccel "touchpadMouseAccel";
    /// A button id, see [`is_mouse_toggle_button`].
    touchpad_mouse_toggle_button: u8 = BUTTON_HOME, TouchpadMouseToggleButton "touchpadMouseToggleButton";
    /// 0xRRGGBB, so a colour counts as one edit.
    lightbar_color: u32 = LIGHTBAR_COLOR_DEFAULT, LightbarColor "lightbarColor";
    /// `None` on firmware without the idle battery display.
    lightbar_battery: Option<bool> = Some(true), LightbarBattery "lightbarBattery";
    reset_light_on_exit: bool = false, ResetLightOnExit "resetLightOnExit";
    lock_light: bool = false, LockLight "lockLight";
    player_light_battery: bool = false, PlayerLightBattery "playerLightBattery";
}

impl ConfigField {
    pub fn label(self) -> Text {
        super::text(format!("dongle.{}.label", self.key()))
    }

    /// What is wrong when the value is not valid.
    pub fn problem(self) -> Text {
        super::text(format!("validation.{}", self.key()))
    }
}

impl Config {
    /// From a report without its id.
    pub fn decode(body: &[u8]) -> Result<Self, ClientError> {
        if body.len() < CONFIG_BODY_MIN_LEN {
            return Err(ClientError::TooShort { count: body.len(), expected: CONFIG_BODY_MIN_LEN });
        }
        if body[0] != CONFIG_VERSION {
            return Err(ClientError::ConfigVersion(body[0]));
        }
        let mut bytes = [0; CONFIG_BODY_SIZE];
        let len = body.len().min(CONFIG_BODY_SIZE);
        bytes[..len].copy_from_slice(&body[..len]);

        fn choice<T: Copy>(choices: &[T], byte: u8, field: ConfigField, unknown: &mut Vec<ConfigField>) -> T {
            choices.get(usize::from(byte)).copied().unwrap_or_else(|| {
                unknown.push(field);
                choices[0]
            })
        }
        let mut unknown = Vec::new();
        let flag = |at: usize| bytes[at] == 1;
        // Zero means "default" for the touchpad speeds.
        let speed = |at: usize| {
            if TOUCHPAD_MOUSE_SPEED.contains(&bytes[at]) { bytes[at] } else { TOUCHPAD_MOUSE_SPEED_DEFAULT }
        };
        let lightbar = flag(36);
        let config = Self {
            haptics_gain: f32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]),
            speaker_volume: bytes[5],
            headset_volume: bytes[6],
            speaker_gain: bytes[7],
            speaker_scale: flag(42).then_some(bytes[41]),
            inactive_time: bytes[8],
            disable_pico_led: flag(9),
            polling_rate_mode: choice(PollingRate::ALL, bytes[10], ConfigField::PollingRateMode, &mut unknown),
            audio_buffer_length: bytes[11],
            controller_mode: choice(ControllerMode::ALL, bytes[12], ConfigField::ControllerMode, &mut unknown),
            enable_usb_sn: flag(13),
            enable_keyboard: flag(14),
            mic_select: choice(AudioDevice::ALL, bytes[15], ConfigField::MicSelect, &mut unknown),
            speaker_select: choice(AudioDevice::ALL, bytes[16], ConfigField::SpeakerSelect, &mut unknown),
            enable_wake: flag(17),
            trigger_reduce: bytes[18],
            lock_volume: choice(LockVolume::ALL, bytes[19], ConfigField::LockVolume, &mut unknown),
            status_gpio_pin: (bytes[20] != STATUS_GPIO_DISABLED).then_some(bytes[20]),
            status_gpio_mode: choice(StatusGpioMode::ALL, bytes[21], ConfigField::StatusGpioMode, &mut unknown),
            packet_mode: choice(PacketMode::ALL, bytes[22], ConfigField::PacketMode, &mut unknown),
            disconnect_on_dock: flag(23),
            sleep_on_dock: flag(24),
            touchpad_mouse: *TouchpadMouse::ALL.get(usize::from(bytes[25])).unwrap_or(&TouchpadMouse::Off),
            touchpad_mouse_speed: speed(26),
            touchpad_mouse_scroll_speed: speed(27),
            touchpad_mouse_scroll_invert: flag(28),
            touchpad_mouse_tap: !flag(29),
            // 0 is a real setting here (off), so only a missing byte is the default.
            touchpad_mouse_accel: *body
                .get(30)
                .filter(|accel| TOUCHPAD_MOUSE_ACCEL.contains(accel))
                .unwrap_or(&TOUCHPAD_MOUSE_ACCEL_DEFAULT),
            touchpad_mouse_toggle_button: if flag(40) { bytes[39] } else { BUTTON_HOME },
            lightbar_color: if lightbar {
                u32::from_be_bytes([0, bytes[31], bytes[32], bytes[33]])
            } else {
                LIGHTBAR_COLOR_DEFAULT
            },
            lightbar_battery: flag(44).then_some(flag(43)),
            reset_light_on_exit: lightbar && flag(34),
            lock_light: lightbar && flag(35),
            player_light_battery: flag(38) && flag(37),
        };
        let invalid: Vec<_> = ConfigField::ALL
            .iter()
            .copied()
            .filter(|&field| unknown.contains(&field) || !config.is_valid(field))
            .collect();
        if invalid.is_empty() { Ok(config) } else { Err(ClientError::InvalidConfig(invalid)) }
    }

    pub fn encode(&self) -> Result<[u8; CONFIG_BODY_SIZE], ClientError> {
        let invalid = self.invalid_fields();
        if !invalid.is_empty() {
            return Err(ClientError::InvalidConfig(invalid));
        }
        let mut bytes = [0; CONFIG_BODY_SIZE];
        bytes[0] = CONFIG_VERSION;
        bytes[1..5].copy_from_slice(&self.haptics_gain.to_le_bytes());
        bytes[5] = self.speaker_volume;
        bytes[6] = self.headset_volume;
        bytes[7] = self.speaker_gain;
        bytes[8] = self.inactive_time;
        bytes[9] = self.disable_pico_led.into();
        bytes[10] = self.polling_rate_mode as u8;
        bytes[11] = self.audio_buffer_length;
        bytes[12] = self.controller_mode as u8;
        bytes[13] = self.enable_usb_sn.into();
        bytes[14] = self.enable_keyboard.into();
        bytes[15] = self.mic_select as u8;
        bytes[16] = self.speaker_select as u8;
        bytes[17] = self.enable_wake.into();
        bytes[18] = self.trigger_reduce;
        bytes[19] = self.lock_volume as u8;
        bytes[20] = self.status_gpio_pin.unwrap_or(STATUS_GPIO_DISABLED);
        bytes[21] = self.status_gpio_mode as u8;
        bytes[22] = self.packet_mode as u8;
        bytes[23] = self.disconnect_on_dock.into();
        bytes[24] = self.sleep_on_dock.into();
        bytes[25] = self.touchpad_mouse as u8;
        bytes[26] = self.touchpad_mouse_speed;
        bytes[27] = self.touchpad_mouse_scroll_speed;
        bytes[28] = self.touchpad_mouse_scroll_invert.into();
        bytes[29] = (!self.touchpad_mouse_tap).into(); // the firmware stores tap_disable
        bytes[30] = self.touchpad_mouse_accel;
        bytes[31..34].copy_from_slice(&self.lightbar_color.to_be_bytes()[1..]);
        bytes[34] = self.reset_light_on_exit.into();
        bytes[35] = self.lock_light.into();
        bytes[36] = 1; // explicit colour, including black
        bytes[37] = self.player_light_battery.into();
        bytes[38] = 1;
        bytes[39] = self.touchpad_mouse_toggle_button;
        bytes[40] = 1;
        if let Some(scale) = self.speaker_scale {
            bytes[41..43].copy_from_slice(&[scale, 1]); // explicit scale, including mute
        }
        if let Some(battery) = self.lightbar_battery {
            bytes[43..45].copy_from_slice(&[battery.into(), 1]); // explicit setting, including off
        }
        Ok(bytes)
    }

    pub fn is_valid(&self, field: ConfigField) -> bool {
        match field {
            ConfigField::HapticsGain => HAPTICS_GAIN.contains(&self.haptics_gain),
            ConfigField::SpeakerVolume => VOLUME.contains(&self.speaker_volume),
            ConfigField::HeadsetVolume => VOLUME.contains(&self.headset_volume),
            ConfigField::SpeakerGain => SPEAKER_GAIN.contains(&self.speaker_gain),
            ConfigField::SpeakerScale => self.speaker_scale.is_none_or(|scale| SPEAKER_SCALE.contains(&scale)),
            ConfigField::InactiveTime => INACTIVE_TIME.contains(&self.inactive_time),
            ConfigField::AudioBufferLength => AUDIO_BUFFER_LENGTH.contains(&self.audio_buffer_length),
            ConfigField::TriggerReduce => TRIGGER_REDUCE.contains(&self.trigger_reduce),
            ConfigField::StatusGpioPin => {
                self.status_gpio_pin.is_none_or(|pin| status_gpio_pins().any(|other| other == pin))
            }
            ConfigField::TouchpadMouseSpeed => TOUCHPAD_MOUSE_SPEED.contains(&self.touchpad_mouse_speed),
            ConfigField::TouchpadMouseScrollSpeed => TOUCHPAD_MOUSE_SPEED.contains(&self.touchpad_mouse_scroll_speed),
            ConfigField::TouchpadMouseAccel => TOUCHPAD_MOUSE_ACCEL.contains(&self.touchpad_mouse_accel),
            ConfigField::TouchpadMouseToggleButton => is_mouse_toggle_button(self.touchpad_mouse_toggle_button),
            ConfigField::LightbarColor => self.lightbar_color <= LIGHTBAR_COLOR_MAX,
            _ => true,
        }
    }

    pub fn invalid_fields(&self) -> Vec<ConfigField> {
        ConfigField::ALL.iter().copied().filter(|&field| !self.is_valid(field)).collect()
    }

    /// Stray values back in range, and the haptics gain on its 0.01 grid.
    pub fn normalized(self) -> Self {
        fn clamp(value: u8, range: RangeInclusive<u8>) -> u8 {
            value.clamp(*range.start(), *range.end())
        }
        Self {
            haptics_gain: ((f64::from(self.haptics_gain) / 0.01).round() * 0.01) as f32,
            speaker_volume: clamp(self.speaker_volume, VOLUME),
            headset_volume: clamp(self.headset_volume, VOLUME),
            speaker_gain: clamp(self.speaker_gain, SPEAKER_GAIN),
            speaker_scale: self.speaker_scale.map(|scale| clamp(scale, SPEAKER_SCALE)),
            inactive_time: clamp(self.inactive_time, INACTIVE_TIME),
            audio_buffer_length: clamp(self.audio_buffer_length, AUDIO_BUFFER_LENGTH),
            trigger_reduce: clamp(self.trigger_reduce, TRIGGER_REDUCE),
            status_gpio_pin: self.status_gpio_pin.filter(|_| self.is_valid(ConfigField::StatusGpioPin)),
            touchpad_mouse_speed: clamp(self.touchpad_mouse_speed, TOUCHPAD_MOUSE_SPEED),
            touchpad_mouse_scroll_speed: clamp(self.touchpad_mouse_scroll_speed, TOUCHPAD_MOUSE_SPEED),
            touchpad_mouse_accel: clamp(self.touchpad_mouse_accel, TOUCHPAD_MOUSE_ACCEL),
            touchpad_mouse_toggle_button: if is_mouse_toggle_button(self.touchpad_mouse_toggle_button) {
                self.touchpad_mouse_toggle_button
            } else {
                BUTTON_HOME
            },
            lightbar_color: self.lightbar_color.min(LIGHTBAR_COLOR_MAX),
            ..self
        }
    }

    /// The firmware's defaults, without the settings this dongle does not have.
    pub fn defaults(&self) -> Self {
        let defaults = Self::default();
        Self {
            speaker_scale: self.speaker_scale.and(defaults.speaker_scale),
            lightbar_battery: self.lightbar_battery.and(defaults.lightbar_battery),
            ..defaults
        }
    }

    /// Whether `field` is the same in both, apart from float noise.
    pub fn same(&self, other: &Self, field: ConfigField) -> bool {
        (field == ConfigField::HapticsGain && (self.haptics_gain - other.haptics_gain).abs() < 0.001)
            || self.equal(other, field)
    }

    /// The settings that differ from `other`.
    pub fn changes(&self, other: &Self) -> Vec<ConfigField> {
        ConfigField::ALL.iter().copied().filter(|&field| !self.same(other, field)).collect()
    }

    pub fn suggests_single_packet(&self) -> bool {
        self.packet_mode == PacketMode::Double && self.audio_buffer_length < SINGLE_PACKET_BUFFER_THRESHOLD
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::lookup;

    fn customized() -> Config {
        Config {
            audio_buffer_length: 20,
            polling_rate_mode: PollingRate::RealTime,
            packet_mode: PacketMode::Single,
            disconnect_on_dock: true,
            sleep_on_dock: true,
            ..Config::default()
        }
    }

    /// As firmware answers that knows only the first `len` bytes: short, or
    /// padded to the declared report length.
    fn replies(config: &Config, len: usize) -> [Vec<u8>; 2] {
        let short = config.encode().unwrap()[..len].to_vec();
        let mut padded = short.clone();
        padded.resize(63, 0);
        [short, padded]
    }

    #[test]
    fn keeps_version_5_and_extends_the_body_to_45_bytes() {
        let bytes = customized().encode().unwrap();
        assert_eq!((bytes.len(), CONFIG_BODY_MIN_LEN, bytes[0]), (45, 24, 5));
        assert_eq!(bytes[1..5], 1.0f32.to_le_bytes());
        assert_eq!(bytes[5..22], [100, 100, 2, 30, 0, 3, 20, 2, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0]);
        assert_eq!(bytes[22..25], [1, 1, 1], "packet_mode, disconnect_on_dock, sleep_on_dock");
        assert_eq!(bytes[41..], [100, 1, 1, 1], "full speaker level and automatic light bar, both present");
        assert_eq!(Config::decode(&bytes).unwrap(), customized());
    }

    #[test]
    fn idle_rgb_is_independent_of_the_player_lights_and_unavailable_on_legacy_devices() {
        for battery in [false, true] {
            let config = Config {
                lightbar_battery: Some(battery),
                player_light_battery: true,
                lock_light: true,
                ..customized()
            };
            let bytes = config.encode().unwrap();
            assert_eq!(bytes[43..], [u8::from(battery), 1]);
            assert_eq!(Config::decode(&bytes).unwrap().normalized(), config);
            let other = Config { lightbar_battery: Some(!battery), ..config };
            assert_eq!(config.changes(&other), [ConfigField::LightbarBattery]);
            for reply in replies(&config, 43) {
                let legacy = Config::decode(&reply).unwrap().normalized();
                assert_eq!(legacy, Config { lightbar_battery: None, ..config });
                assert_eq!(legacy.encode().unwrap()[43..], [0, 0]);
            }
        }
    }

    #[test]
    fn speaker_scale_distinguishes_an_explicit_mute_from_an_older_device() {
        for scale in [0, 1, 30, 100] {
            let config = Config { speaker_scale: Some(scale), lock_volume: LockVolume::System, ..customized() };
            let bytes = config.encode().unwrap();
            assert_eq!(bytes[41..43], [scale, 1]);
            assert_eq!(Config::decode(&bytes).unwrap(), config);
        }
        for reply in replies(&customized(), 41) {
            let config = Config::decode(&reply).unwrap().normalized();
            assert_eq!(config.speaker_scale, None);
            assert_eq!(config.encode().unwrap()[41..43], [0, 0]);
        }
        let loud = Config { speaker_scale: Some(101), ..customized() };
        assert_eq!(loud.invalid_fields(), [ConfigField::SpeakerScale]);
        let mute = Config { speaker_scale: Some(0), ..customized() };
        assert_eq!(customized().changes(&mute), [ConfigField::SpeakerScale]);
    }

    #[test]
    fn rgb_player_lights_and_mouse_toggle_use_independent_presence_flags() {
        let config = Config {
            lightbar_color: 0x123456,
            reset_light_on_exit: true,
            lock_light: true,
            player_light_battery: true,
            touchpad_mouse_toggle_button: 27,
            ..customized()
        };
        let mut bytes = config.encode().unwrap();
        assert_eq!(bytes[31..41], [0x12, 0x34, 0x56, 1, 1, 1, 1, 1, 27, 1]);
        assert_eq!(Config::decode(&bytes).unwrap(), config);
        let legacy =
            Config { touchpad_mouse_toggle_button: 20, speaker_scale: None, lightbar_battery: None, ..config };
        assert_eq!(Config::decode(&bytes[..37]).unwrap(), Config { player_light_battery: false, ..legacy });
        assert_eq!(Config::decode(&bytes[..39]).unwrap(), legacy);
        bytes[31..].fill(0);
        let plain = Config { speaker_scale: None, lightbar_battery: None, ..customized() };
        assert_eq!(Config::decode(&bytes).unwrap(), plain);
        let black = Config { lightbar_color: 0, ..config };
        assert_eq!(Config::decode(&black.encode().unwrap()).unwrap().lightbar_color, 0);

        let invalid = Config { lightbar_color: 0x1000000, touchpad_mouse_toggle_button: 21, ..config };
        let fields = [ConfigField::TouchpadMouseToggleButton, ConfigField::LightbarColor];
        assert_eq!(invalid.invalid_fields(), fields);
        assert_eq!(invalid.encode(), Err(ClientError::InvalidConfig(fields.into())));
    }

    #[test]
    fn touchpad_mouse_fields_are_bytes_25_to_30() {
        let touchpad = Config {
            touchpad_mouse: TouchpadMouse::Exclusive,
            touchpad_mouse_speed: 5,
            touchpad_mouse_scroll_speed: 20,
            touchpad_mouse_scroll_invert: true,
            touchpad_mouse_tap: false,
            touchpad_mouse_accel: 0,
            ..customized()
        };
        let bytes = touchpad.encode().unwrap();
        assert_eq!(bytes[25..31], [2, 5, 20, 1, 1, 0], "tap is stored as tap_disable");
        assert_eq!(Config::decode(&bytes).unwrap(), touchpad);
    }

    #[test]
    fn older_bodies_read_with_defaults() {
        let touchpad = Config { touchpad_mouse: TouchpadMouse::Shared, touchpad_mouse_speed: 7, ..customized() };
        let expected = Config { speaker_scale: None, lightbar_battery: None, ..customized() };
        let [short, padded] = replies(&touchpad, 25);
        assert_eq!(Config::decode(&short).unwrap(), expected);
        // Zero padding reads as the default, except acceleration, where 0 is off.
        assert_eq!(Config::decode(&padded).unwrap(), Config { touchpad_mouse_accel: 0, ..expected });

        let [short, padded] = replies(&customized(), CONFIG_BODY_MIN_LEN);
        assert_eq!(Config::decode(&short).unwrap(), Config { sleep_on_dock: false, ..expected });
        assert!(!Config::decode(&padded).unwrap().sleep_on_dock);
    }

    #[test]
    fn rejects_other_layouts_and_values_the_firmware_cannot_store() {
        assert_eq!(Config::decode(&[5; 23]), Err(ClientError::TooShort { count: 23, expected: 24 }));
        let mut bytes = customized().encode().unwrap();
        bytes[10] = 4;
        bytes[22] = 2;
        bytes[5] = 128;
        let fields = vec![ConfigField::SpeakerVolume, ConfigField::PollingRateMode, ConfigField::PacketMode];
        assert_eq!(Config::decode(&bytes), Err(ClientError::InvalidConfig(fields)));
        bytes[0] = 6;
        assert_eq!(Config::decode(&bytes), Err(ClientError::ConfigVersion(6)));

        let speeds = Config {
            touchpad_mouse_speed: 0,
            touchpad_mouse_scroll_speed: 21,
            touchpad_mouse_accel: 11,
            ..Config::default()
        };
        let fields =
            [ConfigField::TouchpadMouseSpeed, ConfigField::TouchpadMouseScrollSpeed, ConfigField::TouchpadMouseAccel];
        assert_eq!(speeds.invalid_fields(), fields);
        for (pin, valid) in [(1, false), (2, true), (22, true), (23, false), (26, true), (28, true), (29, false)] {
            let config = Config { status_gpio_pin: Some(pin), ..Config::default() };
            assert_eq!(config.is_valid(ConfigField::StatusGpioPin), valid, "GPIO {pin}");
        }
        assert_eq!(status_gpio_pins().count(), 24);
    }

    #[test]
    fn every_polling_rate_round_trips() {
        for &polling_rate_mode in PollingRate::ALL {
            let config = Config { polling_rate_mode, ..Config::default() };
            assert_eq!(Config::decode(&config.encode().unwrap()).unwrap(), config);
        }
    }

    #[test]
    fn normalizes_stray_values_back_into_range() {
        let stray = Config {
            haptics_gain: 1.2549,
            speaker_volume: 200,
            audio_buffer_length: 3,
            touchpad_mouse_speed: 0,
            status_gpio_pin: Some(24),
            touchpad_mouse_toggle_button: BUTTON_PAD,
            ..Config::default()
        };
        let expected = Config {
            haptics_gain: 1.25,
            speaker_volume: 127,
            audio_buffer_length: 16,
            touchpad_mouse_speed: 1,
            ..Config::default()
        };
        assert_eq!(stray.normalized(), expected);
    }

    #[test]
    fn compares_field_by_field() {
        let config = Config::default();
        assert_eq!(config.changes(&config), []);
        let next = Config { sleep_on_dock: true, haptics_gain: 1.0000001, ..config };
        assert_eq!(config.changes(&next), [ConfigField::SleepOnDock]);
        let mut copy = config;
        copy.copy_field(&next, ConfigField::SleepOnDock);
        assert_eq!(copy, Config { sleep_on_dock: true, ..config });
    }

    #[test]
    fn restoring_defaults_does_not_invent_a_capability() {
        let legacy = Config { speaker_scale: None, lightbar_battery: None, speaker_gain: 5, ..Config::default() };
        let defaults = Config { speaker_scale: None, lightbar_battery: None, ..Config::default() };
        assert_eq!(legacy.defaults(), defaults);
        assert_eq!(Config { speaker_scale: Some(30), ..Config::default() }.defaults(), Config::default());
    }

    #[test]
    fn suggests_single_packet_only_for_small_buffers_in_double_packet_mode() {
        let suggests = |audio_buffer_length, packet_mode| {
            Config { audio_buffer_length, packet_mode, ..Config::default() }.suggests_single_packet()
        };
        assert!(suggests(16, PacketMode::Double) && suggests(31, PacketMode::Double));
        assert!(!suggests(32, PacketMode::Double) && !suggests(48, PacketMode::Double));
        assert!(!suggests(31, PacketMode::Single));
    }

    #[test]
    fn every_setting_has_a_label() {
        for field in ConfigField::ALL {
            assert!(lookup(&format!("dongle.{}.label", field.key())).is_some(), "{field:?}");
        }
        assert_eq!(ConfigField::SleepOnDock.label(), "Sleep the PC on the dock");
        assert_eq!(ConfigField::PacketMode.problem(), "Choose single- or double-packet audio.");
        assert_eq!(PollingRate::RealTime.label(), "Real-time");
    }
}
