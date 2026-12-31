//! Debug builds only: `DS5_DEMO=<scenario>` replaces the dongle with one in
//! memory, at the level of its feature reports. Everything above runs the real
//! code, and no HID device is opened.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::hid::HidError;
use super::protocol::*;
use super::{DeviceEvent, DeviceInfo, Discovery, InputReport, Request, STATUS_INTERVAL};
use crate::model::buttons::ShortcutSlot;
use crate::model::config::Config;
use crate::model::remap::identity_remap;

pub const VARIABLE: &str = "DS5_DEMO";

struct Scenario {
    product_id: u16,
    firmware: &'static str,
    /// Bytes 0-11 of the status report.
    status: [u8; 12],
    connected: bool,
    /// Knows neither the extended status nor the later config fields.
    legacy: bool,
}

fn scenario(name: &str) -> Scenario {
    let status = |rssi: i8, audio: u8, link: u8, level: u8, power: u8, plug: u8, mode: u8, parts: u8, lease: u8| {
        [rssi as u8, 0x80 | audio, 1, 1 | link, level, power, plug, mode, parts, lease, 0, 0]
    };
    let base = Scenario {
        product_id: PID_DUALSENSE,
        firmware: env!("SUPPORTED_FIRMWARE"),
        status: status(-58, 0, 0, 8, 0, 0, 0xff, 0, 0),
        connected: true,
        legacy: false,
    };
    match name {
        "edge-charging" => Scenario {
            product_id: PID_DUALSENSE_EDGE,
            status: status(-66, 3, 2 | 4, 4, POWER_CHARGING, 0x13, 0xff, 0, 0),
            ..base
        },
        "edge-emulated" => Scenario { status: status(-71, 0, 2 | 8, 6, 0, 0, 0, 1, 27), ..base },
        "ds-low" => Scenario { status: status(-84, 0, 0, 1, 0, 0, 0xff, 0, 0), ..base },
        "ds-full-dock" => Scenario { status: status(-52, 0, 0, 10, POWER_FULL, 0x50, 0xff, 0, 0), ..base },
        "legacy" => {
            Scenario { firmware: "v0.7.4", status: [-63i8 as u8, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], legacy: true, ..base }
        }
        "disconnected" => Scenario { connected: false, ..base },
        _ => base,
    }
}

pub(super) struct Demo {
    requests: Receiver<Request>,
    discovery: Arc<Mutex<Discovery>>,
    emit: Box<dyn Fn(DeviceEvent) + Send>,
    scenario: Scenario,
    session: u64,
    config: [u8; 63],
    remap: [u8; 63],
    shortcuts: [u8; 63],
    active: Option<Address>,
    saved: Vec<Address>,
    generation: u8,
}

impl Demo {
    pub(super) fn new(
        requests: Receiver<Request>,
        discovery: Arc<Mutex<Discovery>>,
        emit: Box<dyn Fn(DeviceEvent) + Send>,
        name: &str,
    ) -> Self {
        let mut remap = [0u8; 63];
        remap[..REMAP_REPORT_SIZE].copy_from_slice(&identity_remap(REMAP_REPORT_SIZE));
        // The paddles act as Cross and Circle.
        (remap[25], remap[26]) = (9, 10);
        let mut shortcuts = [0u8; 63];
        // PS + Create: Win+PrtSc. PS + up / down: volume.
        let slots: [[u8; 7]; 3] =
            [[20, 16, 0, 0x08, 0x46, 0, 0], [20, 0, 2, 0xe9, 0, 0, 0], [20, 4, 2, 0xea, 0, 0, 0]];
        let empty = ShortcutSlot::DISABLED.to_bytes();
        for (slot, bytes) in shortcuts.chunks_exact_mut(7).enumerate() {
            bytes.copy_from_slice(slots.get(slot).unwrap_or(&empty));
        }
        let mut config = [0u8; 63];
        if let Ok(body) = Config::default().encode() {
            config[..body.len()].copy_from_slice(&body);
        }
        let own = [0x02, 0x31, 0x55, 0xbc, 0x0d, 0x47];
        Self {
            requests,
            discovery,
            emit,
            scenario: scenario(name),
            session: 0,
            config,
            remap,
            shortcuts,
            active: Some(own),
            saved: vec![[0x02, 0x48, 0x32, 0xad, 0xd3, 0x81], own, [0x02, 0xc7, 0xed, 0xb8, 0x25, 0x60]],
            generation: 1,
        }
    }

