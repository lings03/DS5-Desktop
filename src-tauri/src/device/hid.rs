//! HID handles in two states. A freshly opened interface is an
//! [`UnverifiedDevice`]: it can only issue the two GET_REPORTs needed to
//! identify it. Only [`UnverifiedDevice::verify`] can produce a
//! [`VerifiedDongle`], and only a `VerifiedDongle` has any method that sends a
//! SET_REPORT. A real DualSense on the same VID/PID therefore cannot receive a
//! write from this program, whatever the caller does.

use std::ffi::{CStr, CString};
use std::thread;
use std::time::Duration;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::protocol::{
    self, DongleStatus, NotAllowed, RuntimeCommand, VerifyError, FEATURE_PAYLOAD_LEN, FEATURE_REPORT_LEN,
    INPUT_REPORT_STATE, REPORT_GET_CONFIG, REPORT_GET_VERSION, REPORT_SET_COMMAND, REPORT_STATUS,
};

/// Same settling interval as the web client and config_tool.py: TinyUSB has
/// to dispatch a SET_REPORT before the next control transfer is meaningful.
pub const SET_REPORT_SETTLE: Duration = Duration::from_millis(50);
const LEGACY_INPUT_TIMEOUT_MS: i32 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HidError {
    /// The device stopped answering; treat it as gone.
    Io(String),
    NotAllowed(NotAllowed),
    NotCandidate,
    Encode(String),
}

impl std::fmt::Display for HidError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HidError::Io(message) => write!(f, "HID I/O error: {message}"),
            HidError::NotAllowed(reason) => write!(f, "{reason}"),
            HidError::NotCandidate => write!(f, "not a DS5Dongle gamepad interface"),
            HidError::Encode(message) => write!(f, "{message}"),
        }
    }
}

impl From<hidapi::HidError> for HidError {
    fn from(error: hidapi::HidError) -> Self {
        HidError::Io(error.to_string())
    }
}

/// Opened, not yet identified. Read-only by construction.
pub struct UnverifiedDevice {
    device: HidDevice,
    path: CString,
    product_id: u16,
    product_name: String,
}

#[derive(Debug)]
pub enum VerifyFailure {
    Io(HidError),
    NotDongle(VerifyError),
}

impl std::fmt::Display for VerifyFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerifyFailure::Io(error) => write!(f, "{error}"),
            VerifyFailure::NotDongle(error) => write!(f, "{error}"),
        }
    }
}

impl UnverifiedDevice {
    /// Opens `info` if, and only if, it is a candidate interface.
    pub fn open(api: &HidApi, info: &DeviceInfo) -> Result<Self, HidError> {
        if !protocol::is_candidate_interface(info.vendor_id(), info.product_id(), info.usage_page(), info.usage()) {
            return Err(HidError::NotCandidate);
        }
        let device = api.open_path(info.path())?;
        Ok(Self {
            device,
            path: info.path().to_owned(),
            product_id: info.product_id(),
            product_name: info.product_string().unwrap_or_default().to_owned(),
        })
    }

    /// GET 0xF8 and GET 0xF7, then [`protocol::verify_dongle`]. On failure the
    /// handle is dropped (closed) here.
    pub fn verify(self) -> Result<VerifiedDongle, VerifyFailure> {
        let version = get_feature_payload(&self.device, REPORT_GET_VERSION).map_err(VerifyFailure::Io)?;
        let config = get_feature_payload(&self.device, REPORT_GET_CONFIG).map_err(VerifyFailure::Io)?;
        let firmware_version = protocol::verify_dongle(&version, &config).map_err(VerifyFailure::NotDongle)?;
        Ok(VerifiedDongle {
            device: self.device,
            path: self.path,
            product_id: self.product_id,
            product_name: self.product_name,
            firmware_version,
        })
    }
}

/// A handle that answered like a DS5Dongle. The only type that can write.
pub struct VerifiedDongle {
    device: HidDevice,
    path: CString,
    product_id: u16,
    product_name: String,
    firmware_version: String,
}

impl VerifiedDongle {
    pub fn path(&self) -> &CStr {
        &self.path
    }

    pub fn product_id(&self) -> u16 {
        self.product_id
    }

    pub fn product_name(&self) -> &str {
        &self.product_name
    }

    pub fn firmware_version(&self) -> &str {
        &self.firmware_version
    }

    /// Cheap liveness check (GET 0xF8), used to tell "this report failed"
    /// apart from "the device is gone".
    pub fn probe(&self) -> Result<(), HidError> {
        get_feature_payload(&self.device, REPORT_GET_VERSION).map(|_| ())
    }

    /// GET_REPORT on behalf of the webview, allow-listed. Returns the report
    /// id followed by the payload, as WebHID does.
    pub fn get_feature_for_webview(&self, report_id: u8) -> Result<Vec<u8>, HidError> {
        protocol::check_webview_get(report_id).map_err(HidError::NotAllowed)?;
        let mut report = vec![report_id];
        report.extend(get_feature_payload(&self.device, report_id)?);
        Ok(report)
    }

    /// SET_REPORT on behalf of the webview, allow-listed. `payload` excludes
    /// the report id and is zero padded to the declared 63 bytes.
    pub fn set_feature_for_webview(&self, report_id: u8, payload: &[u8]) -> Result<(), HidError> {
        protocol::check_webview_set(report_id, payload).map_err(HidError::NotAllowed)?;
        self.set_feature(report_id, payload)
    }

