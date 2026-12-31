//! Warns when Windows could not reserve USB resources next to the controller.
//!
//! A host controller has a limited number of endpoints and periodic slots. When
//! they run out, buttons can keep working while the speaker, microphone and
//! haptics stay silent, because those open their isochronous endpoints later.
//! The dongle cannot tell: the host reserves first and, when that fails, never
//! sends the request. So this asks Windows, two ways:
//! - the notification behind Windows' own "Not enough USB controller resources"
//!   popup;
//! - devices that failed to start with `STATUS_INSUFFICIENT_RESOURCES`.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::device::protocol::{SONY_VENDOR_ID, SUPPORTED_PRODUCT_IDS};

#[cfg(windows)]
#[path = "usb_health/windows.rs"]
mod platform;

pub const EVENT_USB_WARNING: &str = "ds5://usb-warning";
const SCAN_INTERVAL: Duration = Duration::from_secs(10);
/// Lets a device that is still enumerating reach its final state, and folds a
/// burst of notifications into one.
const SETTLE: Duration = Duration::from_secs(2);

/// One present USB device node, as Windows describes it.
#[derive(Debug, Clone, Default)]
struct Node {
    instance: String,
    /// `PCIROOT(0)#…#USBROOT(0)#USB(10)#USB(4)#USBMI(1)`
    location: String,
    name: String,
    hub: bool,
    /// Failed to start with `STATUS_INSUFFICIENT_RESOURCES`.
    failed: bool,
}

/// Windows refused an allocation; the location of the hub that reported it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Refusal {
    location: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbDevice {
    #[serde(skip)]
    instance: String,
    #[serde(skip)]
    port: String,
    name: String,
    /// A DualSense, or the dongle presenting one.
    gamepad: bool,
    failed: bool,
}

/// The devices sharing the exhausted host controller with the gamepad.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsbWarning {
    devices: Vec<UsbDevice>,
}

#[derive(Debug)]
struct Host {
    key: String,
    devices: Vec<UsbDevice>,
}

impl Host {
    fn has_gamepad(&self) -> bool {
        self.devices.iter().any(|device| device.gamepad)
    }

    fn instances(&self) -> Vec<String> {
        self.devices.iter().map(|device| device.instance.clone()).collect()
    }
}

/// The host controller part of a location path. USB 2 and USB 3 ports of one
/// controller share it.
fn host_key(location: &str) -> &str {
    location.find("#USB(").map_or(location, |end| &location[..end])
}

fn is_gamepad(instance: &str) -> bool {
    let instance = instance.to_ascii_uppercase();
    SUPPORTED_PRODUCT_IDS
        .iter()
        .any(|pid| instance.starts_with(&format!(r"USB\VID_{SONY_VENDOR_ID:04X}&PID_{pid:04X}")))
}

/// Groups device nodes by host controller. Hubs are left out, and a failed
/// function (`&MI_nn`) counts for the device it belongs to.
fn group(nodes: &[Node]) -> Vec<Host> {
    let mut hosts: Vec<Host> = Vec::new();
    for node in nodes.iter().filter(|n| !n.hub && n.location.contains("#USB(") && !n.location.contains("#USBMI(")) {
        let key = host_key(&node.location);
        let index = hosts.iter().position(|host| host.key == key).unwrap_or_else(|| {
            hosts.push(Host { key: key.into(), devices: Vec::new() });
            hosts.len() - 1
        });
        let function = format!("{}#USBMI(", node.location);
        hosts[index].devices.push(UsbDevice {
            instance: node.instance.clone(),
            port: node.location.clone(),
            name: node.name.clone(),
            gamepad: is_gamepad(&node.instance),
            failed: node.failed || nodes.iter().any(|n| n.failed && n.location.starts_with(&function)),
        });
    }
    for host in &mut hosts {
        host.devices.sort_by(|a, b| (!a.gamepad, &a.port).cmp(&(!b.gamepad, &b.port)));
    }
    hosts
}

/// Decides what to show and what is new.
#[derive(Debug, Default)]
struct Monitor {
    /// Hosts that refused an allocation, with the devices they had then.
    refused: HashMap<String, Vec<String>>,
    /// Failed devices already announced.
    announced: HashSet<String>,
}

