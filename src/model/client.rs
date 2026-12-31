//! Reading and writing what the dongle stores. Every call waits for the device
//! worker, so none of this is for the UI thread.

use std::thread;
use std::time::Duration;

use rust_i18n::t;

use super::buttons::{decode_remap, decode_shortcuts, encode_shortcuts, Shortcuts, FLAG_MODIFIER_HOLD};
use super::config::{Config, ConfigField, CONFIG_VERSION};
use crate::device::protocol::{
    remap_report, RemapError, CMD_RECONNECT_USB, CMD_SAVE_TO_FLASH, CMD_SHORTCUT_LEARNING, CMD_UPDATE_CONFIG,
    REPORT_BUTTON_REMAP, REPORT_BUTTON_SHORTCUT, REPORT_GET_CONFIG, REPORT_SET_COMMAND, REPORT_STATUS,
};
use crate::device::DeviceManager;
use crate::i18n::Text;

/// How long a dongle that was told to reconnect takes to leave the bus.
const DEPARTURE: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    TooShort { count: usize, expected: usize },
    InvalidConfig(Vec<ConfigField>),
    /// The dongle uses another version of the settings.
    ConfigVersion(u8),
    Remap(RemapError),
    /// The number of the slot, from 1.
    InvalidShortcut(usize),
    // What was written did not read back.
    RemapVerification,
    ShortcutVerification,
    ModifierHoldVerification,
    /// The settings are active but will not survive a restart.
    FlashSave,
    /// The connection the call was made for is gone.
    Disconnected,
    /// The device worker's own words.
    Device(String),
}

impl ClientError {
    pub fn message(&self) -> Text {
        match self {
            Self::TooShort { count, expected } => t!("errors.invalidBytes", count = count, expected = expected),
            Self::InvalidConfig(fields) => {
                let issues = fields.iter().map(|field| field.problem()).collect::<Vec<_>>().join("; ");
                t!("errors.invalidConfig", issues = issues)
            }
            Self::ConfigVersion(actual) => {
                t!("errors.configVersionMismatch", actual = actual, expected = CONFIG_VERSION)
            }
            Self::Remap(RemapError::Length(count)) => {
                t!("errors.invalidRemapLength", count = count, expected = "28 / 37 / 55")
            }
            Self::Remap(RemapError::Value { index, value }) => t!("errors.invalidRemap", index = index, value = value),
            Self::InvalidShortcut(slot) => t!("errors.invalidShortcut", slot = slot),
            Self::RemapVerification => t!("errors.remapVerificationFailed"),
            Self::ShortcutVerification => t!("errors.shortcutVerificationFailed"),
            Self::ModifierHoldVerification => t!("errors.modifierHoldVerificationFailed"),
            Self::FlashSave => t!("errors.flashSaveFailed"),
            Self::Disconnected => t!("errors.disconnected"),
            Self::Device(message) if message.is_empty() => t!("errors.unexpected"),
            Self::Device(message) => message.clone().into(),
        }
    }
}

pub fn read_config(device: &DeviceManager) -> Result<Config, ClientError> {
    Link::new(device)?.read_config()
}

pub fn read_remap(device: &DeviceManager) -> Result<Vec<u8>, ClientError> {
    Link::new(device)?.read_remap()
}

pub fn read_shortcuts(device: &DeviceManager) -> Result<Shortcuts, ClientError> {
    Link::new(device)?.read_shortcuts()
}

/// Applies the settings and saves them to flash. Returns what the dongle holds
/// now: older firmware does not keep settings it does not know.
pub fn apply_config(device: &DeviceManager, config: &Config) -> Result<Config, ClientError> {
    let link = Link::new(device)?;
    link.command(CMD_UPDATE_CONFIG, &config.normalized().encode()?)?;
    let applied = link.read_config()?;
    link.save_to_flash()?;
    Ok(applied)
}