    /// Runtime-profile command (0xF6 function ids 0x40-0x44).
    pub fn send_runtime(&self, command: &RuntimeCommand) -> Result<(), HidError> {
        let payload = command.encode().map_err(|e| HidError::Encode(e.to_string()))?;
        self.set_feature(REPORT_SET_COMMAND, &payload)
    }

    /// Validate the address on this handle, then verify the firmware accepted
    /// the command before it tears down Bluetooth (which can also hide USB).
    pub fn manage_pairing(&self, action: protocol::PairingAction, address: protocol::Address) -> Result<DongleStatus, HidError> {
        let changed = || HidError::Encode("pairingChanged".into());
        let before = self.read_status()?.pairings.ok_or_else(changed)?;
        let command = before.command(action, address).ok_or_else(changed)?;
        self.set_feature(REPORT_SET_COMMAND, &command)?;
        let status = self.read_status()?;
        if !status.pairings.as_ref().is_some_and(|next| next.accepted(&before, action, address)) {
            return Err(HidError::Encode("pairingFailed".into()));
        }
        Ok(status)
    }

    /// Fixed read-only diagnostic. Never forward a caller-supplied test command or
    /// expose the serial to the webview. Other programs can also use the channel.
    pub fn read_color_code(&self, status: &DongleStatus) -> Option<String> {
        let target = protocol::color_target(status)?;
        self.set_feature(0x80, &protocol::READ_SERIAL_NUMBER).ok()?;
        for attempt in 0..3 {
            let data = get_feature_payload(&self.device, 0x81).ok()?;
            if data.get(..2)? != protocol::READ_SERIAL_NUMBER {
                return None;
            }
            if let Some(code) = protocol::parse_color_code(&data) {
                let current = self.read_status().ok()?;
                return (protocol::color_target(&current) == Some(target)).then_some(code);
            }
            if !matches!(data.get(2), Some(0 | 1)) || attempt == 2 {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        None
    }

    /// Re-read the capability on this exact handle before sending the tagged command.
    pub fn reboot_bootsel(&self, board: u8) -> Result<(), HidError> {
        let status = get_feature_payload(&self.device, REPORT_STATUS)?;
        let expected = protocol::UpdateInfo { board, can_reboot: true };
        if protocol::UpdateInfo::parse(&status) != Some(expected) || !matches!(board, 1..=3) {
            return Err(HidError::Encode("incompatible".into()));
        }
        self.set_feature(REPORT_SET_COMMAND, &[protocol::CMD_REBOOT_BOOTSEL, b'D', b'S', b'5', b'U', board])
    }

    /// Battery, link and runtime state: one GET 0xF9 on current firmware; on
    /// firmware without the extended layout, one input report on top.
    pub fn read_status(&self) -> Result<DongleStatus, HidError> {
        let status = get_feature_payload(&self.device, REPORT_STATUS)?;
        if let Some(extended) = protocol::parse_extended_status(&status) {
            return Ok(extended);
        }
        let mut buffer = [0; FEATURE_REPORT_LEN];
        let input = self.read_state_report(&mut buffer, LEGACY_INPUT_TIMEOUT_MS)?;
        Ok(protocol::parse_legacy_status(&status, input))
    }

    /// One input report 0x01 payload (without the id), or `None` on timeout.
    pub fn read_state_report<'a>(
        &self,
        buffer: &'a mut [u8; FEATURE_REPORT_LEN],
        timeout_ms: i32,
    ) -> Result<Option<&'a [u8]>, HidError> {
        let len = self.device.read_timeout(buffer, timeout_ms)?;
        if len < 2 || buffer[0] != INPUT_REPORT_STATE {
            return Ok(None);
        }
        Ok(Some(&buffer[1..len]))
    }

    fn set_feature(&self, report_id: u8, payload: &[u8]) -> Result<(), HidError> {
        let mut report = [0u8; FEATURE_REPORT_LEN];
        report[0] = report_id;
        let len = payload.len().min(FEATURE_PAYLOAD_LEN);
        report[1..1 + len].copy_from_slice(&payload[..len]);
        self.device.send_feature_report(&report)?;
        thread::sleep(SET_REPORT_SETTLE);
        Ok(())
    }
}

/// GET_REPORT with a full-length buffer (Windows insists on the declared
/// length). Returns the payload without the report id.
fn get_feature_payload(device: &HidDevice, report_id: u8) -> Result<Vec<u8>, HidError> {
    let mut buffer = [0u8; FEATURE_REPORT_LEN];
    buffer[0] = report_id;
    let len = device.get_feature_report(&mut buffer)?.min(FEATURE_REPORT_LEN);
    // hidapi returns the report id in byte 0, followed by the payload.
    Ok(if len > 1 { buffer[1..len].to_vec() } else { Vec::new() })
}

#[test]
#[ignore = "reads the factory color code on one connected, verified native dongle"]
fn live_controller_color() {
    let api = HidApi::new().unwrap();
    let mut dongles = api.device_list().filter_map(|info| {
        UnverifiedDevice::open(&api, info).ok()?.verify().ok()
    });
    let dongle = dongles.next().expect("no verified dongle");
    assert!(dongles.next().is_none(), "more than one dongle");
    let status = dongle.read_status().unwrap();
    let link = status.link.unwrap();
    println!("connected={} edge={} emulated={}", link.controller_connected, link.real_edge, link.emulated);
    let code = dongle.read_color_code(&status).expect("no matching serial response");
    println!("factory color code={code}");
}
