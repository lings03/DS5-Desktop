//! DS5Dongle HID protocol: identification, the interface allow-list, status
//! parsing and the runtime-profile command encoders. Everything here is pure
//! so it can be unit tested without hardware.
//!
//! References (firmware repo): `src/cmd.h`, `src/cmd.cpp`, `src/config.h`,
//! `docs/runtime-profile.md`, `tools/config_tool.py`.

use serde::Serialize;

pub const SONY_VENDOR_ID: u16 = 0x054C;
pub const PID_DUALSENSE: u16 = 0x0CE6;
pub const PID_DUALSENSE_EDGE: u16 = 0x0DF2;
pub const SUPPORTED_PRODUCT_IDS: [u16; 2] = [PID_DUALSENSE, PID_DUALSENSE_EDGE];
pub const USAGE_PAGE_GENERIC_DESKTOP: u16 = 0x01;
pub const USAGE_GAMEPAD: u16 = 0x05;

pub const REPORT_SET_COMMAND: u8 = 0xF6;
pub const REPORT_GET_CONFIG: u8 = 0xF7;
pub const REPORT_GET_VERSION: u8 = 0xF8;
pub const REPORT_STATUS: u8 = 0xF9;
pub const REPORT_BUTTON_REMAP: u8 = 0xFA;
pub const REPORT_BUTTON_SHORTCUT: u8 = 0xFB;
pub const INPUT_REPORT_STATE: u8 = 0x01;

/// Data bytes after the report id (descriptor report count 0x3F).
pub const FEATURE_PAYLOAD_LEN: usize = 63;
/// Report id + payload; Windows wants buffers of the declared report length.
pub const FEATURE_REPORT_LEN: usize = FEATURE_PAYLOAD_LEN + 1;

// 0xF6 function ids (`buffer[0]`).
pub const CMD_UPDATE_CONFIG: u8 = 0x01;
pub const CMD_SAVE_TO_FLASH: u8 = 0x02;
pub const CMD_RECONNECT_USB: u8 = 0x03;
pub const CMD_REBOOT_BOOTSEL: u8 = 0x04;
pub const CMD_SHORTCUT_LEARNING: u8 = 0x05;
const CMD_PAIRING: u8 = 0x06;
pub const CMD_RUNTIME_MODE: u8 = 0x40;
pub const CMD_RUNTIME_REMAP: u8 = 0x41;
pub const CMD_RUNTIME_SHORTCUTS: u8 = 0x42;
pub const CMD_RUNTIME_KEEPALIVE: u8 = 0x43;
pub const CMD_RUNTIME_CLEAR: u8 = 0x44;

pub const BUTTON_REMAP_COUNT: usize = 28;
pub const TOUCHPAD_REMAP_SIZE: usize = 37;
pub const REMAP_REPORT_SIZE: usize = 55;
pub type RemapTable = [u8; REMAP_REPORT_SIZE];
/// Last byte of the touchpad section, at offset 36.
pub const TOUCHPAD_MARKER: u8 = 0xA1;
/// Last byte of the stick section, at offset 54.
pub const STICK_MARKER: u8 = 0xA2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemapError {
    Length(usize),
    Value { index: usize, value: u8 },
}

impl std::fmt::Display for RemapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            RemapError::Length(len) => write!(f, "remap has {len} entries, expected 28, 37 or 55"),
            RemapError::Value { index: 36, .. } => write!(f, "remap missing touchpad marker"),
            RemapError::Value { index: 54, .. } => write!(f, "remap missing stick marker"),
            RemapError::Value { index: index @ 45..=52, value } => write!(f, "remap[{index}] invalid threshold {value}"),
            RemapError::Value { index, value } => write!(f, "remap[{index}] = {value} exceeds 27"),
        }
    }
}

/// A missing optional section is zero-padded, leaving the corresponding
/// global mappings active. A marker distinguishes an explicit empty section.
pub fn remap_report(bytes: &[u8]) -> Result<RemapTable, RemapError> {
    if !matches!(bytes.len(), BUTTON_REMAP_COUNT | TOUCHPAD_REMAP_SIZE | REMAP_REPORT_SIZE) {
        return Err(RemapError::Length(bytes.len()));
    }
    for (index, &value) in bytes.iter().enumerate() {
        let valid = match index {
            36 => value == TOUCHPAD_MARKER,
            54 => value == STICK_MARKER,
            45..=52 => (10..=100).contains(&value),
            53 => true,
            _ => value <= 27,
        };
        if !valid {
            return Err(RemapError::Value { index, value });
        }
    }
    let mut report = [0; REMAP_REPORT_SIZE];
    report[..bytes.len()].copy_from_slice(bytes);
    Ok(report)
}
pub const SHORTCUT_SLOT_SIZE: usize = 7;
pub const SHORTCUT_SLOT_COUNT: usize = 9;
/// `[first, count, count x 7]` has to fit the 62 bytes after the function id.
pub const RUNTIME_SHORTCUTS_PER_COMMAND: usize = 8;

pub const RUNTIME_PART_IDENTITY: u8 = 0x01;
pub const RUNTIME_PART_REMAP: u8 = 0x02;
pub const RUNTIME_PART_SHORTCUTS: u8 = 0x04;