impl Monitor {
    /// The current warning, and whether something new should be announced.
    fn update(&mut self, hosts: &[Host], refusals: &[Refusal]) -> (Option<UsbWarning>, bool) {
        let mut announce = false;
        // A refusal is an event, not a state. It stands until a device on that
        // host comes or goes, which is also how the user fixes it.
        self.refused.retain(|key, devices| {
            hosts.iter().any(|host| host.key == *key && host.has_gamepad() && host.instances() == *devices)
        });
        self.announced.retain(|id| hosts.iter().flat_map(|h| &h.devices).any(|d| d.failed && d.instance == *id));

        let mut devices = Vec::new();
        for host in hosts.iter().filter(|host| host.has_gamepad()) {
            // Without a location it cannot be ruled out that it was this host.
            if refusals.iter().any(|r| r.location.as_deref().is_none_or(|at| host_key(at) == host.key)) {
                announce |= self.refused.insert(host.key.clone(), host.instances()).is_none();
            }
            for failed in host.devices.iter().filter(|device| device.failed) {
                announce |= self.announced.insert(failed.instance.clone());
            }
            if self.refused.contains_key(&host.key) || host.devices.iter().any(|device| device.failed) {
                devices.extend(host.devices.iter().cloned());
            }
        }
        ((!devices.is_empty()).then_some(UsbWarning { devices }), announce)
    }
}

/// The last warning, for a webview that loads later.
#[derive(Default)]
pub struct UsbHealth(Mutex<Option<UsbWarning>>);

impl UsbHealth {
    pub fn current(&self) -> Option<UsbWarning> {
        self.0.lock().ok().and_then(|warning| warning.clone())
    }
}

