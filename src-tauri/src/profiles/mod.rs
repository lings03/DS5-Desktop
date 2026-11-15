//! Per-game profiles: the stored document ([`store`]), executable matching
//! ([`matching`]), the Windows process watcher ([`watcher`]) and the decision
//! engine ([`engine`]).
//!
//! This module is the glue. One thread ("ds5-profiles") polls the watcher,
//! feeds device events and settings to the engine, and sends what the engine
//! plans through [`DeviceManager::runtime`] (the verified handle owned by the
//! device worker); it never opens a HID handle of its own. The webview can
//! read and edit the profile document and pause or resume switching, but has
//! no way to send runtime commands itself.

pub mod engine;
pub mod matching;
pub mod store;
pub mod watcher;

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::device::protocol::{DongleStatus, RuntimeCommand};
use crate::device::{DeviceEvent, DeviceManager};
use crate::flyout::{self, FlyoutKind};
use engine::{CompiledConfig, Engine, EngineState, Inputs, ProcessSnapshot};
use store::{Identity, ProfileConfig, ProfileStore};
use watcher::{Watcher, FOREGROUND_INTERVAL, RUNNING_INTERVAL};

pub const EVENT_PROFILES_STATE: &str = "ds5://profiles-state";
pub const EVENT_PROFILES_CONFIG: &str = "ds5://profiles-config";
const TICK: Duration = Duration::from_millis(250);
/// How long Quit waits for the overlay to be cleared.
pub const QUIT_TIMEOUT: Duration = Duration::from_millis(1500);

enum Message {
    Connected(Option<DongleStatus>),
    Disconnected { expected: bool },
    /// A status poll and when the device worker read it.
    Status(DongleStatus, Instant),
    Config(ProfileConfig),
    Paused(bool),
    Resume,
    Shutdown(Sender<()>),
}

pub struct Profiles {
    messages: Sender<Message>,
    state: Arc<Mutex<EngineState>>,
    store: ProfileStore,
}

impl Profiles {
    pub fn start(app: &AppHandle, store: ProfileStore, paused: bool) -> Self {
        let (messages, receiver) = mpsc::channel();
        let config = store.get();
        let mut engine = Engine::new();
        let compiled = CompiledConfig::compile(&config);
        let initial = engine.tick(
            &Inputs { config: &compiled, processes: &ProcessSnapshot::default(), paused },
            Instant::now(),
        );
        debug_assert!(initial.is_empty(), "no device yet");
        let state = Arc::new(Mutex::new(engine.state()));

        let service = Service {
            app: app.clone(),
            engine,
            compiled,
            paused,
            watcher: Watcher::new(),
            snapshot: ProcessSnapshot::default(),
            next_running: Instant::now(),
            next_foreground: Instant::now(),
            state: Arc::clone(&state),
            published: None,
            announcer: Announcer::default(),
        };
        let spawned = thread::Builder::new().name("ds5-profiles".into()).spawn(move || service.run(receiver));
        if let Err(error) = spawned {
            log::error!("profile thread failed to start: {error}");
        }
        Self { messages, state, store }
    }

    pub fn state(&self) -> EngineState {
        self.state.lock().map(|s| s.clone()).unwrap_or_else(|_| Engine::new().state())
    }

    pub fn config(&self) -> ProfileConfig {
        self.store.get()
    }

    /// Validates and saves the whole document; returns the normalised one.
    pub fn set_config(&self, config: ProfileConfig) -> Result<ProfileConfig, String> {
        let saved = self.store.set(config)?;
        let _ = self.messages.send(Message::Config(saved.clone()));
        Ok(saved)
    }

    pub fn set_paused(&self, paused: bool) {
        let _ = self.messages.send(Message::Paused(paused));
    }

    /// Re-enables identity switching after the flap breaker suspended it.
    pub fn resume(&self) {
        let _ = self.messages.send(Message::Resume);
    }