/// Applies the table and saves it to flash, once it reads back the same.
pub fn apply_remap(device: &DeviceManager, remap: &[u8]) -> Result<Vec<u8>, ClientError> {
    let link = Link::new(device)?;
    link.set(REPORT_BUTTON_REMAP, remap_report(remap).map_err(ClientError::Remap)?.to_vec())?;
    let applied = link.read_remap()?;
    if applied != remap {
        return Err(ClientError::RemapVerification);
    }
    link.save_to_flash()?;
    Ok(applied)
}

/// Applies the slots and saves them to flash, once they read back the same.
pub fn apply_shortcuts(device: &DeviceManager, shortcuts: &Shortcuts) -> Result<Shortcuts, ClientError> {
    let link = Link::new(device)?;
    link.set(REPORT_BUTTON_SHORTCUT, encode_shortcuts(shortcuts)?)?;
    let applied = link.read_shortcuts()?;
    if applied != *shortcuts {
        let modifier_hold =
            shortcuts.iter().zip(&applied).any(|(slot, read)| slot.flags & FLAG_MODIFIER_HOLD != 0 && slot != read);
        return Err(match modifier_hold {
            true => ClientError::ModifierHoldVerification,
            false => ClientError::ShortcutVerification,
        });
    }
    link.save_to_flash()?;
    Ok(applied)
}

/// Makes the dongle re-enumerate, which ends the connection.
pub fn reconnect_usb(device: &DeviceManager) -> Result<(), ClientError> {
    let link = Link::new(device)?;
    let result = link.command(CMD_RECONNECT_USB, &[]);
    if result.is_err() {
        // It may drop off the bus before the write completes.
        thread::sleep(DEPARTURE);
        if link.check().is_err() {
            return Ok(());
        }
    }
    result
}

/// Tells the firmware that a trigger is being captured, so the press does not
/// run a shortcut. Lasts for [`super::input::CAPTURE_WINDOW`] and cannot be
/// cancelled.
pub fn start_shortcut_learning(device: &DeviceManager) -> Result<(), ClientError> {
    Link::new(device)?.command(CMD_SHORTCUT_LEARNING, &[1])
}

/// The connection an operation started on. If the dongle reconnects meanwhile,
/// the rest of the operation fails instead of going to the new connection.
struct Link<'a> {
    device: &'a DeviceManager,
    session: u64,
}

impl<'a> Link<'a> {
    fn new(device: &'a DeviceManager) -> Result<Self, ClientError> {
        let session = device.current().ok_or(ClientError::Disconnected)?.session;
        Ok(Self { device, session })
    }

    fn read_config(&self) -> Result<Config, ClientError> {
        Ok(Config::decode(&self.get(REPORT_GET_CONFIG)?)?.normalized())
    }

    fn read_remap(&self) -> Result<Vec<u8>, ClientError> {
        decode_remap(&self.get(REPORT_BUTTON_REMAP)?)
    }

    fn read_shortcuts(&self) -> Result<Shortcuts, ClientError> {
        decode_shortcuts(&self.get(REPORT_BUTTON_SHORTCUT)?)
    }

    fn save_to_flash(&self) -> Result<(), ClientError> {
        self.command(CMD_SAVE_TO_FLASH, &[])?;
        // The tables read back from RAM even if writing the flash failed. That
        // is byte 11 of the extended status; older firmware leaves it zero.
        let status = self.get(REPORT_STATUS)?;
        let extended = status.get(2).is_some_and(|&version| version >= 1);
        if extended && status.get(11) == Some(&2) { Err(ClientError::FlashSave) } else { Ok(()) }
    }

    fn command(&self, command: u8, payload: &[u8]) -> Result<(), ClientError> {
        self.set(REPORT_SET_COMMAND, [&[command], payload].concat())
    }

    // The worker pads a report to its declared length and gives the dongle time
    // to process it.
    fn set(&self, report: u8, payload: Vec<u8>) -> Result<(), ClientError> {
        self.transfer(|| self.device.set_feature(report, payload))
    }

    /// The payload, without the report id.
    fn get(&self, report: u8) -> Result<Vec<u8>, ClientError> {
        let bytes = self.transfer(|| self.device.get_feature(report))?;
        Ok(bytes.get(1..).unwrap_or_default().to_vec())
    }