pub fn start(app: AppHandle) {
    let spawned = thread::Builder::new().name("usb-health".into()).spawn(move || {
        // Kept here so a failed subscription leaves the periodic scan running.
        let (refusals, events) = mpsc::channel();
        platform::subscribe(refusals.clone());
        let mut monitor = Monitor::default();
        loop {
            let mut pending = Vec::new();
            match events.recv_timeout(SCAN_INTERVAL) {
                Ok(refusal) => {
                    thread::sleep(SETTLE);
                    pending.push(refusal);
                    pending.extend(events.try_iter());
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let Some(nodes) = platform::scan() else { continue };
            let (warning, announce) = monitor.update(&group(&nodes), &pending);
            publish(&app, warning, announce);
        }
    });
    if let Err(error) = spawned {
        log::warn!("USB monitor thread failed to start: {error}");
    }
}

fn publish(app: &AppHandle, warning: Option<UsbWarning>, announce: bool) {
    let changed = app.state::<UsbHealth>().0.lock().is_ok_and(|mut current| {
        let changed = *current != warning;
        current.clone_from(&warning);
        changed
    });
    if changed {
        if let Err(error) = app.emit(EVENT_USB_WARNING, &warning) {
            log::warn!("emit failed: {error}");
        }
    }
    if announce {
        log::warn!("not enough USB controller resources: {warning:?}");
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn subscribe(_: std::sync::mpsc::Sender<super::Refusal>) {}

    pub fn scan() -> Option<Vec<super::Node>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST_A: &str = "PCIROOT(0)#PCI(0201)#USBROOT(0)";
    const HOST_B: &str = "PCIROOT(0)#PCI(0801)#USBROOT(0)";

    fn node(id: &str, location: String) -> Node {
        Node { instance: format!(r"USB\{id}\1"), location, name: id.into(), ..Default::default() }
    }

    fn edge(host: &str) -> Node {
        node("VID_054C&PID_0DF2", format!("{host}#USB(8)"))
    }

    fn puck(host: &str, failed: bool) -> Node {
        Node { failed, ..node("VID_28DE&PID_1304", format!("{host}#USB(7)")) }
    }

    fn refusal(location: Option<&str>) -> [Refusal; 1] {
        [Refusal { location: location.map(Into::into) }]
    }

    fn names(warning: &Option<UsbWarning>) -> Vec<(&str, bool)> {
        warning.iter().flat_map(|w| &w.devices).map(|d| (d.name.as_str(), d.failed)).collect()
    }

    #[test]
    fn devices_are_grouped_by_host_and_functions_count_for_their_device() {
        let hosts = group(&[
            Node { hub: true, ..node("VID_174C&PID_2074", format!("{HOST_A}#USB(10)")) },
            node("VID_373B&PID_11D9", format!("{HOST_A}#USB(10)#USB(4)")),
            edge(HOST_A),
            Node { failed: true, ..node("VID_054C&PID_0DF2&MI_00", format!("{HOST_A}#USB(8)#USBMI(0)")) },
            // Port 80 must not match port 8's functions.
            node("VID_0B05&PID_1BED", format!("{HOST_A}#USB(80)")),
            puck(HOST_B, false),
        ]);
        assert_eq!(hosts.len(), 2);
        let on_a: Vec<_> = hosts[0].devices.iter().map(|d| (d.name.as_str(), d.gamepad, d.failed)).collect();
        assert_eq!(
            on_a,
            [("VID_054C&PID_0DF2", true, true), ("VID_373B&PID_11D9", false, false), ("VID_0B05&PID_1BED", false, false)]
        );
        assert!(!hosts[1].has_gamepad());
    }

    #[test]
    fn a_failed_neighbour_is_announced_once_until_it_recovers() {
        let mut monitor = Monitor::default();
        assert_eq!(monitor.update(&group(&[edge(HOST_A), puck(HOST_A, false)]), &[]), (None, false));

        let failed = group(&[edge(HOST_A), puck(HOST_A, true)]);
        let (warning, announce) = monitor.update(&failed, &[]);
        assert!(announce);
        assert_eq!(names(&warning), [("VID_054C&PID_0DF2", false), ("VID_28DE&PID_1304", true)]);
        assert_eq!(monitor.update(&failed, &[]), (warning, false), "still shown, not repeated");

        // The gamepad turns off and on: nothing new happened to the neighbour.
        assert_eq!(monitor.update(&group(&[puck(HOST_A, true)]), &[]), (None, false));
        assert!(!monitor.update(&failed, &[]).1);

        assert_eq!(monitor.update(&group(&[edge(HOST_A), puck(HOST_B, false)]), &[]), (None, false));
        assert!(monitor.update(&failed, &[]).1, "a new failure");
    }

    #[test]
    fn a_failure_on_another_host_is_not_ours() {
        let hosts = group(&[edge(HOST_A), puck(HOST_B, true)]);
        assert_eq!(Monitor::default().update(&hosts, &refusal(Some(HOST_B))), (None, false));
        assert_eq!(Monitor::default().update(&group(&[puck(HOST_B, true)]), &refusal(None)), (None, false));
    }

    #[test]
    fn a_refusal_stands_until_the_devices_on_that_host_change() {
        let mut monitor = Monitor::default();
        let shared = group(&[edge(HOST_A), puck(HOST_A, false)]);
        // No device failed: only the audio endpoints were refused.
        let hub = format!("{HOST_A}#USB(10)");
        let (warning, announce) = monitor.update(&shared, &refusal(Some(&hub)));
        assert!(announce && warning.is_some());
        assert_eq!(monitor.update(&shared, &[]), (warning.clone(), false));
        // A game retrying its audio stream is refused again.
        assert_eq!(monitor.update(&shared, &refusal(None)), (warning, false));

        let moved = group(&[edge(HOST_A), puck(HOST_B, false)]);
        assert_eq!(monitor.update(&moved, &[]), (None, false));
        assert!(monitor.update(&shared, &refusal(None)).1);
    }

    #[test]
    fn the_webview_gets_no_instance_ids() {
        let (warning, _) = Monitor::default().update(&group(&[edge(HOST_A)]), &refusal(None));
        assert_eq!(
            serde_json::to_value(warning).unwrap(),
            serde_json::json!({ "devices": [{ "name": "VID_054C&PID_0DF2", "gamepad": true, "failed": false }] })
        );
    }
}
