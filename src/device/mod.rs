//! Device backend: one worker thread owns hidapi and the dongle handle.
//! Everything else talks to it through [`DeviceManager`] (requests over a
//! channel) and hears from it through [`DeviceEvent`]s.
//!
//! Loop, per iteration:
//! - no device: every [`DISCOVERY_INTERVAL`], enumerate candidate interfaces,
//!   open, verify (GET only), then report `Connected`;
//! - device open: serve requests, poll status every [`STATUS_INTERVAL`], and
//!   while an input stream is requested forward button and stick changes;
//! - any I/O error closes the handle and reports `Disconnected`.
//!
//! The per-game profile engine (`crate::profiles`) sends runtime-profile
//! commands and the keepalive as [`Request::Runtime`] (see
//! [`DeviceManager::runtime`]), over this same verified handle.

#[cfg(debug_assertions)]
mod demo;
pub mod hid;
pub mod protocol;

use std::collections::HashMap;
use std::ffi::CString;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::HidApi;
use serde::Serialize;

use hid::{HidError, UnverifiedDevice, VerifiedDongle, VerifyFailure};
use protocol::{
    DongleStatus, RuntimeCommand, STATE_BUTTON_BYTES, STATE_FORWARD_LEN, STICK_TRIGGER_PRESS, SUPPORTED_PRODUCT_IDS,
};