    fn device_event(&self, event: &DeviceEvent, at: Instant) {
        let message = match event {
            DeviceEvent::Connected(info) => Message::Connected(info.status.clone()),
            DeviceEvent::Disconnected { expected } => Message::Disconnected { expected: *expected },
            DeviceEvent::Status(status) => Message::Status(status.clone(), at),
            DeviceEvent::Input(_) => return,
        };
        let _ = self.messages.send(message);
    }

    /// Best-effort `Clear` of the overlay, waiting at most [`QUIT_TIMEOUT`].
    fn shutdown(&self) {
        let (done, wait) = mpsc::channel();
        if self.messages.send(Message::Shutdown(done)).is_ok() && wait.recv_timeout(QUIT_TIMEOUT).is_err() {
            log::warn!("overlay not cleared before quit; the dongle's lease will drop it");
        }
    }
}

/// Called by the device event callback, on the device worker thread, right
/// after the event happened (so `at` is when a status was read).
pub fn on_device_event(app: &AppHandle, event: &DeviceEvent, at: Instant) {
    if let Some(profiles) = app.try_state::<Profiles>() {
        profiles.device_event(event, at);
    }
}

pub fn set_paused(app: &AppHandle, paused: bool) {
    if let Some(profiles) = app.try_state::<Profiles>() {
        profiles.set_paused(paused);
    }
}

/// Before the process exits from Quit.
pub fn shutdown(app: &AppHandle) {
    if let Some(profiles) = app.try_state::<Profiles>() {
        profiles.shutdown();
    }
}

pub fn state(app: &AppHandle) -> Option<EngineState> {
    app.try_state::<Profiles>().map(|p| p.state())
}

struct Service {
    app: AppHandle,
    engine: Engine,
    compiled: CompiledConfig,
    paused: bool,
    watcher: Watcher,
    snapshot: ProcessSnapshot,
    next_running: Instant,
    next_foreground: Instant,
    state: Arc<Mutex<EngineState>>,
    published: Option<EngineState>,
    announcer: Announcer,
}

impl Service {
    fn run(mut self, messages: Receiver<Message>) {
        loop {
            self.step();
            let first = match messages.recv_timeout(TICK) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let mut next = Some(first);
            while let Some(message) = next.take() {
                if let Message::Shutdown(done) = message {
                    self.shutdown();
                    let _ = done.send(());
                    return;
                }
                self.receive(message);
                next = match messages.try_recv() {
                    Ok(message) => Some(message),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                };
            }
        }
    }

    fn receive(&mut self, message: Message) {
        match message {
            Message::Connected(status) => self.engine.on_connected(status),
            Message::Disconnected { expected } => self.engine.on_disconnected(expected),
            Message::Status(status, at) => self.engine.on_status(status, at),
            Message::Config(config) => self.compiled = CompiledConfig::compile(&config),
            Message::Paused(paused) => {
                if self.paused && !paused {
                    // Switching back on is the user re-enabling it: this also
                    // lifts a flap suspension.
                    self.engine.resume();
                }
                self.paused = paused;
            }
            Message::Resume => self.engine.resume(),
            Message::Shutdown(_) => {}
        }
    }

    fn step(&mut self) {
        let now = Instant::now();
        let watching = !self.paused;
        if watching && self.compiled.watches_running() {
            if now >= self.next_running {
                self.snapshot.running = self.watcher.running();
                self.next_running = now + RUNNING_INTERVAL;
            }
        } else {
            self.snapshot.running = Default::default();
        }
        if watching && self.compiled.watches_foreground() {
            if now >= self.next_foreground {
                self.snapshot.foreground = self.watcher.foreground();
                self.next_foreground = now + FOREGROUND_INTERVAL;
            }
        } else {
            self.snapshot.foreground = None;
        }

        let inputs = Inputs { config: &self.compiled, processes: &self.snapshot, paused: self.paused };
        let commands = self.engine.tick(&inputs, now);
        self.execute(commands);
        self.publish();
    }

    /// Sends planned commands in order, stopping at the first failure.
    fn execute(&mut self, commands: Vec<RuntimeCommand>) {
        for command in commands {
            if !device_supports_runtime(&self.app) {
                log::warn!("withholding {command:?}: no dongle with runtime-profile support");
                break;
            }
            let ok = send(&self.app, &command);
            self.engine.on_sent(&command, ok, Instant::now());
            if !ok {
                break;
            }
        }
    }