    fn transfer<T>(&self, transfer: impl FnOnce() -> Result<T, String>) -> Result<T, ClientError> {
        self.check()?;
        let result = transfer();
        self.check()?;
        result.map_err(ClientError::Device)
    }

    fn check(&self) -> Result<(), ClientError> {
        let current = self.device.current().is_some_and(|info| info.session == self.session);
        if current { Ok(()) } else { Err(ClientError::Disconnected) }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, MutexGuard};

    use super::*;
    use crate::device::hid::HidError;
    use crate::device::protocol::{FEATURE_PAYLOAD_LEN, PID_DUALSENSE};
    use crate::device::{DeviceInfo, Request};
    use crate::model::buttons::{ShortcutAction, ShortcutSlot};
    use crate::model::remap::identity_remap;

    /// Answers like the worker with a dongle behind it.
    struct Dongle {
        config: Vec<u8>,
        remap: Vec<u8>,
        shortcuts: Vec<u8>,
        status: Vec<u8>,
        /// Commands of 0xF6, other reports by their id.
        writes: Vec<u8>,
        /// Fails writes of this command or report.
        failing: Option<u8>,
        /// Ignores writes of this report.
        ignoring: Option<u8>,
        /// Reconnects while answering this report.
        reconnect_at: Option<u8>,
    }

    struct Bench {
        dongle: Arc<Mutex<Dongle>>,
        device: DeviceManager,
    }

    impl Bench {
        fn new() -> Self {
            let dongle = Arc::new(Mutex::new(Dongle {
                config: Config::default().encode().unwrap().to_vec(),
                remap: identity_remap(55),
                shortcuts: encode_shortcuts(&Shortcuts::default()).unwrap(),
                status: vec![0xC4, 0x80, 1, 1, 9, 0, 0, 0xFF, 0, 0, 0, 1],
                writes: Vec::new(),
                failing: None,
                ignoring: None,
                reconnect_at: None,
            }));
            let info = DeviceInfo {
                session: 1,
                path: Default::default(),
                product_id: PID_DUALSENSE,
                product_name: String::new(),
                firmware_version: String::new(),
                status: None,
            };
            let served = Arc::clone(&dongle);
            let device = DeviceManager::fake(info, move |request, current| {
                let mut dongle = served.lock().unwrap();
                let mut reconnect = |report| {
                    if dongle.reconnect_at == Some(report) {
                        current.as_mut().unwrap().session += 1;
                    }
                };
                match request {
                    Request::GetFeature(report, reply) => {
                        reconnect(report);
                        let payload = match report {
                            REPORT_GET_CONFIG => &dongle.config,
                            REPORT_BUTTON_REMAP => &dongle.remap,
                            REPORT_BUTTON_SHORTCUT => &dongle.shortcuts,
                            REPORT_STATUS => &dongle.status,
                            other => panic!("read of {other:#x}"),
                        };
                        let mut bytes = [&[report], &payload[..]].concat();
                        bytes.resize(FEATURE_PAYLOAD_LEN + 1, 0);
                        reply.send(Ok(bytes)).unwrap();
                    }
                    Request::SetFeature(report, payload, reply) => {
                        let write = if report == REPORT_SET_COMMAND { payload[0] } else { report };
                        reconnect(write);
                        if dongle.failing == Some(write) {
                            reply.send(Err(HidError::Io("write failed".into()))).unwrap();
                            return;
                        }
                        dongle.writes.push(write);
                        match write {
                            _ if dongle.ignoring == Some(write) => {}
                            CMD_UPDATE_CONFIG => dongle.config = payload[1..].to_vec(),
                            REPORT_BUTTON_REMAP => dongle.remap = payload,
                            REPORT_BUTTON_SHORTCUT => dongle.shortcuts = payload,
                            CMD_SHORTCUT_LEARNING => assert_eq!(payload[1], 1),
                            _ => {}
                        }
                        reply.send(Ok(())).unwrap();
                    }
                    _ => panic!("not a feature report"),
                }
            });
            Self { dongle, device }
        }