/// Firmware `Config_body` size; the config tools refuse shorter reads.
pub const CONFIG_BODY_MIN_LEN: usize = 24;
/// `config_version` is a small schema counter (5 at the time of writing).
/// Anything outside this range is not a DS5Dongle config body.
pub const CONFIG_VERSION_PLAUSIBLE: std::ops::RangeInclusive<u8> = 1..=31;

/// Offsets into `USBGetStateData` (input report 0x01 payload).
pub const STATE_BUTTON_BYTES: std::ops::Range<usize> = 7..10;
pub const STATE_FORWARD_LEN: usize = 10;
/// How far from the centre (128) a stick axis counts as a pressed direction.
pub const STICK_TRIGGER_PRESS: u8 = 80;
const STATE_POWER_OFFSET: usize = 52;
const STATE_PLUG_OFFSET: usize = 53;

const EXTENDED_STATUS_LEN: usize = 12;

/// The only HID interfaces we ever open: Sony VID, DualSense / Edge PID and
/// the gamepad top-level collection. A real DualSense matches this too, which
/// is why opening is followed by [`verify_dongle`] before anything is written.
pub fn is_candidate_interface(vendor_id: u16, product_id: u16, usage_page: u16, usage: u16) -> bool {
    vendor_id == SONY_VENDOR_ID
        && SUPPORTED_PRODUCT_IDS.contains(&product_id)
        && usage_page == USAGE_PAGE_GENERIC_DESKTOP
        && usage == USAGE_GAMEPAD
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotAllowed {
    GetReport(u8),
    SetReport(u8),
    Command(u8),
    TooLong(usize),
    Empty,
}

impl std::fmt::Display for NotAllowed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotAllowed::GetReport(id) => write!(f, "GET_REPORT 0x{id:02X} is not allowed"),
            NotAllowed::SetReport(id) => write!(f, "SET_REPORT 0x{id:02X} is not allowed"),
            NotAllowed::Command(cmd) => write!(f, "0xF6 command 0x{cmd:02X} is not allowed from the UI"),
            NotAllowed::TooLong(len) => write!(f, "report payload of {len} bytes exceeds {FEATURE_PAYLOAD_LEN}"),
            NotAllowed::Empty => write!(f, "empty report payload"),
        }
    }
}

/// Feature reports the interface may read: config, version, status, remap,
/// shortcuts. Everything else (controller pass-through reports, calibration,
/// firmware update) is refused.
pub fn check_ui_get(report_id: u8) -> Result<(), NotAllowed> {
    match report_id {
        REPORT_GET_CONFIG | REPORT_GET_VERSION | REPORT_STATUS | REPORT_BUTTON_REMAP | REPORT_BUTTON_SHORTCUT => Ok(()),
        other => Err(NotAllowed::GetReport(other)),
    }
}

/// Feature reports the interface may write. 0xF6 is further limited to the
/// config-page commands; the runtime-profile commands (0x40-0x44) are owned by
/// the backend so the interface cannot fight the process watcher over them.
pub fn check_ui_set(report_id: u8, payload: &[u8]) -> Result<(), NotAllowed> {
    if payload.len() > FEATURE_PAYLOAD_LEN {
        return Err(NotAllowed::TooLong(payload.len()));
    }
    match report_id {
        REPORT_SET_COMMAND => match payload.first() {
            None => Err(NotAllowed::Empty),
            Some(&(CMD_UPDATE_CONFIG | CMD_SAVE_TO_FLASH | CMD_RECONNECT_USB | CMD_SHORTCUT_LEARNING)) => Ok(()),
            Some(&other) => Err(NotAllowed::Command(other)),
        },
        REPORT_BUTTON_REMAP | REPORT_BUTTON_SHORTCUT => {
            if payload.is_empty() {
                Err(NotAllowed::Empty)
            } else {
                Ok(())
            }
        }
        other => Err(NotAllowed::SetReport(other)),
    }
}

/// Whether an interface SET is expected to make the device drop off the bus.
pub fn set_causes_reenumeration(report_id: u8, payload: &[u8]) -> bool {
    report_id == REPORT_SET_COMMAND && payload.first() == Some(&CMD_RECONNECT_USB)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyError {
    NoVersion,
    VersionNotAscii,
    ConfigTooShort(usize),
    ConfigVersion(u8),
}

impl std::fmt::Display for VerifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerifyError::NoVersion => write!(f, "no firmware version string (0xF8)"),
            VerifyError::VersionNotAscii => write!(f, "0xF8 is not a printable ASCII version string"),
            VerifyError::ConfigTooShort(len) => write!(f, "0xF7 config body too short ({len} bytes)"),
            VerifyError::ConfigVersion(v) => write!(f, "0xF7 config_version {v} is not plausible"),
        }
    }
}

