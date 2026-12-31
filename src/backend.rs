//! What every background thread and the UI share: settings, the device worker,
//! game profiles, updates and the current controller. Threads never touch the
//! UI. They send an [`Event`] and the UI thread applies it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::device::{DeviceEvent, DeviceManager};
use crate::flyout::{FlyoutKind, FlyoutPayload};
use crate::notify::Notifier;
use crate::profiles::engine::EngineState;
use crate::profiles::store::{Identity, ProfileConfig, ProfileStore};
use crate::profiles::Profiles;
use crate::settings::{DesktopSettings, SettingsStore};
use crate::shell::ControllerState;
use crate::updates::{desktop, firmware, Updates};
use crate::usb_health::UsbWarning;

/// Names the data folders and the single instance. Kept from the first
/// releases. A debug build is another application, so it can run next to an
/// installed client without touching its data.
pub const IDENTIFIER: &str =
    if cfg!(debug_assertions) { "com.ds5dongle.desktop-dev" } else { "com.ds5dongle.desktop" };

#[derive(Debug, Clone)]
pub enum Event {
    Device(DeviceEvent),
    Settings(DesktopSettings),
    ProfileState(EngineState),
    ProfileConfig(ProfileConfig),
    UsbWarning(Option<UsbWarning>),
    DesktopUpdate(desktop::Status),
    FirmwareUpdate(firmware::Progress),
    Flyout(FlyoutPayload),
    /// Another launch, the tray or a flyout asked for the window.
    ShowWindow,
    /// Quit was requested; the UI asks about unsaved edits first.
    Quit,
    /// Leave the event loop with this exit code.
    Exit(i32),
}

pub type App = Arc<Backend>;

pub struct Backend {
    config_dir: Option<PathBuf>,
    cache_dir: Option<PathBuf>,
    events: UnboundedSender<Event>,
    pub settings: SettingsStore,
    pub updates: Updates,
    pub(crate) notifier: Mutex<Notifier>,
    pub(crate) usb_warning: Mutex<Option<UsbWarning>>,
    profiles: OnceLock<Profiles>,
    device: OnceLock<DeviceManager>,
    controller: Mutex<ControllerState>,
    quitting: AtomicBool,
    /// The window holds edits that are not applied or saved yet.
    unsaved: AtomicBool,
    window_open: AtomicBool,
}

impl Backend {
    /// Loads what is stored. Nothing runs until [`start`].
    pub fn new() -> (App, UnboundedReceiver<Event>) {
        #[cfg(debug_assertions)]
        if std::env::var_os("DS5_DEMO").is_some() {
            let dir = demo_data();
            return Self::with_dirs(Some(dir.clone()), Some(dir));
        }
        let dir = |variable: &str| std::env::var_os(variable).map(|base| PathBuf::from(base).join(IDENTIFIER));
        Self::with_dirs(dir("APPDATA"), dir("LOCALAPPDATA"))
    }

    pub fn with_dirs(config_dir: Option<PathBuf>, cache_dir: Option<PathBuf>) -> (App, UnboundedReceiver<Event>) {
        let (events, receiver) = mpsc::unbounded();
        let backend = Self {
            settings: SettingsStore::load(config_dir.as_deref()),
            config_dir,
            cache_dir,
            events,
            updates: Updates::default(),
            notifier: Mutex::default(),
            usb_warning: Mutex::default(),
            profiles: OnceLock::new(),
            device: OnceLock::new(),
            controller: Mutex::default(),
            quitting: AtomicBool::new(false),
            unsaved: AtomicBool::new(false),
            window_open: AtomicBool::new(false),
        };
        (Arc::new(backend), receiver)
    }

    pub fn config_dir(&self) -> Option<&PathBuf> {
        self.config_dir.as_ref()
    }

    pub fn cache_dir(&self) -> Option<&PathBuf> {
        self.cache_dir.as_ref()
    }

    pub fn send(&self, event: Event) {
        // Fails only after the UI is gone, on the way out.
        let _ = self.events.unbounded_send(event);
    }

    pub fn device(&self) -> Option<&DeviceManager> {
        self.device.get()
    }

    pub fn profiles(&self) -> Option<&Profiles> {
        self.profiles.get()
    }

    pub fn controller(&self) -> ControllerState {
        self.controller.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn set_controller(&self, state: ControllerState) {
        if let Ok(mut guard) = self.controller.lock() {
            *guard = state;
        }
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub fn has_unsaved(&self) -> bool {
        self.unsaved.load(Ordering::SeqCst)
    }

    pub fn set_unsaved(&self, unsaved: bool) {
        self.unsaved.store(unsaved, Ordering::SeqCst);
    }

    pub fn window_open(&self) -> bool {
        self.window_open.load(Ordering::SeqCst)
    }

    pub fn set_window_open(&self, open: bool) {
        self.window_open.store(open, Ordering::SeqCst);
    }

    /// Shows a flyout if that kind is enabled in the settings.
    pub fn notify(&self, kind: FlyoutKind) {
        self.flyout(FlyoutPayload::new(kind, &self.controller()));
    }

    pub fn notify_profile(&self, kind: FlyoutKind, profile_name: Option<String>, emulated: Option<Identity>) {
        self.flyout(FlyoutPayload::profile(kind, &self.controller(), profile_name, emulated));
    }

    fn flyout(&self, payload: FlyoutPayload) {
        if payload.kind.enabled(&self.settings.snapshot()) {
            self.send(Event::Flyout(payload));
        }
    }

    /// Clears the runtime overlay (best effort, bounded by
    /// [`crate::profiles::QUIT_TIMEOUT`]) and leaves the event loop. False while
    /// an update is being installed. Blocks, so not for the UI thread.
    pub fn quit(&self) -> bool {
        let Some(_guard) = self.updates.try_quit() else {
            self.send(Event::ShowWindow);
            return false;
        };
        self.exit(0);
        true
    }

    /// Also used after an installer has been launched under the update lock.
    pub fn exit(&self, code: i32) {
        if self.quitting.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(profiles) = self.profiles() {
            profiles.shutdown();
        }
        self.send(Event::Exit(code));
    }
}

/// A demo starts with settings of its own: `DS5_DEMO_DATA`, or an empty folder.
/// `DS5_DEMO_SETTINGS` holds some as JSON, for example `{"theme":"dark"}`.
#[cfg(debug_assertions)]
fn demo_data() -> PathBuf {
    let dir = std::env::var_os("DS5_DEMO_DATA")
        .map_or_else(|| std::env::temp_dir().join(format!("ds5-demo-{}", std::process::id())), PathBuf::from);
    if let Ok(settings) = std::env::var("DS5_DEMO_SETTINGS") {
        let written = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(dir.join("desktop-settings.json"), settings));
        if let Err(error) = written {
            log::warn!("cannot write the demo settings: {error}");
        }
    }
    dir
}

/// Starts the worker threads.
pub fn start(app: &App) {
    // Before the device: device events are forwarded to the profile engine.
    let store = ProfileStore::load(app.config_dir.clone());
    let paused = app.settings.snapshot().profiles_paused;
    let _ = app.profiles.set(Profiles::start(app, store, paused));

    let events = Arc::clone(app);
    let _ = app.device.set(DeviceManager::start(move |event| crate::notify::on_device_event(&events, event)));
    crate::notify::spawn_disconnect_announcer(Arc::clone(app));
    crate::usb_health::start(Arc::clone(app));
    desktop::start(Arc::clone(app));
}