pub const DISCOVERY_INTERVAL: Duration = Duration::from_millis(1500);
pub const STATUS_INTERVAL: Duration = Duration::from_secs(2);
/// An input stream nobody renewed for this long is stopped.
pub const INPUT_STREAM_LEASE: Duration = Duration::from_secs(30);
/// At most ~60 forwarded input reports per second.
pub const INPUT_FORWARD_MIN_INTERVAL: Duration = Duration::from_millis(16);
const INPUT_READ_TIMEOUT_MS: i32 = 8;
/// A reconnect / identity change re-enumerates within a second or two (longer
/// the first time Windows sees an identity).
pub const REENUMERATION_WINDOW: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub session: u64,
    #[serde(skip)]
    pub path: CString,
    pub product_id: u16,
    pub product_name: String,
    pub firmware_version: String,
    pub status: Option<DongleStatus>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputReport {
    pub report_id: u8,
    /// First bytes of `USBGetStateData` (sticks, triggers, buttons 7-9).
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum DeviceEvent {
    Connected(DeviceInfo),
    Disconnected { expected: bool },
    Status(DongleStatus),
    Input(InputReport),
}

type Reply<T> = Sender<Result<T, HidError>>;

pub enum Request {
    Bootsel(u64, u8, Reply<()>),
    Pairing(u64, protocol::PairingAction, protocol::Address, Reply<()>),
    GetFeature(u8, Reply<Vec<u8>>),
    SetFeature(u8, Vec<u8>, Reply<()>),
    StartInput,
    StopInput,
    Runtime(RuntimeCommand, Reply<()>),
}

#[derive(Clone)]
pub struct DeviceManager {
    requests: Sender<Request>,
    discovery: Arc<Mutex<Discovery>>,
}

#[derive(Default)]
struct Discovery {
    current: Option<DeviceInfo>,
    // First and latest consecutive successful scans with no supported HID.
    empty: Option<(Instant, Instant)>,
}

impl Discovery {
    fn observe(&mut self, empty: bool, now: Instant) {
        self.empty = empty.then(|| {
            let since = self.empty.filter(|&(_, last)| now.duration_since(last) <= DISCOVERY_INTERVAL * 2)
                .map_or(now, |(since, _)| since);
            (since, now)
        });
    }

    fn confirmed_idle(&self, now: Instant) -> bool {
        self.current.is_none() && self.empty.is_some_and(|(since, last)| {
            last.duration_since(since) >= REENUMERATION_WINDOW && now.duration_since(last) <= DISCOVERY_INTERVAL * 2
        })
    }
}

pub const NOT_CONNECTED: &str = "no DS5Dongle connected";

impl DeviceManager {
    pub fn start(emit: impl Fn(DeviceEvent) + Send + 'static) -> Self {
        let (requests, receiver) = mpsc::channel();
        let discovery = Arc::new(Mutex::new(Discovery::default()));
        let worker_discovery = Arc::clone(&discovery);
        #[cfg(debug_assertions)]
        if let Ok(scenario) = std::env::var(demo::VARIABLE) {
            let demo = demo::Demo::new(receiver, worker_discovery, Box::new(emit), &scenario);
            thread::Builder::new().name("ds5-demo".into()).spawn(move || demo.run()).expect("spawn demo dongle");
            return Self { requests, discovery };
        }
        thread::Builder::new()
            .name("ds5-device".into())
            .spawn(move || Worker::new(receiver, worker_discovery, Box::new(emit)).run())
            .expect("spawn device worker");
        Self { requests, discovery }
    }

    /// `serve` plays the worker and the dongle, and can replace the connection.
    #[cfg(test)]
    pub fn fake(
        connected: DeviceInfo,
        mut serve: impl FnMut(Request, &mut Option<DeviceInfo>) + Send + 'static,
    ) -> Self {
        let (requests, receiver) = mpsc::channel();
        let discovery = Arc::new(Mutex::new(Discovery { current: Some(connected), empty: None }));
        let state = Arc::clone(&discovery);
        thread::spawn(move || {
            for request in receiver {
                serve(request, &mut state.lock().unwrap().current);
            }
        });
        Self { requests, discovery }
    }

    /// The connected dongle and its last status, without a round trip.
    pub fn current(&self) -> Option<DeviceInfo> {
        self.discovery.lock().ok().and_then(|guard| guard.current.clone())
    }

    /// A missing handle can also mean startup, failed verification or USB re-enumeration.
    pub fn confirmed_idle(&self) -> bool {
        self.discovery.lock().is_ok_and(|state| state.confirmed_idle(Instant::now()))
    }

    pub fn get_feature(&self, report_id: u8) -> Result<Vec<u8>, String> {
        self.call(|reply| Request::GetFeature(report_id, reply))
    }

    pub fn set_feature(&self, report_id: u8, payload: Vec<u8>) -> Result<(), String> {
        self.call(|reply| Request::SetFeature(report_id, payload, reply))
    }

    /// Runtime-profile command for the profile engine. Not reachable from the
    /// interface: `set_feature` refuses 0xF6 0x40-0x44.
    pub fn runtime(&self, command: RuntimeCommand) -> Result<(), String> {
        self.call(|reply| Request::Runtime(command, reply))
    }

    pub fn reboot_bootsel(&self, session: u64, board: u8) -> Result<(), String> {
        self.call(|reply| Request::Bootsel(session, board, reply))
    }

    pub fn manage_pairing(&self, session: u64, action: protocol::PairingAction, address: protocol::Address) -> Result<(), String> {
        self.call(|reply| Request::Pairing(session, action, address, reply))
    }

    pub fn start_input(&self) {
        let _ = self.requests.send(Request::StartInput);
    }

    pub fn stop_input(&self) {
        let _ = self.requests.send(Request::StopInput);
    }

    /// Waits for the worker, so not for the UI thread.
    fn call<T>(&self, make: impl FnOnce(Reply<T>) -> Request) -> Result<T, String> {
        let (reply, response) = mpsc::channel();
        self.requests.send(make(reply)).map_err(|_| "device worker stopped".to_string())?;
        match response.recv() {
            Ok(result) => result.map_err(|e| e.to_string()),
            Err(_) => Err("device worker stopped".into()),
        }
    }
}

/// Backoff for interfaces that failed verification (a real DualSense, or a
/// dongle that was not ready yet), so they are not reopened in a tight loop.
#[derive(Default)]
pub struct Quarantine {
    entries: HashMap<CString, (Instant, u32)>,
}

pub const QUARANTINE_BASE: Duration = Duration::from_secs(5);
pub const QUARANTINE_MAX: Duration = Duration::from_secs(300);

impl Quarantine {
    pub fn blocks(&self, path: &CString, now: Instant) -> bool {
        self.entries.get(path).is_some_and(|(until, _)| now < *until)
    }

    pub fn fail(&mut self, path: CString, now: Instant) -> Duration {
        let failures = self.entries.get(&path).map_or(0, |(_, n)| *n);
        let delay = QUARANTINE_BASE
            .saturating_mul(1u32 << failures.min(10))
            .min(QUARANTINE_MAX);
        self.entries.insert(path, (now + delay, failures + 1));
        delay
    }

    /// Forget interfaces that are no longer present, so a re-plugged device
    /// starts with a clean slate.
    pub fn retain_present(&mut self, present: &[CString]) {
        self.entries.retain(|path, _| present.contains(path));
    }
}

struct Connection {
    session: u64,
    dongle: VerifiedDongle,
    next_status: Instant,
    input_until: Option<Instant>,
    last_forwarded: Option<CaptureState>,
    last_forward_at: Instant,
    expect_reenumeration_until: Option<Instant>,
    // One optional query per native Bluetooth connection, including failed attempts.
    color_probe: Option<(protocol::Address, Option<String>)>,
}

impl Connection {
    fn add_color(&mut self, status: &mut DongleStatus) {
        let Some(address) = protocol::color_target(status) else {
            self.color_probe = None;
            return;
        };
        if self.color_probe.as_ref().map(|p| p.0) != Some(address) {
            if self.input_until.is_some() || self.expect_reenumeration_until.is_some_and(|t| t > Instant::now()) {
                return;
            }
            self.color_probe = Some((address, self.dongle.read_color_code(status)));
        }
        if let (Some(list), Some((_, code))) = (&mut status.pairings, &self.color_probe) {
            list.color_code.clone_from(code);
        }
    }
}

struct Worker {
    requests: Receiver<Request>,
    discovery: Arc<Mutex<Discovery>>,
    emit: Box<dyn Fn(DeviceEvent) + Send>,
    quarantine: Quarantine,
}

enum Flow {
    Continue,
    Stop,
}

impl Worker {
    fn new(
        requests: Receiver<Request>,
        discovery: Arc<Mutex<Discovery>>,
        emit: Box<dyn Fn(DeviceEvent) + Send>,
    ) -> Self {
        Self { requests, discovery, emit, quarantine: Quarantine::default() }
    }

    fn run(mut self) {
        let mut api = loop {
            match HidApi::new() {
                Ok(api) => break api,
                Err(error) => {
                    log::error!("hidapi init failed: {error}");
                    if let Flow::Stop = self.idle_wait(Duration::from_secs(5)) {
                        return;
                    }
                }
            }
        };

        loop {
            let connection = match self.discover(&mut api) {
                Some(connection) => connection,
                None => match self.idle_wait(DISCOVERY_INTERVAL) {
                    Flow::Continue => continue,
                    Flow::Stop => return,
                },
            };
            if let Flow::Stop = self.serve(connection) {
                return;
            }
        }
    }

    /// Waits while no device is open, refusing device requests.
    fn idle_wait(&mut self, duration: Duration) -> Flow {
        let deadline = Instant::now() + duration;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Flow::Continue;
            }
            match self.requests.recv_timeout(left) {
                Ok(request) => refuse(request),
                Err(RecvTimeoutError::Timeout) => return Flow::Continue,
                Err(RecvTimeoutError::Disconnected) => return Flow::Stop,
            }
        }
    }

    fn discover(&mut self, api: &mut HidApi) -> Option<Connection> {
        if api.reset_devices().is_err() {
            if let Ok(mut state) = self.discovery.lock() {
                state.empty = None;
            }
            return None;
        }
        let mut complete = true;
        for product_id in SUPPORTED_PRODUCT_IDS {
            if let Err(error) = api.add_devices(protocol::SONY_VENDOR_ID, product_id) {
                complete = false;
                log::warn!("HID enumeration failed: {error}");
            }
        }
        // Count wired controllers and interfaces awaiting verification too.
        if let Ok(mut state) = self.discovery.lock() {
            state.observe(complete && api.device_list().next().is_none(), Instant::now());
        }

        let candidates: Vec<_> = api
            .device_list()
            .filter(|info| {
                protocol::is_candidate_interface(info.vendor_id(), info.product_id(), info.usage_page(), info.usage())
            })
            .cloned()
            .collect();
        let present: Vec<CString> = candidates.iter().map(|info| info.path().to_owned()).collect();
        self.quarantine.retain_present(&present);

        let now = Instant::now();
        for info in candidates {
            let path = info.path().to_owned();
            if self.quarantine.blocks(&path, now) {
                continue;
            }
            let verified = UnverifiedDevice::open(api, &info)
                .map_err(VerifyFailure::Io)
                .and_then(UnverifiedDevice::verify);
            match verified {
                Ok(dongle) => return Some(self.connect(dongle)),
                Err(failure) => {
                    let delay = self.quarantine.fail(path, now);
                    log::info!(
                        "skipping {:04X}:{:04X} {:?}: {failure} (retry in {}s)",
                        info.vendor_id(),
                        info.product_id(),
                        info.path(),
                        delay.as_secs()
                    );
                }
            }
        }
        None
    }

    fn connect(&mut self, dongle: VerifiedDongle) -> Connection {
        static NEXT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let session = NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let status = dongle.read_status().ok();
        let info = DeviceInfo {
            session,
            path: dongle.path().to_owned(),
            product_id: dongle.product_id(),
            product_name: dongle.product_name().to_owned(),
            firmware_version: dongle.firmware_version().to_owned(),
            status,
        };
        log::info!(
            "DS5Dongle {} connected as {:04X} ({:?})",
            info.firmware_version,
            info.product_id,
            dongle.path()
        );
        self.set_current(Some(info.clone()));
        (self.emit)(DeviceEvent::Connected(info));
        let now = Instant::now();
        Connection {
            session,
            dongle,
            next_status: now + STATUS_INTERVAL,
            input_until: None,
            last_forwarded: None,
            last_forward_at: now,
            expect_reenumeration_until: None,
            color_probe: None,
        }
    }

    /// Runs until the device goes away (`Continue`) or the app quits (`Stop`).
    fn serve(&mut self, mut connection: Connection) -> Flow {
        let outcome = loop {
            let now = Instant::now();
            if connection.input_until.is_some_and(|until| now >= until) {
                connection.input_until = None;
                connection.last_forwarded = None;
            }

            // Requests first; with an input stream running, poll without blocking.
            let request = if connection.input_until.is_some() {
                match self.requests.try_recv() {
                    Ok(request) => Some(request),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => break Ok(Flow::Stop),
                }
            } else {
                match self.requests.recv_timeout(connection.next_status.saturating_duration_since(now)) {
                    Ok(request) => Some(request),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break Ok(Flow::Stop),
                }
            };
            if let Some(request) = request {
                if let Err(error) = self.handle(&mut connection, request) {
                    // A report the firmware does not implement fails the same
                    // way as a vanished device; only a dead probe means gone.
                    if connection.dongle.probe().is_err() {
                        break Err(error);
                    }
                }
            }

            if connection.input_until.is_some() {
                if let Err(error) = self.forward_input(&mut connection) {
                    break Err(error);
                }
            }

            if Instant::now() >= connection.next_status {
                match connection.dongle.read_status() {
                    Ok(mut status) => {
                        connection.add_color(&mut status);
                        self.update_status(&status);
                        (self.emit)(DeviceEvent::Status(status));
                    }
                    Err(error) => {
                        if connection.dongle.probe().is_err() {
                            break Err(error);
                        }
                        log::warn!("status read failed: {error}");
                    }
                }
                connection.next_status = Instant::now() + STATUS_INTERVAL;
            }
        };

        let flow = match outcome {
            Ok(flow) => flow,
            Err(error) => {
                log::info!("DS5Dongle gone: {error}");
                Flow::Continue
            }
        };
        let expected = connection.expect_reenumeration_until.is_some_and(|until| Instant::now() < until);
        drop(connection);
        self.set_current(None);
        (self.emit)(DeviceEvent::Disconnected { expected });
        flow
    }

    /// Serves one request. An `Err` means the device is gone.
    fn handle(&mut self, connection: &mut Connection, request: Request) -> Result<(), HidError> {
        match request {
            Request::Pairing(session, action, address, reply) => {
                if session != connection.session || connection.input_until.is_some() {
                    return answer(reply, Err(HidError::Encode("pairingChanged".into())));
                }
                let result = connection.dongle.manage_pairing(action, address);
                // A deliberate Bluetooth disconnect need not re-enumerate.
                // Refresh promptly even if the wake configuration keeps USB up.
                connection.next_status = Instant::now() + Duration::from_millis(500);
                answer(reply, result.map(|status| {
                    self.update_status(&status);
                    (self.emit)(DeviceEvent::Status(status));
                }))
            }
            Request::Bootsel(session, board, reply) => {
                if session != connection.session || connection.input_until.is_some() {
                    return answer(reply, Err(HidError::Encode("changed".into())));
                }
                connection.expect_reenumeration_until = Some(Instant::now() + REENUMERATION_WINDOW);
                answer(reply, connection.dongle.reboot_bootsel(board))
            }
            Request::GetFeature(report_id, reply) => {
                let result = connection.dongle.get_feature_for_ui(report_id);
                answer(reply, result)
            }
            Request::SetFeature(report_id, payload, reply) => {
                let reenumerates = protocol::set_causes_reenumeration(report_id, &payload);
                let result = connection.dongle.set_feature_for_ui(report_id, &payload);
                if reenumerates && result.is_ok() {
                    connection.expect_reenumeration_until = Some(Instant::now() + REENUMERATION_WINDOW);
                }
                answer(reply, result)
            }
            Request::Runtime(command, reply) => {
                let result = connection.dongle.send_runtime(&command);
                if command.may_reenumerate() && result.is_ok() {
                    connection.expect_reenumeration_until = Some(Instant::now() + REENUMERATION_WINDOW);
                }
                answer(reply, result)
            }
            Request::StartInput => {
                if connection.input_until.is_none() {
                    connection.last_forwarded = None;
                }
                connection.input_until = Some(Instant::now() + INPUT_STREAM_LEASE);
                Ok(())
            }
            Request::StopInput => {
                connection.input_until = None;
                connection.last_forwarded = None;
                Ok(())
            }
        }
    }

    fn forward_input(&mut self, connection: &mut Connection) -> Result<(), HidError> {
        // Inspect up to 1 kHz on the stack. Only forwarded changes need an owned payload.
        let mut buffer = [0; protocol::FEATURE_REPORT_LEN];
        let Some(payload) = connection.dongle.read_state_report(&mut buffer, INPUT_READ_TIMEOUT_MS)? else {
            return Ok(());
        };
        let Some(state) = capture_state(payload) else {
            return Ok(());
        };
        let now = Instant::now();
        if should_forward(connection.last_forwarded, state, connection.last_forward_at, now) {
            connection.last_forwarded = Some(state);
            connection.last_forward_at = now;
            (self.emit)(DeviceEvent::Input(InputReport {
                report_id: protocol::INPUT_REPORT_STATE,
                data: payload[..STATE_FORWARD_LEN].to_vec(),
            }));
        }
        Ok(())
    }

    fn update_status(&self, status: &DongleStatus) {
        if let Ok(mut guard) = self.discovery.lock() {
            if let Some(info) = guard.current.as_mut() {
                info.status = Some(status.clone());
            }
        }
    }

    fn set_current(&self, info: Option<DeviceInfo>) {
        if let Ok(mut guard) = self.discovery.lock() {
            guard.empty = None;
            guard.current = info;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CaptureState {
    buttons: [u8; 3],
    sticks: [i8; 4],
}

fn capture_state(payload: &[u8]) -> Option<CaptureState> {
    let report = payload.get(..STATE_FORWARD_LEN)?;
    let axes: [u8; 4] = report[..4].try_into().ok()?;
    // Match `model::input::pressed_buttons`. Forward crossings in either
    // direction (including releases), ignoring analog jitter.
    let sticks = axes.map(|axis| {
        if axis <= 128 - STICK_TRIGGER_PRESS {
            -1
        } else if axis >= 128 + STICK_TRIGGER_PRESS {
            1
        } else {
            0
        }
    });
    Some(CaptureState { buttons: report[STATE_BUTTON_BYTES].try_into().ok()?, sticks })
}

/// Forward on change only, and no more often than ~60 Hz. A change held back
/// by the rate limit goes out with the next report (they arrive at up to 1 kHz).
fn should_forward(last: Option<CaptureState>, current: CaptureState, last_at: Instant, now: Instant) -> bool {
    match last {
        None => true,
        Some(last) => last != current && now.duration_since(last_at) >= INPUT_FORWARD_MIN_INTERVAL,
    }
}

/// Answers a request; returns the error when it means the device is gone.
fn answer<T>(reply: Reply<T>, result: Result<T, HidError>) -> Result<(), HidError> {
    let gone = match &result {
        Err(error @ HidError::Io(_)) => Some(error.clone()),
        _ => None,
    };
    let _ = reply.send(result);
    gone.map_or(Ok(()), Err)
}

fn refuse(request: Request) {
    let not_connected = || HidError::Io(NOT_CONNECTED.into());
    match request {
        Request::GetFeature(_, reply) => {
            let _ = reply.send(Err(not_connected()));
        }
        Request::SetFeature(_, _, reply) | Request::Runtime(_, reply) | Request::Bootsel(_, _, reply)
        | Request::Pairing(_, _, _, reply) => {
            let _ = reply.send(Err(not_connected()));
        }
        Request::StartInput | Request::StopInput => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_update_requires_recent_empty_scans_across_a_reconnect_window() {
        let mut scan = Discovery::default();
        let start = Instant::now();
        assert!(!scan.confirmed_idle(start));
        for i in 0..=7 {
            let now = start + DISCOVERY_INTERVAL * i;
            scan.observe(true, now);
            assert_eq!(scan.confirmed_idle(now), i == 7);
        }
        let later = start + DISCOVERY_INTERVAL * 11;
        assert!(!scan.confirmed_idle(later), "stalled discovery");
        scan.observe(true, later);
        assert!(!scan.confirmed_idle(later), "resume starts a new interval");
        scan.observe(false, later + DISCOVERY_INTERVAL);
        assert!(scan.empty.is_none(), "failed scan or a device resets the interval");
    }

    #[test]
    fn quarantine_backs_off_and_forgets_removed_devices() {
        let mut quarantine = Quarantine::default();
        let path = CString::new("\\\\?\\hid#vid_054c&pid_0ce6").unwrap();
        let now = Instant::now();

        assert!(!quarantine.blocks(&path, now));
        assert_eq!(quarantine.fail(path.clone(), now), QUARANTINE_BASE);
        assert!(quarantine.blocks(&path, now + Duration::from_secs(4)));
        assert!(!quarantine.blocks(&path, now + QUARANTINE_BASE));
        assert_eq!(quarantine.fail(path.clone(), now), QUARANTINE_BASE * 2);
        assert_eq!(quarantine.fail(path.clone(), now), QUARANTINE_BASE * 4);
        for _ in 0..20 {
            quarantine.fail(path.clone(), now);
        }
        assert_eq!(quarantine.fail(path.clone(), now), QUARANTINE_MAX);

        quarantine.retain_present(&[path.clone()]);
        assert!(quarantine.blocks(&path, now));
        quarantine.retain_present(&[]);
        assert!(!quarantine.blocks(&path, now));
    }

    #[test]
    fn input_forwarding_is_on_change_and_rate_limited() {
        let start = Instant::now();
        let a = CaptureState { buttons: [0x08, 0, 0], sticks: [0; 4] };
        let b = CaptureState { buttons: [0x28, 0, 0], ..a };
        assert!(should_forward(None, a, start, start), "first report after start");
        assert!(!should_forward(Some(a), a, start, start + Duration::from_secs(1)), "unchanged");
        assert!(!should_forward(Some(a), b, start, start + Duration::from_millis(5)), "too soon");
        assert!(should_forward(Some(a), b, start, start + INPUT_FORWARD_MIN_INTERVAL));
    }

    #[test]
    fn capture_forwards_stick_presses_and_releases_with_unchanged_buttons() {
        let mut payload = [128, 128, 128, 128, 0, 0, 0, 0x08, 0, 1]; // Home held
        let idle = capture_state(&payload).unwrap();
        assert_eq!(idle.buttons, [0x08, 0, 1]);
        assert_eq!(capture_state(&payload[..9]), None);
        payload[..4].copy_from_slice(&[49, 207, 130, 126]);
        payload[6] += 1; // sequence number
        assert_eq!(capture_state(&payload), Some(idle));

        payload[..4].copy_from_slice(&[48, 208, 208, 48]);
        let pressed = capture_state(&payload).unwrap();
        assert_eq!(pressed.sticks, [-1, 1, 1, -1]);
        let now = Instant::now();
        assert!(should_forward(Some(idle), pressed, now, now + INPUT_FORWARD_MIN_INTERVAL));
        assert!(should_forward(Some(pressed), idle, now, now + INPUT_FORWARD_MIN_INTERVAL));
    }
}