    fn shutdown(&mut self) {
        let commands = self.engine.shutdown_commands(Instant::now());
        self.execute(commands);
    }

    fn publish(&mut self) {
        let state = self.engine.state();
        if self.published.as_ref() == Some(&state) {
            return;
        }
        let previous = self.published.replace(state.clone());
        if let Ok(mut guard) = self.state.lock() {
            *guard = state.clone();
        }
        if let Err(error) = self.app.emit(EVENT_PROFILES_STATE, &state) {
            log::warn!("emit failed: {error}");
        }
        // Menu updates wait for the main thread; never block this thread on
        // it (Quit blocks the main thread while it waits for us).
        let app = self.app.clone();
        if let Err(error) = self.app.run_on_main_thread(move || crate::tray::refresh(&app)) {
            log::warn!("tray refresh failed: {error}");
        }
        for announcement in self.announcer.update(previous.as_ref(), &state) {
            announce(&self.app, announcement);
        }
    }
}

/// Second guard, independent of the engine: the device worker's view of the
/// connected dongle must be the extended status layout.
fn device_supports_runtime(app: &AppHandle) -> bool {
    app.try_state::<DeviceManager>()
        .and_then(|device| device.current())
        .and_then(|info| info.status)
        .is_some_and(|status| status.status_version >= 1 && status.runtime.is_some())
}

fn send(app: &AppHandle, command: &RuntimeCommand) -> bool {
    let Some(device) = app.try_state::<DeviceManager>() else { return false };
    let device = device.inner().clone();
    if matches!(command, RuntimeCommand::Keepalive) {
        log::debug!("runtime {command:?}");
    } else {
        log::info!("runtime {command:?}");
    }
    match tauri::async_runtime::block_on(device.runtime(command.clone())) {
        Ok(()) => true,
        Err(error) => {
            log::warn!("runtime {command:?} failed: {error}");
            false
        }
    }
}