        fn dongle(&self) -> MutexGuard<'_, Dongle> {
            self.dongle.lock().unwrap()
        }
    }

    fn alt_tab() -> Shortcuts {
        let mut slots = Shortcuts::default();
        slots[0] = ShortcutSlot {
            trigger_a: 12,
            trigger_b: 13,
            action: ShortcutAction::Keyboard,
            payload: [4, 43, 0],
            flags: FLAG_MODIFIER_HOLD,
        };
        slots
    }

    #[test]
    fn reads_what_the_dongle_stores() {
        let bench = Bench::new();
        assert_eq!(read_config(&bench.device), Ok(Config::default()));
        assert_eq!(read_remap(&bench.device), Ok(identity_remap(55)));
        assert_eq!(read_shortcuts(&bench.device), Ok(Shortcuts::default()));
        bench.dongle().config[0] = 6;
        assert_eq!(read_config(&bench.device), Err(ClientError::ConfigVersion(6)));
        assert!(bench.dongle().writes.is_empty());
    }

    #[test]
    fn settings_are_written_read_back_and_saved() {
        let bench = Bench::new();
        let config = Config { speaker_scale: Some(30), haptics_gain: 1.2549, ..Config::default() };
        assert_eq!(apply_config(&bench.device, &config), Ok(config.normalized()));
        assert_eq!(bench.dongle().writes, [CMD_UPDATE_CONFIG, CMD_SAVE_TO_FLASH]);
    }

    #[test]
    fn settings_the_firmware_did_not_keep_are_named() {
        let bench = Bench::new();
        bench.dongle().ignoring = Some(CMD_UPDATE_CONFIG);
        let config = Config { sleep_on_dock: true, ..Config::default() };
        let applied = apply_config(&bench.device, &config).unwrap();
        assert_eq!(config.changes(&applied), [ConfigField::SleepOnDock]);
    }

    #[test]
    fn a_failed_flash_write_is_an_error() {
        let bench = Bench::new();
        bench.dongle().failing = Some(CMD_SAVE_TO_FLASH);
        let error = apply_config(&bench.device, &Config::default()).unwrap_err();
        assert_eq!(error, ClientError::Device("HID I/O error: write failed".into()));
        assert_eq!(bench.dongle().writes, [CMD_UPDATE_CONFIG]);

        // The command arrives, but the firmware reports that it did not work.
        let bench = Bench::new();
        bench.dongle().status = vec![0xF9, 0x80, 1, 1, 9, 0, 0, 0xFF, 0, 0, 0, 2];
        assert_eq!(apply_config(&bench.device, &Config::default()), Err(ClientError::FlashSave));
        assert_eq!(apply_remap(&bench.device, &identity_remap(55)), Err(ClientError::FlashSave));
        bench.dongle().status = vec![0xC4, 0x80]; // firmware without the extended status
        assert!(apply_config(&bench.device, &Config::default()).is_ok());
    }

    #[test]
    fn tables_are_saved_only_after_a_successful_read_back() {
        let bench = Bench::new();
        let mut remap = identity_remap(55);
        remap[12] = 13;
        assert_eq!(apply_remap(&bench.device, &remap), Ok(remap.clone()));
        assert_eq!(apply_shortcuts(&bench.device, &alt_tab()), Ok(alt_tab()));
        let writes = [REPORT_BUTTON_REMAP, CMD_SAVE_TO_FLASH, REPORT_BUTTON_SHORTCUT, CMD_SAVE_TO_FLASH];
        assert_eq!(bench.dongle().writes, writes);

        let bench = Bench::new();
        bench.dongle().ignoring = Some(REPORT_BUTTON_REMAP);
        assert_eq!(apply_remap(&bench.device, &remap), Err(ClientError::RemapVerification));
        bench.dongle().ignoring = Some(REPORT_BUTTON_SHORTCUT);
        assert_eq!(apply_shortcuts(&bench.device, &alt_tab()), Err(ClientError::ModifierHoldVerification));
        let starter = [ShortcutSlot::STARTER; 9];
        assert_eq!(apply_shortcuts(&bench.device, &starter), Err(ClientError::ShortcutVerification));
        assert_eq!(bench.dongle().writes, [REPORT_BUTTON_REMAP, REPORT_BUTTON_SHORTCUT, REPORT_BUTTON_SHORTCUT]);
    }

    #[test]
    fn invalid_values_are_not_sent() {
        let bench = Bench::new();
        let value = RemapError::Value { index: 0, value: 28 };
        assert_eq!(apply_remap(&bench.device, &[28; 28]), Err(ClientError::Remap(value)));
        let shortcuts = [ShortcutSlot { payload: [0; 3], ..ShortcutSlot::STARTER }; 9];
        assert_eq!(apply_shortcuts(&bench.device, &shortcuts), Err(ClientError::InvalidShortcut(1)));
        assert!(bench.dongle().writes.is_empty());
    }

    #[test]
    fn a_reconnect_during_read_back_cancels_the_flash_write() {
        let bench = Bench::new();
        bench.dongle().reconnect_at = Some(REPORT_GET_CONFIG);
        assert_eq!(apply_config(&bench.device, &Config::default()), Err(ClientError::Disconnected));
        assert_eq!(bench.dongle().writes, [CMD_UPDATE_CONFIG]);
        assert!(read_config(&bench.device).is_err(), "it reconnects once more");
        bench.dongle().reconnect_at = None;
        assert!(read_config(&bench.device).is_ok());
    }

    #[test]
    fn a_reconnect_during_the_last_read_is_no_success() {
        let bench = Bench::new();
        bench.dongle().reconnect_at = Some(REPORT_STATUS);
        assert_eq!(apply_remap(&bench.device, &identity_remap(55)), Err(ClientError::Disconnected));
    }

    #[test]
    fn reconnecting_may_cut_off_its_own_command() {
        let bench = Bench::new();
        assert_eq!(start_shortcut_learning(&bench.device), Ok(()));
        assert_eq!(reconnect_usb(&bench.device), Ok(()));
        assert_eq!(bench.dongle().writes, [CMD_SHORTCUT_LEARNING, CMD_RECONNECT_USB]);
        bench.dongle().failing = Some(CMD_RECONNECT_USB);
        assert!(matches!(reconnect_usb(&bench.device), Err(ClientError::Device(_))), "still there");
        bench.dongle().reconnect_at = Some(CMD_RECONNECT_USB);
        assert_eq!(reconnect_usb(&bench.device), Ok(()));
    }

    #[test]
    fn messages_are_complete() {
        for (error, text) in [
            (ClientError::TooShort { count: 3, expected: 24 }, "The dongle returned 3 bytes, expected at least 24."),
            (
                ClientError::InvalidConfig(vec![ConfigField::PollingRateMode, ConfigField::MicSelect]),
                "The dongle returned an invalid config: Choose a polling rate.; Choose a microphone.",
            ),
            (ClientError::ConfigVersion(6), "this app supports version 5, the dongle sent version 6."),
            (ClientError::Remap(RemapError::Length(3)), "The button remap has 3 entries; expected 28 / 37 / 55."),
            (ClientError::Remap(RemapError::Value { index: 5, value: 30 }), "invalid remap value at index 5: 30"),
            (ClientError::InvalidShortcut(2), "Shortcut slot 2 is invalid."),
            (ClientError::RemapVerification, "The button remap did not read back correctly."),
            (ClientError::ShortcutVerification, "The shortcuts did not read back correctly."),
            (ClientError::ModifierHoldVerification, "The modifier-hold shortcut did not read back correctly."),
            (ClientError::FlashSave, "could not save them to flash"),
            (ClientError::Disconnected, "The dongle disconnected."),
            (ClientError::Device("report not allowed".into()), "report not allowed"),
            (ClientError::Device(String::new()), "Something went wrong while talking to the dongle."),
        ] {
            let message = error.message();
            assert!(message.contains(text) && !message.contains("%{"), "{error:?}: {message}");
        }
    }
}