    fn status_report(&self) -> [u8; 63] {
        let mut report = [0u8; 63];
        report[..12].copy_from_slice(&self.scenario.status);
        if !self.scenario.legacy {
            report[12..16].copy_from_slice(&[0xd5, 1, 2, 1]);
            let pairings = &mut report[16..52];
            pairings[..4].copy_from_slice(&[b'P', 1, 4, self.saved.len() as u8]);
            pairings[4..10].copy_from_slice(&self.active.unwrap_or_default());
            for (slot, address) in self.saved.iter().enumerate() {
                pairings[10 + slot * 6..][..6].copy_from_slice(address);
            }
            pairings[34] = self.generation;
        }
        report
    }

    fn status(&self) -> DongleStatus {
        let report = self.status_report();
        parse_extended_status(&report).unwrap_or_else(|| {
            let mut status = parse_legacy_status(&report, None);
            status.battery = Some(battery_from(5, POWER_DISCHARGING));
            status
        })
    }

    fn publish(&self, info: Option<DeviceInfo>) {
        if let Ok(mut state) = self.discovery.lock() {
            state.current = info;
        }
    }

    fn connect(&mut self) {
        self.session += 1;
        let info = DeviceInfo {
            session: self.session,
            path: Default::default(),
            product_id: self.scenario.product_id,
            product_name: "Demo".into(),
            firmware_version: self.scenario.firmware.into(),
            status: Some(self.status()),
        };
        self.publish(Some(info.clone()));
        (self.emit)(DeviceEvent::Connected(info));
    }

    pub(super) fn run(mut self) {
        if self.scenario.connected {
            self.connect();
        }
        let mut next_status = Instant::now() + STATUS_INTERVAL;
        loop {
            match self.requests.recv_timeout(next_status.saturating_duration_since(Instant::now())) {
                Ok(request) => self.handle(request),
                Err(RecvTimeoutError::Timeout) => {
                    if self.scenario.connected {
                        (self.emit)(DeviceEvent::Status(self.status()));
                    }
                    next_status = Instant::now() + STATUS_INTERVAL;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn handle(&mut self, request: Request) {
        // About what a control transfer takes.
        std::thread::sleep(Duration::from_millis(25));
        if !self.scenario.connected {
            return super::refuse(request);
        }
        match request {
            Request::GetFeature(report, reply) => {
                let mut payload = match report {
                    REPORT_GET_CONFIG if self.scenario.legacy => {
                        let mut short = [0; 63];
                        short[..24].copy_from_slice(&self.config[..24]);
                        short.to_vec()
                    }
                    REPORT_GET_CONFIG => self.config.to_vec(),
                    REPORT_GET_VERSION => self.scenario.firmware.as_bytes().to_vec(),
                    REPORT_STATUS => self.status_report().to_vec(),
                    REPORT_BUTTON_REMAP => self.remap.to_vec(),
                    REPORT_BUTTON_SHORTCUT => self.shortcuts.to_vec(),
                    _ => return drop(reply.send(Err(HidError::Encode("not readable".into())))),
                };
                payload.insert(0, report);
                let _ = reply.send(Ok(payload));
            }
            Request::SetFeature(report, data, reply) => {
                let target = match report {
                    REPORT_BUTTON_REMAP => Some((&mut self.remap, &data[..])),
                    REPORT_BUTTON_SHORTCUT => Some((&mut self.shortcuts, &data[..])),
                    REPORT_SET_COMMAND if data.first() == Some(&CMD_UPDATE_CONFIG) => Some((&mut self.config, &data[1..])),
                    _ => None,
                };
                if let Some((stored, bytes)) = target {
                    let len = bytes.len().min(stored.len());
                    stored[..len].copy_from_slice(&bytes[..len]);
                }
                let _ = reply.send(Ok(()));
                if report == REPORT_SET_COMMAND && data.first() == Some(&CMD_RECONNECT_USB) {
                    self.publish(None);
                    (self.emit)(DeviceEvent::Disconnected { expected: true });
                    std::thread::sleep(Duration::from_millis(1300));
                    self.connect();
                }
            }
            Request::Pairing(_, action, address, reply) => {
                if matches!(action, PairingAction::Remove | PairingAction::Unpair) {
                    self.saved.retain(|saved| *saved != address);
                }
                self.generation = self.generation.wrapping_add(1);
                let _ = reply.send(Ok(()));
                (self.emit)(DeviceEvent::Status(self.status()));
            }
            // Holds Cross for a moment, so a capture has something to see.
            Request::StartInput => {
                for buttons in [0x28, 0x08] {
                    let mut data = vec![0u8; STATE_FORWARD_LEN];
                    data[..4].fill(128);
                    data[7] = buttons;
                    std::thread::sleep(Duration::from_millis(400));
                    (self.emit)(DeviceEvent::Input(InputReport { report_id: INPUT_REPORT_STATE, data }));
                }
            }
            Request::StopInput => {}
            Request::Runtime(_, reply) => drop(reply.send(Ok(()))),
            Request::Bootsel(_, _, reply) => drop(reply.send(Err(HidError::Encode("changed".into())))),
        }
    }
}