fn announce(app: &AppHandle, announcement: Announcement) {
    let controller = app.state::<crate::shell::Shell>().controller();
    let (kind, name, emulated) = match announcement {
        Announcement::Activated { profile_name, emulated } => (FlyoutKind::ProfileActivated, Some(profile_name), emulated),
        Announcement::Deactivated { profile_name, emulated } => {
            (FlyoutKind::ProfileDeactivated, Some(profile_name), emulated)
        }
        Announcement::Suspended => (FlyoutKind::ProfileSwitchingSuspended, None, None),
    };
    flyout::notify_profile(app, kind, &controller, name, emulated);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Announcement {
    /// A profile took effect; `emulated` is the model the PC now sees, when
    /// the profile changes the identity.
    Activated { profile_name: String, emulated: Option<Identity> },
    /// An identity override ended (after the exit grace, or paused).
    Deactivated { profile_name: String, emulated: Option<Identity> },
    /// The flap breaker stopped identity switching.
    Suspended,
}

/// Which state changes are worth a flyout. Identity changes are announced
/// both ways. A mapping-only profile is announced when it becomes active and
/// differs from the last one announced, so alt-tabbing out of a game and
/// back does not repeat it.
#[derive(Debug, Default)]
pub struct Announcer {
    last_mapping: Option<String>,
}

impl Announcer {
    pub fn update(&mut self, previous: Option<&EngineState>, next: &EngineState) -> Vec<Announcement> {
        let mut out = Vec::new();
        let before = previous.and_then(identity_override);
        let after = identity_override(next);
        if before.as_ref().map(|(id, _, m)| (id, m)) != after.as_ref().map(|(id, _, m)| (id, m)) {
            match (&before, &after) {
                (_, Some((id, name, model))) => {
                    self.last_mapping = Some(id.clone());
                    out.push(Announcement::Activated { profile_name: name.clone(), emulated: Some(*model) });
                }
                (Some((_, name, model)), None) => {
                    out.push(Announcement::Deactivated { profile_name: name.clone(), emulated: Some(*model) });
                }
                (None, None) => {}
            }
        }
        if let (Some(id), Some(name)) = (&next.mapping_profile_id, &next.mapping_profile_name) {
            if self.last_mapping.as_ref() != Some(id) {
                self.last_mapping = Some(id.clone());
                out.push(Announcement::Activated { profile_name: name.clone(), emulated: None });
            }
        }
        if next.paused || !next.enabled {
            self.last_mapping = None;
        }
        if previous.is_none_or(|p| p.suspended.is_none()) && next.suspended.is_some() {
            out.push(Announcement::Suspended);
        }
        out
    }
}

/// `(profile id, name, model)` while a profile's identity override is wanted.
fn identity_override(state: &EngineState) -> Option<(String, String, Identity)> {
    let model = state.desired.identity?;
    let id = state.identity_profile_id.clone()?;
    Some((id.clone(), state.identity_profile_name.clone().unwrap_or(id), model))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::OverlayParts;

    fn state() -> EngineState {
        Engine::new().state()
    }

    fn with_identity(id: &str, model: Identity) -> EngineState {
        EngineState {
            identity_profile_id: Some(id.into()),
            identity_profile_name: Some(format!("Game {id}")),
            desired: OverlayParts { identity: Some(model), ..Default::default() },
            ..state()
        }
    }

    fn with_mapping(base: EngineState, id: &str) -> EngineState {
        EngineState { mapping_profile_id: Some(id.into()), mapping_profile_name: Some(format!("Game {id}")), ..base }
    }

    #[test]
    fn identity_overrides_are_announced_both_ways() {
        let mut announcer = Announcer::default();
        let idle = state();
        let active = with_identity("a", Identity::Dualsense);
        assert!(announcer.update(None, &idle).is_empty());
        assert_eq!(
            announcer.update(Some(&idle), &active),
            vec![Announcement::Activated { profile_name: "Game a".into(), emulated: Some(Identity::Dualsense) }]
        );
        assert!(announcer.update(Some(&active), &active.clone()).is_empty());
        // Its mapping part becoming active later is not a second announcement.
        let both = with_mapping(active.clone(), "a");
        assert!(announcer.update(Some(&active), &both).is_empty());
        assert_eq!(
            announcer.update(Some(&both), &idle),
            vec![Announcement::Deactivated { profile_name: "Game a".into(), emulated: Some(Identity::Dualsense) }]
        );
    }

    #[test]
    fn a_profile_without_override_is_not_an_identity_announcement() {
        let mut announcer = Announcer::default();
        let mut native = with_identity("a", Identity::Dualsense);
        native.desired.identity = None; // the controller already is that model
        assert!(announcer.update(Some(&state()), &native).is_empty());
    }

    #[test]
    fn mapping_profiles_are_announced_once_per_switch() {
        let mut announcer = Announcer::default();
        let idle = state();
        let game = with_mapping(state(), "m");
        assert_eq!(
            announcer.update(Some(&idle), &game),
            vec![Announcement::Activated { profile_name: "Game m".into(), emulated: None }]
        );
        assert!(announcer.update(Some(&game), &idle).is_empty(), "alt-tab out");
        assert!(announcer.update(Some(&idle), &game).is_empty(), "and back");
        let other = with_mapping(state(), "n");
        assert_eq!(announcer.update(Some(&game), &other).len(), 1);
        let paused = EngineState { paused: true, ..state() };
        announcer.update(Some(&other), &paused);
        assert_eq!(announcer.update(Some(&paused), &other).len(), 1, "announced again after a pause");
    }

    #[test]
    fn suspension_is_announced_once() {
        let mut announcer = Announcer::default();
        let suspended = EngineState { suspended: Some(engine::SuspendReason::IdentityFlapping), ..state() };
        assert_eq!(announcer.update(Some(&state()), &suspended), vec![Announcement::Suspended]);
        assert!(announcer.update(Some(&suspended), &suspended.clone()).is_empty());
    }
}