/// Decides whether a device that answered GET 0xF8 and GET 0xF7 is a
/// DS5Dongle. Both arguments are payloads without the report id. Returns the
/// firmware version string on success.
pub fn verify_dongle(version_payload: &[u8], config_payload: &[u8]) -> Result<String, VerifyError> {
    let version = decode_version(version_payload)?;
    if config_payload.len() < CONFIG_BODY_MIN_LEN {
        return Err(VerifyError::ConfigTooShort(config_payload.len()));
    }
    let config_version = config_payload[0];
    if !CONFIG_VERSION_PLAUSIBLE.contains(&config_version) {
        return Err(VerifyError::ConfigVersion(config_version));
    }
    Ok(version)
}

fn decode_version(payload: &[u8]) -> Result<String, VerifyError> {
    let end = payload.iter().position(|&b| b == 0).unwrap_or(payload.len());
    let raw = &payload[..end];
    let text = std::str::from_utf8(raw).map_err(|_| VerifyError::VersionNotAscii)?;
    if !raw.iter().all(|b| (0x20..=0x7E).contains(b)) {
        return Err(VerifyError::VersionNotAscii);
    }
    let text = text.trim();
    if text.is_empty() {
        return Err(VerifyError::NoVersion);
    }
    Ok(text.to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusSource {
    /// Extended 0xF9 layout (status version >= 1).
    Extended,
    /// Older firmware: RSSI from 0xF9, battery from one input report.
    LegacyInput,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DongleStatus {
    // Used only by the dedicated update flow. Never allow raw BOOTSEL via set_feature.
    #[serde(skip)]
    pub update: Option<UpdateInfo>,
    pub pairings: Option<Pairings>,
    pub status_version: u8,
    pub source: StatusSource,
    pub rssi: Option<i8>,
    pub audio: Option<AudioStatus>,
    pub link: Option<LinkStatus>,
    pub battery: Option<BatteryStatus>,
    pub plug: Option<PlugStatus>,
    pub runtime: Option<RuntimeStatus>,
}

pub type Address = [u8; 6];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pairings {
    pub capacity: u8,
    pub active: Option<Address>,
    // Derived by the Desktop worker, not part of the dongle's 0xF9 report.
    #[serde(rename = "colorCode", skip_serializing_if = "Option::is_none")]
    pub color_code: Option<String>,
    pub saved: Vec<Address>,
    pub busy: bool,
    #[serde(skip)]
    generation: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PairingAction {
    Disconnect,
    Remove,
    Unpair,
}

impl Pairings {
    fn parse(payload: &[u8], connected: bool) -> Option<Self> {
        // Firmware without pairing management can be padded to 63 bytes.
        let ext = payload.get(16..52)?;
        let [b'P', 1, capacity @ 1..=4, count] = ext[..4] else { return None };
        if count > capacity || ext[35] > 1 {
            return None;
        }
        let active: Address = ext[4..10].try_into().ok()?;
        if connected != (active != [0; 6]) {
            return None;
        }
        let mut saved = Vec::new();
        for bytes in ext[10..34].chunks_exact(6).take(count as usize) {
            let address: Address = bytes.try_into().ok()?;
            if address == [0; 6] || saved.contains(&address) {
                return None;
            }
            saved.push(address);
        }
        Some(Self { capacity, active: connected.then_some(active), color_code: None, saved, generation: ext[34], busy: ext[35] != 0 })
    }

    pub fn command(&self, action: PairingAction, address: Address) -> Option<[u8; 13]> {
        if self.busy {
            return None;
        }
        let active = self.active == Some(address);
        let saved = self.saved.contains(&address);
        let op = match action {
            PairingAction::Disconnect if active => 1,
            PairingAction::Remove if saved && !active => 2,
            PairingAction::Unpair if saved && active => 3,
            _ => return None,
        };
        let mut cmd = [0; 13];
        cmd[..6].copy_from_slice(&[CMD_PAIRING, b'D', b'S', b'5', b'P', op]);
        cmd[6..12].copy_from_slice(&address);
        cmd[12] = self.generation;
        Some(cmd)
    }

    pub fn accepted(&self, previous: &Self, action: PairingAction, address: Address) -> bool {
        self.generation == previous.generation.wrapping_add(1)
            && self.busy == (action != PairingAction::Remove)
            && self.saved.contains(&address) == (action == PairingAction::Disconnect && previous.saved.contains(&address))
    }
}

/// The native firmware deliberately drops test-channel requests while emulating another model.
pub fn color_target(status: &DongleStatus) -> Option<Address> {
    let link = status.link?;
    let pairings = status.pairings.as_ref()?;
    if !link.controller_connected || link.emulated || link.real_edge != link.presented_edge || pairings.busy {
        return None;
    }
    pairings.active
}

/// SYSTEM / READ_SERIAL_NUMBER, also used by DualShock Tools and DualSense Tester.
/// Only the two factory finish characters (positions 5 and 6) leave this parser.
pub const READ_SERIAL_NUMBER: [u8; 2] = [0x01, 0x13];

pub fn parse_color_code(payload: &[u8]) -> Option<String> {
    if payload.get(..2)? != READ_SERIAL_NUMBER || payload.get(2) != Some(&2) {
        return None;
    }
    let serial = payload.get(3..20)?;
    if !serial.iter().all(u8::is_ascii_alphanumeric) || serial.iter().all(|&c| c == serial[0]) {
        return None;
    }
    Some(std::str::from_utf8(&serial[4..6]).ok()?.to_ascii_uppercase())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateInfo {
    pub board: u8,
    pub can_reboot: bool,
}

impl UpdateInfo {
    pub fn parse(payload: &[u8]) -> Option<Self> {
        // A legacy report can be padded out to 63 bytes by the HID stack.
        match payload.get(12..16)? {
            [0xd5, 1, board, flags] => Some(Self { board: *board, can_reboot: flags & 1 != 0 }),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStatus {
    pub mic_active: bool,
    pub speaker_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkStatus {
    pub controller_connected: bool,
    /// The physical controller is a DualSense Edge.
    pub real_edge: bool,
    /// The host currently sees a DualSense Edge.
    pub presented_edge: bool,
    /// Presented identity differs from the physical controller.
    pub emulated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryStatus {
    /// 0-10, steps of 10 %.
    pub level: u8,
    pub percent: u8,
    pub power_state: u8,
    pub charging: bool,
    pub full: bool,
    pub error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlugStatus {
    pub headphones: bool,
    pub mic: bool,
    pub usb_power: bool,
    pub dock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    /// 0 DualSense, 1 DualSense Edge, 0xFF no override.
    pub mode: u8,
    /// RUNTIME_PART_* bits currently active.
    pub parts: u8,
    pub lease_seconds: u8,
    pub generation: u8,
}

pub const POWER_DISCHARGING: u8 = 0x00;
pub const POWER_CHARGING: u8 = 0x01;
pub const POWER_FULL: u8 = 0x02;

pub fn battery_from(level: u8, power_state: u8) -> BatteryStatus {
    let level = (level & 0x0F).min(10);
    let full = power_state == POWER_FULL;
    BatteryStatus {
        level,
        percent: if full { 100 } else { level * 10 },
        power_state,
        charging: power_state == POWER_CHARGING,
        full,
        error: !matches!(power_state, POWER_DISCHARGING | POWER_CHARGING | POWER_FULL),
    }
}

pub fn plug_from(flags: u8) -> PlugStatus {
    PlugStatus {
        headphones: flags & 0x01 != 0,
        mic: flags & 0x02 != 0,
        usb_power: flags & 0x10 != 0,
        dock: flags & 0x40 != 0,
    }
}

fn rssi_from(byte: u8) -> Option<i8> {
    let rssi = byte as i8;
    (rssi <= 0).then_some(rssi)
}

fn audio_from(flags: u8, strict: bool) -> Option<AudioStatus> {
    // Firmware without the audio byte leaves bit 7 clear. A legacy report has
    // no version to go by, so its unused bits must be zero as well.
    let valid = flags & 0x80 != 0 && (!strict || flags & 0x7C == 0);
    valid.then_some(AudioStatus {
        mic_active: flags & 0x01 != 0,
        speaker_active: flags & 0x02 != 0,
    })
}

/// Parses an 0xF9 payload (without report id) in the extended layout.
/// Returns `None` for the original two-byte report (status version 0).
pub fn parse_extended_status(payload: &[u8]) -> Option<DongleStatus> {
    if payload.len() < EXTENDED_STATUS_LEN || payload[2] < 1 {
        return None;
    }
    let link = payload[3];
    // The USB handle can outlive the BT link. The firmware's idle input
    // report then contains a placeholder battery marked fully charged.
    let connected = link & 0x01 != 0;
    Some(DongleStatus {
        update: UpdateInfo::parse(payload),
        pairings: Pairings::parse(payload, connected),
        status_version: payload[2],
        source: StatusSource::Extended,
        rssi: rssi_from(payload[0]).filter(|_| connected),
        audio: audio_from(payload[1], false),
        link: Some(LinkStatus {
            controller_connected: connected,
            real_edge: link & 0x02 != 0,
            presented_edge: link & 0x04 != 0,
            emulated: link & 0x08 != 0,
        }),
        battery: connected.then(|| battery_from(payload[4], payload[5])),
        plug: connected.then(|| plug_from(payload[6])),
        runtime: Some(RuntimeStatus {
            mode: payload[7],
            parts: payload[8],
            lease_seconds: payload[9],
            generation: payload[10],
        }),
    })
}

/// Status for firmware without the extension: RSSI and audio from the short
/// 0xF9 report, battery and plug flags from one input report 0x01 payload
/// (`USBGetStateData` bytes 52 and 53), when one was read.
pub fn parse_legacy_status(status_payload: &[u8], input_payload: Option<&[u8]>) -> DongleStatus {
    let power = input_payload.filter(|p| p.len() > STATE_PLUG_OFFSET);
    DongleStatus {
        update: None,
        pairings: None,
        status_version: 0,
        source: StatusSource::LegacyInput,
        rssi: status_payload.first().and_then(|&b| rssi_from(b)),
        audio: status_payload.get(1).and_then(|&b| audio_from(b, true)),
        link: None,
        battery: power.map(|p| battery_from(p[STATE_POWER_OFFSET] & 0x0F, p[STATE_POWER_OFFSET] >> 4)),
        plug: power.map(|p| plug_from(p[STATE_PLUG_OFFSET])),
        runtime: None,
    }
}

/// Identity override for [`RuntimeCommand::SetMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeMode {
    DualSense,
    DualSenseEdge,
    /// The profile engine drops the identity with `Clear(RUNTIME_PART_IDENTITY)`
    /// instead (it also handles this one if it ever sends it).
    NoOverride,
}

impl RuntimeMode {
    pub fn byte(self) -> u8 {
        match self {
            RuntimeMode::DualSense => 0x00,
            RuntimeMode::DualSenseEdge => 0x01,
            RuntimeMode::NoOverride => 0xFF,
        }
    }
}

/// Runtime-profile commands (0xF6 function ids 0x40-0x44). Only the backend
/// sends these; see `docs/runtime-profile.md` in the firmware repo. Every one
/// renews the 30 s lease, so a 5 s [`RuntimeCommand::Keepalive`] keeps an
/// overlay alive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeCommand {
    SetMode(RuntimeMode),
    SetRemap(RemapTable),
    /// Up to [`RUNTIME_SHORTCUTS_PER_COMMAND`] slots starting at `first`.
    SetShortcuts { first: u8, slots: Vec<[u8; SHORTCUT_SLOT_SIZE]> },
    Keepalive,
    /// RUNTIME_PART_* mask; 0 clears everything.
    Clear(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    TooManySlots(usize),
    SlotOutOfRange { first: u8, count: usize },
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EncodeError::TooManySlots(n) => {
                write!(f, "{n} shortcut slots do not fit one command (max {RUNTIME_SHORTCUTS_PER_COMMAND})")
            }
            EncodeError::SlotOutOfRange { first, count } => {
                write!(f, "shortcut slots {first}+{count} exceed {SHORTCUT_SLOT_COUNT}")
            }
        }
    }
}

impl RuntimeCommand {
    /// The 63-byte 0xF6 payload (function id first), zero padded.
    pub fn encode(&self) -> Result<[u8; FEATURE_PAYLOAD_LEN], EncodeError> {
        let mut out = [0u8; FEATURE_PAYLOAD_LEN];
        match self {
            RuntimeCommand::SetMode(mode) => {
                out[0] = CMD_RUNTIME_MODE;
                out[1] = mode.byte();
            }
            RuntimeCommand::SetRemap(table) => {
                out[0] = CMD_RUNTIME_REMAP;
                out[1..=REMAP_REPORT_SIZE].copy_from_slice(table);
            }
            RuntimeCommand::SetShortcuts { first, slots } => {
                if slots.len() > RUNTIME_SHORTCUTS_PER_COMMAND {
                    return Err(EncodeError::TooManySlots(slots.len()));
                }
                if *first as usize + slots.len() > SHORTCUT_SLOT_COUNT {
                    return Err(EncodeError::SlotOutOfRange { first: *first, count: slots.len() });
                }
                out[0] = CMD_RUNTIME_SHORTCUTS;
                out[1] = *first;
                out[2] = slots.len() as u8;
                for (index, slot) in slots.iter().enumerate() {
                    let start = 3 + index * SHORTCUT_SLOT_SIZE;
                    out[start..start + SHORTCUT_SLOT_SIZE].copy_from_slice(slot);
                }
            }
            RuntimeCommand::Keepalive => out[0] = CMD_RUNTIME_KEEPALIVE,
            RuntimeCommand::Clear(parts) => {
                out[0] = CMD_RUNTIME_CLEAR;
                out[1] = *parts;
            }
        }
        Ok(out)
    }

    /// Identity changes re-enumerate the dongle.
    pub fn may_reenumerate(&self) -> bool {
        matches!(self, RuntimeCommand::SetMode(_))
            || matches!(self, RuntimeCommand::Clear(parts) if *parts == 0 || parts & RUNTIME_PART_IDENTITY != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_body(version: u8) -> Vec<u8> {
        let mut body = vec![0u8; FEATURE_PAYLOAD_LEN];
        body[0] = version;
        body[1..5].copy_from_slice(&1.0f32.to_le_bytes());
        body
    }

    fn version(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.resize(FEATURE_PAYLOAD_LEN, 0);
        bytes
    }

    #[test]
    fn candidate_interface_requires_vid_pid_and_gamepad_usage() {
        assert!(is_candidate_interface(0x054C, 0x0CE6, 0x01, 0x05));
        assert!(is_candidate_interface(0x054C, 0x0DF2, 0x01, 0x05));
        assert!(!is_candidate_interface(0x054C, 0x0CE6, 0x01, 0x06), "keyboard collection");
        assert!(!is_candidate_interface(0x054C, 0x0CE6, 0x0C, 0x01), "consumer collection");
        assert!(!is_candidate_interface(0x054C, 0x09CC, 0x01, 0x05), "DualShock 4");
        assert!(!is_candidate_interface(0x045E, 0x0CE6, 0x01, 0x05), "other vendor");
    }

    #[test]
    fn ui_get_allow_list() {
        for id in [0xF7, 0xF8, 0xF9, 0xFA, 0xFB] {
            assert_eq!(check_ui_get(id), Ok(()));
        }
        for id in [0x00, 0x01, 0x05, 0x09, 0x20, 0x80, 0x81, 0xF0, 0xF1, 0xF2, 0xF6, 0xFC, 0xFF] {
            assert_eq!(check_ui_get(id), Err(NotAllowed::GetReport(id)));
        }
    }

    #[test]
    fn ui_set_allow_list() {
        assert_eq!(check_ui_set(0xFA, &[0; 63]), Ok(()));
        assert_eq!(check_ui_set(0xFB, &[0; 63]), Ok(()));
        for cmd in [0x01, 0x02, 0x03, 0x05] {
            assert_eq!(check_ui_set(0xF6, &[cmd, 1]), Ok(()));
        }
        for id in [0x80, 0x60, 0x61, 0x62, 0xF7, 0xF8, 0xF9, 0x02, 0x05, 0xA0, 0xF0, 0xF1] {
            assert_eq!(check_ui_set(id, &[0x01]), Err(NotAllowed::SetReport(id)));
        }
        for cmd in [0x00, 0x04, 0x06, 0x40, 0x41, 0x42, 0x43, 0x44, 0xFF] {
            assert_eq!(check_ui_set(0xF6, &[cmd]), Err(NotAllowed::Command(cmd)));
        }
        assert_eq!(check_ui_set(0xF6, &[]), Err(NotAllowed::Empty));
        assert_eq!(check_ui_set(0xFA, &[]), Err(NotAllowed::Empty));
        assert_eq!(check_ui_set(0xFA, &[0; 64]), Err(NotAllowed::TooLong(64)));
    }

    #[test]
    fn reconnect_is_flagged_as_reenumerating() {
        assert!(set_causes_reenumeration(0xF6, &[0x03]));
        assert!(!set_causes_reenumeration(0xF6, &[0x01]));
        assert!(!set_causes_reenumeration(0xFA, &[0x03]));
    }

    #[test]
    fn verifies_a_dongle() {
        assert_eq!(verify_dongle(&version("0.8.1"), &config_body(5)), Ok("0.8.1".into()));
        assert_eq!(verify_dongle(&version("v0.9.0-dev"), &config_body(6)), Ok("v0.9.0-dev".into()));
    }

    #[test]
    fn rejects_non_dongles() {
        assert_eq!(verify_dongle(&[], &config_body(5)), Err(VerifyError::NoVersion));
        assert_eq!(verify_dongle(&[0; 63], &config_body(5)), Err(VerifyError::NoVersion));
        assert_eq!(verify_dongle(&version("   "), &config_body(5)), Err(VerifyError::NoVersion));
        assert_eq!(verify_dongle(&[0x01, 0x02, 0x80], &config_body(5)), Err(VerifyError::VersionNotAscii));
        assert_eq!(verify_dongle(b"0.8\x7f", &config_body(5)), Err(VerifyError::VersionNotAscii));
        assert_eq!(verify_dongle(&version("0.8.1"), &[5; 10]), Err(VerifyError::ConfigTooShort(10)));
        assert_eq!(verify_dongle(&version("0.8.1"), &config_body(0)), Err(VerifyError::ConfigVersion(0)));
        assert_eq!(verify_dongle(&version("0.8.1"), &config_body(0xFF)), Err(VerifyError::ConfigVersion(0xFF)));
    }

    #[test]
    fn factory_color_is_two_characters_from_a_complete_serial_response_only() {
        let mut response = [0u8; 63];
        response[..3].copy_from_slice(&[1, 19, 2]);
        assert_eq!(parse_color_code(&response), None);
        response[3..20].copy_from_slice(b"A12314ABCDE123456");
        assert_eq!(parse_color_code(&response).as_deref(), Some("14"));
        response[7..9].copy_from_slice(b"00");
        assert_eq!(parse_color_code(&response).as_deref(), Some("00"));
        response[7..9].copy_from_slice(b"Z3");
        assert_eq!(parse_color_code(&response).as_deref(), Some("Z3"));
        assert_eq!(parse_color_code(&response[..19]), None);
        response[2] = 1;
        assert_eq!(parse_color_code(&response), None);
        response[..3].copy_from_slice(&[1, 17, 2]);
        assert_eq!(parse_color_code(&response), None);
        assert!(check_ui_get(0x81).is_err());
        assert!(check_ui_set(0x80, &READ_SERIAL_NUMBER).is_err());
    }

    #[test]
    fn color_probe_requires_a_native_connected_and_idle_pairing() {
        let mut payload = [0u8; 63];
        payload[2..4].copy_from_slice(&[1, 7]);
        payload[16..20].copy_from_slice(&[b'P', 1, 4, 0]);
        payload[20..26].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
        let target = |data: &[u8]| color_target(&parse_extended_status(data).unwrap());
        assert_eq!(target(&payload), Some([1, 2, 3, 4, 5, 6]));
        assert!(target(&payload[..16]).is_none());
        payload[51] = 1;
        assert!(target(&payload).is_none());
        payload[51] = 0;
        for flags in [0, 3, 5, 11, 13] {
            payload[3] = flags;
            assert!(target(&payload).is_none());
        }
    }

    #[test]
    fn pairing_management_is_addressed_and_requires_current_link_state() {
        use PairingAction::*;
        let live = [1, 2, 3, 4, 5, 6];
        let other = [2, 3, 4, 5, 6, 7];
        let mut payload = [0; 63];
        payload[2] = 1;
        payload[3] = 1;
        assert!(parse_extended_status(&payload).unwrap().pairings.is_none());
        payload[16..20].copy_from_slice(&[b'P', 1, 4, 2]);
        payload[20..26].copy_from_slice(&live);
        payload[26..32].copy_from_slice(&other);
        payload[32..38].copy_from_slice(&live);
        payload[50] = 255;
        let info = parse_extended_status(&payload).unwrap().pairings.unwrap();
        assert_eq!(info.saved, [other, live]);
        assert_eq!(info.active, Some(live));
        assert_eq!(info.command(Remove, other).unwrap(), [6, 68, 83, 53, 80, 2, 2, 3, 4, 5, 6, 7, 255]);
        assert_eq!(info.command(Disconnect, live).unwrap()[5], 1);
        assert_eq!(info.command(Unpair, live).unwrap()[5], 3);
        assert!(info.command(Remove, live).is_none());
        assert!(info.command(Disconnect, other).is_none());
        assert!(info.command(Unpair, other).is_none());
        assert!(info.command(Remove, [9; 6]).is_none());

        let mut after = info.clone();
        after.generation = 0;
        after.busy = true;
        assert!(after.command(Unpair, live).is_none());
        assert!(after.accepted(&info, Disconnect, live));
        assert!(!after.accepted(&info, Unpair, live));
        after.saved.pop();
        assert!(after.accepted(&info, Unpair, live));
        assert!(!after.accepted(&info, Disconnect, live));
        after.saved = vec![live];
        after.busy = false;
        assert!(after.accepted(&info, Remove, other));
        assert!(Pairings::parse(&payload[..51], true).is_none());
        assert!(Pairings::parse(&payload, false).is_none());
        payload[19] = 5;
        assert!(Pairings::parse(&payload, true).is_none());
        payload[19] = 2;
        payload[26..32].copy_from_slice(&live);
        assert!(Pairings::parse(&payload, true).is_none());
    }

    #[test]
    fn parses_extended_status() {
        let mut payload = [0u8; 63];
        payload[..12].copy_from_slice(&[0xC4, 0x81, 1, 0x0B, 7, 1, 0x50, 0, 1, 28, 3, 0]);
        let status = parse_extended_status(&payload).expect("extended");
        assert_eq!(status.status_version, 1);
        assert_eq!(status.source, StatusSource::Extended);
        assert_eq!(status.rssi, Some(-60));
        assert_eq!(status.audio, Some(AudioStatus { mic_active: true, speaker_active: false }));
        assert_eq!(
            status.link,
            Some(LinkStatus { controller_connected: true, real_edge: true, presented_edge: false, emulated: true })
        );
        assert_eq!(
            status.battery,
            Some(BatteryStatus { level: 7, percent: 70, power_state: 1, charging: true, full: false, error: false })
        );
        assert_eq!(status.plug, Some(PlugStatus { headphones: false, mic: false, usb_power: true, dock: true }));
        assert_eq!(status.runtime, Some(RuntimeStatus { mode: 0, parts: 1, lease_seconds: 28, generation: 3 }));
    }

    #[test]
    fn bt_disconnect_does_not_report_the_placeholder_as_a_full_battery() {
        let status = parse_extended_status(&[0, 0x80, 1, 0, 9, 2, 0x18, 0xFF, 0, 0, 3, 0]).unwrap();
        assert!(!status.link.unwrap().controller_connected);
        assert_eq!((status.battery, status.plug, status.rssi), (None, None, None));
        assert_eq!(status.runtime.unwrap().generation, 3);
    }

    #[test]
    fn extended_status_needs_version_and_length() {
        // Older firmware: two bytes, Windows pads the rest of the buffer with zeros.
        let mut legacy = [0u8; 63];
        legacy[0] = 0xC4;
        legacy[1] = 0x80;
        assert_eq!(parse_extended_status(&legacy), None);
        assert_eq!(parse_extended_status(&[0xC4, 0x80]), None);
        assert_eq!(parse_extended_status(&[0xC4, 0x80, 1, 1, 5, 0, 0, 0xFF, 0, 0, 0]), None);
    }

    #[test]
    fn full_and_error_power_states() {
        let full = battery_from(9, POWER_FULL);
        assert_eq!((full.percent, full.full, full.charging, full.error), (100, true, false, false));
        for state in [0x0A, 0x0B, 0x0F] {
            assert!(battery_from(5, state).error);
        }
        assert_eq!(battery_from(0x0F, POWER_DISCHARGING).level, 10, "clamped");
    }

    #[test]
    fn parses_legacy_two_byte_status_with_input_report() {
        let mut input = vec![0u8; 63];
        input[52] = 0x14; // charging (high nibble 1), level 4
        input[53] = 0x41; // headphones + dock
        let status = parse_legacy_status(&[0xC4, 0x80], Some(&input));
        assert_eq!(status.status_version, 0);
        assert_eq!(status.source, StatusSource::LegacyInput);
        assert_eq!(status.rssi, Some(-60));
        assert_eq!(status.audio, Some(AudioStatus { mic_active: false, speaker_active: false }));
        assert_eq!(status.battery.map(|b| (b.percent, b.charging)), Some((40, true)));
        assert_eq!(status.plug.map(|p| (p.headphones, p.dock, p.usb_power)), Some((true, true, false)));
        assert_eq!(status.link, None);
        assert_eq!(status.runtime, None);
    }

    #[test]
    fn legacy_status_without_input_report() {
        let status = parse_legacy_status(&[0x05, 0x00], None);
        assert_eq!(status.rssi, None, "positive RSSI is invalid");
        assert_eq!(status.audio, None, "audio byte without the valid bit");
        assert_eq!(status.battery, None);
        assert_eq!(parse_legacy_status(&[0xC4, 0x80], Some(&[0; 20])).battery, None, "short input report");
    }

    #[test]
    fn status_serializes_in_camel_case() {
        let status = parse_legacy_status(&[0xC4, 0x80], None);
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["source"], "legacyInput");
        assert_eq!(json["statusVersion"], 0);
    }

    #[test]
    fn remap_sections_are_marked_and_fit_one_runtime_command() {
        let mut bytes = [27; REMAP_REPORT_SIZE];
        bytes[36] = 0xa1;
        bytes[44] = 19;
        bytes[45..53].fill(95);
        bytes[53] = 0x80;
        bytes[54] = 0xa2;
        let encoded = RuntimeCommand::SetRemap(remap_report(&bytes).unwrap()).encode().unwrap();
        assert_eq!(encoded[0], 0x41);
        assert_eq!(&encoded[1..56], &bytes);
        assert_eq!(&encoded[56..], &[0; 7]);
        assert_eq!(remap_report(&bytes[..37]).unwrap()[54], 0);
        for (index, bad) in [(36, 0), (54, 0), (28, 28), (44, 28), (45, 9), (52, 101)] {
            let mut invalid = bytes;
            invalid[index] = bad;
            assert!(remap_report(&invalid).is_err());
        }
    }

    #[test]
    fn encodes_runtime_commands() {
        let mode = RuntimeCommand::SetMode(RuntimeMode::DualSense).encode().unwrap();
        assert_eq!(&mode[..3], &[0x40, 0x00, 0x00]);
        assert_eq!(RuntimeCommand::SetMode(RuntimeMode::NoOverride).encode().unwrap()[1], 0xFF);
        assert_eq!(RuntimeCommand::SetMode(RuntimeMode::DualSenseEdge).encode().unwrap()[1], 0x01);

        let mut table = [0u8; 28];
        table.iter_mut().enumerate().for_each(|(i, b)| *b = i as u8);
        table[8] = 9;
        let remap = RuntimeCommand::SetRemap(remap_report(&table).unwrap()).encode().unwrap();
        assert_eq!(remap[0], 0x41);
        assert_eq!(&remap[1..29], &table);
        assert!(remap[29..].iter().all(|&b| b == 0));

        let slot = [12, 13, 0, 0x04, 0x2B, 0, 0x04];
        let shortcuts = RuntimeCommand::SetShortcuts { first: 8, slots: vec![slot] }.encode().unwrap();
        assert_eq!(&shortcuts[..10], &[0x42, 8, 1, 12, 13, 0, 0x04, 0x2B, 0, 0x04]);
        let eight = RuntimeCommand::SetShortcuts { first: 0, slots: vec![slot; 8] }.encode().unwrap();
        assert_eq!(eight[2], 8);
        assert_eq!(&eight[3 + 7 * 7..3 + 8 * 7], &slot);

        assert_eq!(RuntimeCommand::Keepalive.encode().unwrap()[..2], [0x43, 0]);
        assert_eq!(RuntimeCommand::Clear(RUNTIME_PART_REMAP).encode().unwrap()[..2], [0x44, 0x02]);
    }

    #[test]
    fn rejects_bad_shortcut_overlays() {
        let slot = [0xFF; 7];
        assert_eq!(
            RuntimeCommand::SetShortcuts { first: 0, slots: vec![slot; 9] }.encode(),
            Err(EncodeError::TooManySlots(9))
        );
        assert_eq!(
            RuntimeCommand::SetShortcuts { first: 5, slots: vec![slot; 5] }.encode(),
            Err(EncodeError::SlotOutOfRange { first: 5, count: 5 })
        );
    }

    #[test]
    fn identity_commands_reenumerate() {
        assert!(RuntimeCommand::SetMode(RuntimeMode::DualSense).may_reenumerate());
        assert!(RuntimeCommand::Clear(0).may_reenumerate());
        assert!(RuntimeCommand::Clear(RUNTIME_PART_IDENTITY).may_reenumerate());
        assert!(!RuntimeCommand::Clear(RUNTIME_PART_REMAP).may_reenumerate());
        assert!(!RuntimeCommand::Keepalive.may_reenumerate());
    }
}
