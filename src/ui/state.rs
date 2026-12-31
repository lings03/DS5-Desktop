//! What the pages share: the device session with its drafts, profiles,
//! settings and updates. Lives as long as the application, so nothing is lost
//! when the window is closed to the tray.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{Context, EventEmitter, SharedString, Task};
use rust_i18n::t;

use super::kit::Tone;
use crate::backend::{self, Event};
use crate::device::protocol::{Address, DongleStatus, PairingAction};
use crate::device::{DeviceEvent, DeviceInfo, DeviceManager};
use crate::model::buttons::Shortcuts;
use crate::model::client::{self, ClientError};
use crate::model::config::{Config, ConfigField};
use crate::model::device::{pending_usb_fields, resolve_identity, ControllerIdentity};
use crate::model::input::{decode_pressed_buttons, resolve_physical_button};
use crate::model::names::ControllerNames;
use crate::model::profiles::{
    active_overlay_remap, parse_backend_issues, upsert_profile, BackendIssue, DraftIssue, ProfileDraft,
};
use crate::model::staged::Staged;
use crate::profiles::engine::EngineState;
use crate::profiles::store::{Profile, ProfileConfig};
use crate::settings::{self, DesktopSettings};
use crate::updates::{desktop, firmware};
use crate::usb_health::UsbWarning;

/// How long to wait for the dongle to come back after a USB reconnect.
const RECONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// The input stream stops unless it is renewed (see `INPUT_STREAM_LEASE`).
const INPUT_RENEWAL: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Overview,
    Profiles,
    Buttons,
    Shortcuts,
    Dongle,
    Pairings,
    Firmware,
    Settings,
    About,
}

impl Route {
    pub const MAIN: [Self; 7] = [
        Self::Overview,
        Self::Profiles,
        Self::Buttons,
        Self::Shortcuts,
        Self::Dongle,
        Self::Pairings,
        Self::Firmware,
    ];
    /// Below the divider.
    pub const APP: [Self; 2] = [Self::Settings, Self::About];

    /// Debug builds can open at another page: `DS5_DEMO_PAGE=dongle`.
    fn initial() -> Self {
        #[cfg(debug_assertions)]
        if let Ok(name) = std::env::var("DS5_DEMO_PAGE") {
            let wanted = |route: &Self| format!("{route:?}").eq_ignore_ascii_case(&name);
            return Self::MAIN.into_iter().chain(Self::APP).find(wanted).unwrap_or(Self::Overview);
        }
        Self::Overview
    }

    /// The key of its name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "nav.overview",
            Self::Profiles => "nav.profiles",
            Self::Buttons => "nav.buttons",
            Self::Shortcuts => "nav.shortcuts",
            Self::Dongle => "nav.dongle",
            Self::Pairings => "pairings.title",
            Self::Firmware => "updates.firmware.title",
            Self::Settings => "nav.settings",
            Self::About => "nav.about",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Overview => "house",
            Self::Profiles => "layers",
            Self::Buttons => "gamepad-2",
            Self::Shortcuts => "keyboard",
            Self::Dongle => "usb",
            Self::Pairings => "bluetooth",
            Self::Firmware => "cpu",
            Self::Settings => "settings",
            Self::About => "info",
        }
    }
}

/// For the window, if one is open.
#[derive(Debug, Clone)]
pub enum UiEvent {
    Toast(Tone, SharedString),
    ConfirmQuit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No dongle.
    Idle,
    /// Attached, reading its config, mapping and shortcuts.
    Loading,
    Ready,
    /// The dongle was asked to re-enumerate and has not come back yet.
    Reconnecting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    SavingConfig,
    SavingRemap,
    SavingShortcuts,
    Reconnecting,
    Reloading,
    ManagingPairing,
}

/// The attached dongle. Drafts survive a disconnect.
pub struct Session {
    pub phase: Phase,
    pub info: Option<DeviceInfo>,
    pub status: Option<DongleStatus>,
    pub config: Staged<Config>,
    pub remap: Staged<Vec<u8>>,
    pub shortcuts: Staged<Shortcuts>,
    /// The config the dongle enumerated with; USB settings apply later.
    enumerated: Option<Config>,
    /// Why the dongle could not be read, translated.
    pub load_error: Option<SharedString>,
    pub busy: Option<Busy>,
    /// Physical buttons held down, while a capture runs.
    pub pressed: Vec<u8>,
    captures: usize,
    _capture: Option<Task<()>>,
    _reconnect: Option<Task<()>>,
}

impl Session {
    pub fn connected(&self) -> bool {
        self.info.is_some()
    }

    pub fn identity(&self) -> Option<ControllerIdentity> {
        resolve_identity(self.info.as_ref()?.product_id, self.status.as_ref())
    }

    /// Saved USB settings the dongle has not re-enumerated with yet.
    pub fn pending_usb_fields(&self) -> Vec<ConfigField> {
        match (&self.enumerated, self.config.base()) {
            (Some(enumerated), Some(config)) => pending_usb_fields(enumerated, config),
            _ => Vec::new(),
        }
    }

    /// Ready for a write.
    pub fn idle(&self) -> bool {
        self.phase == Phase::Ready && self.busy.is_none()
    }
}

/// What the user confirmed to flash.
#[derive(Debug, Clone, PartialEq)]
pub struct FirmwareInstall {
    pub device_id: String,
    pub channel: firmware::Channel,
    pub board: firmware::Board,
    pub version: String,
    pub can_reboot: bool,
}

pub struct AppState {
    pub app: backend::App,
    pub route: Route,
    pub settings: DesktopSettings,
    pub session: Session,
    pub names: ControllerNames,
    pub engine: EngineState,
    pub profiles: ProfileConfig,
    /// The profile being edited. Here so that leaving the page keeps it.
    pub profile_draft: Option<ProfileDraft>,
    /// Why the draft was refused when it was saved last.
    pub profile_issues: Vec<BackendIssue>,
    pub usb_warning: Option<UsbWarning>,
    pub desktop_update: desktop::Status,
    pub firmware: firmware::Progress,
    /// The dongle being flashed enters BOOTSEL by itself.
    pub firmware_reboots: bool,
}

impl EventEmitter<UiEvent> for AppState {}

impl AppState {
    pub fn new(app: backend::App, cx: &mut Context<Self>) -> Self {
        cx.observe_self(|this, _| this.app.set_unsaved(this.dirty())).detach();
        Self {
            route: Route::initial(),
            settings: settings::get(&app),
            session: Session {
                phase: Phase::Idle,
                info: None,
                status: None,
                config: Staged::default(),
                remap: Staged::default(),
                shortcuts: Staged::default(),
                enumerated: None,
                load_error: None,
                busy: None,
                pressed: Vec::new(),
                captures: 0,
                _capture: None,
                _reconnect: None,
            },
            names: ControllerNames::load(app.config_dir()),
            engine: crate::profiles::engine::Engine::new().state(),
            profiles: ProfileConfig::default(),
            profile_draft: None,
            profile_issues: Vec::new(),
            usb_warning: None,
            desktop_update: desktop::Status::default(),
            firmware: firmware::Progress::default(),
            firmware_reboots: false,
            app,
        }
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        self.route = route;
        cx.notify();
    }

    pub fn toast(&self, tone: Tone, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        cx.emit(UiEvent::Toast(tone, text.into()));
    }

    /// Edits on a page that are not applied or saved yet.
    pub fn unsaved(&self, route: Route) -> usize {
        match route {
            Route::Buttons => self.session.remap.changed().len(),
            Route::Shortcuts => self.session.shortcuts.changed().len(),
            Route::Dongle => self.session.config.changed().len(),
            Route::Profiles => usize::from(self.profile_dirty()),
            _ => 0,
        }
    }

    /// A profile as it is stored.
    pub fn saved_profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.profiles.iter().find(|profile| profile.id == id)
    }

    pub fn profile_dirty(&self) -> bool {
        self.profile_draft.as_ref().is_some_and(|draft| draft.dirty(&self.profiles))
    }

    pub fn dirty(&self) -> bool {
        [Route::Buttons, Route::Shortcuts, Route::Dongle, Route::Profiles].iter().any(|route| self.unsaved(*route) > 0)
    }

    /// The name the user gave the connected controller, or its model.
    pub fn controller_name(&self) -> Option<SharedString> {
        let pairings = self.session.status.as_ref()?.pairings.as_ref();
        self.names.active_name(pairings, self.session.identity().as_ref()).map(Into::into)
    }

    /// Changes a setting of this application; takes effect at once.
    pub fn update_settings(&mut self, change: impl FnOnce(&mut DesktopSettings), cx: &mut Context<Self>) {
        if let Err(error) = settings::update(&self.app, change) {
            self.toast(Tone::Danger, t!("settings.saveFailed", message = error), cx);
        }
        self.settings = settings::get(&self.app);
        cx.notify();
    }

    /// Validates and stores the profiles. Nothing changes when they are refused.
    pub fn save_profiles(&mut self, config: ProfileConfig, cx: &mut Context<Self>) -> Result<(), String> {
        let profiles = self.app.profiles().ok_or("the backend is not running")?;
        self.profiles = profiles.set_config(config)?;
        cx.notify();
        Ok(())
    }

    /// Shows the editor of a profile, unless another one has unsaved edits.
    pub fn open_profile(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.profile_dirty() {
            self.edit_profile(self.saved_profile(id).map(ProfileDraft::from_profile), cx);
        }
        self.navigate(Route::Profiles, cx);
    }

    /// Replaces the draft: another profile, or `None` for the list.
    pub fn edit_profile(&mut self, draft: Option<ProfileDraft>, cx: &mut Context<Self>) {
        self.profile_draft = draft;
        self.profile_issues.clear();
        cx.notify();
    }

    /// Stores the draft. True if it was accepted; it stays open either way.
    pub fn save_profile_draft(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(draft) = self.profile_draft.as_ref() else { return false };
        if draft.issues().iter().any(DraftIssue::blocks_saving) {
            return false;
        }
        let mut config = self.profiles.clone();
        let index = upsert_profile(&mut config.profiles, draft.to_profile());
        match self.save_profiles(config, cx) {
            Ok(()) => {
                if let (Some(draft), Some(saved)) = (&mut self.profile_draft, self.profiles.profiles.get(index)) {
                    draft.saved_as(saved);
                }
                self.profile_issues.clear();
                self.toast(Tone::Success, t!("profiles.editor.saved"), cx);
                true
            }
            Err(message) => {
                self.profile_issues = parse_backend_issues(&message);
                for issue in &mut self.profile_issues {
                    // About another profile, so not about a field of this one.
                    if issue.profile.is_some_and(|other| other != index) {
                        issue.field = None;
                    }
                }
                cx.notify();
                false
            }
        }
    }

    /// Why an update cannot restart or flash anything right now: a key below
    /// `updates`.
    pub fn update_blocked(&self) -> Option<&'static str> {
        let session = &self.session;
        if self.dirty() {
            Some("updates.unsaved")
        } else if session.busy.is_some() || !matches!(session.phase, Phase::Ready | Phase::Idle) {
            Some("updates.busy")
        } else {
            None
        }
    }

    /// Runs one step of the Desktop updater. It reports by event; only an error
    /// that never got that far comes back here.
    fn update_step(
        &mut self,
        phase: desktop::Phase,
        cx: &mut Context<Self>,
        step: impl FnOnce(&backend::App) -> Result<(), String> + Send + 'static,
    ) {
        self.desktop_update.phase = phase;
        self.desktop_update.error = None;
        let app = Arc::clone(&self.app);
        let work = cx.background_executor().spawn(async move { step(&app).map_err(|error| (error, desktop::status(&app))) });
        cx.spawn(async move |this, cx| {
            if let Err((error, status)) = work.await {
                let _ = this.update(cx, |this, cx| {
                    let error = status.error.clone().or(Some(error));
                    this.desktop_update = desktop::Status { error, ..status };
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub fn check_desktop_update(&mut self, cx: &mut Context<Self>) {
        self.update_step(desktop::Phase::Checking, cx, |app| desktop::check(app).map(drop));
    }

    pub fn download_desktop_update(&mut self, version: String, cx: &mut Context<Self>) {
        self.update_step(desktop::Phase::Downloading, cx, move |app| desktop::download(app, &version).map(drop));
    }

    /// Restarts into the downloaded version.
    pub fn install_desktop_update(&mut self, version: String, cx: &mut Context<Self>) {
        if self.update_blocked().is_none() {
            self.update_step(desktop::Phase::Installing, cx, move |app| desktop::install(app, &version, false));
        }
    }

    /// The user has seen what an upgrade brought.
    pub fn acknowledge_upgrade(&mut self, cx: &mut Context<Self>) {
        self.desktop_update.upgrade = None;
        desktop::acknowledge(&self.app);
        cx.notify();
    }

    pub fn flashing(&self) -> bool {
        use firmware::Phase::*;
        matches!(self.firmware.phase, Downloading | Rebooting | Waiting | Writing)
    }

    /// Forgets how the last flash ended.
    pub fn dismiss_firmware_result(&mut self, cx: &mut Context<Self>) {
        if !self.flashing() {
            self.firmware = firmware::Progress::default();
            cx.notify();
        }
    }

    /// Flashes the dongle. The backend verifies the device and the release again.
    pub fn install_firmware(&mut self, install: FirmwareInstall, cx: &mut Context<Self>) {
        if self.update_blocked().is_some() || self.flashing() {
            return;
        }
        self.firmware = firmware::Progress { phase: firmware::Phase::Downloading, error: None };
        self.firmware_reboots = install.can_reboot;
        let app = Arc::clone(&self.app);
        let work = cx.background_executor().spawn(async move {
            let FirmwareInstall { device_id, channel, board, version, .. } = install;
            firmware::install(&app, &device_id, channel, board, &version)
        });
        cx.spawn(async move |this, cx| {
            let (phase, error) = match work.await {
                Ok(()) => (firmware::Phase::Written, None),
                Err(code) if code == "cancelled" => (firmware::Phase::Cancelled, None),
                Err(code) => (firmware::Phase::Error, Some(code)),
            };
            let _ = this.update(cx, |this, cx| {
                this.firmware = firmware::Progress { phase, error };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Stops waiting for BOOTSEL.
    pub fn cancel_firmware(&mut self, cx: &mut Context<Self>) {
        if let Err(code) = firmware::cancel(&self.app) {
            self.toast(Tone::Danger, super::pages::settings::update_error(&code), cx);
        }
    }

    /// An event of the backend.
    pub fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Device(DeviceEvent::Connected(info)) => self.attach(info, cx),
            Event::Device(DeviceEvent::Disconnected { expected }) => self.detach(expected, cx),
            Event::Device(DeviceEvent::Status(status)) => {
                self.session.status = Some(status);
                self.learn_controller();
            }
            Event::Device(DeviceEvent::Input(report)) => {
                let Some(reported) = decode_pressed_buttons(report.report_id, &report.data) else { return };
                // The dongle remaps the report, with a profile's table while one
                // is active. Captures want the physical button.
                let table = active_overlay_remap(&self.engine, &self.profiles).or(self.session.remap.base());
                self.session.pressed = match table {
                    Some(table) => reported.iter().map(|button| resolve_physical_button(*button, table)).collect(),
                    None => reported,
                };
            }
            Event::Settings(settings) => self.settings = settings,
            Event::ProfileState(state) => self.engine = state,
            Event::ProfileConfig(config) => self.profiles = config,
            Event::UsbWarning(warning) => self.usb_warning = warning,
            Event::DesktopUpdate(status) => self.desktop_update = status,
            Event::FirmwareUpdate(progress) => self.firmware = progress,
            Event::Flyout(_) | Event::ShowWindow | Event::Quit | Event::Exit(_) => return,
        }
        cx.notify();
    }

    fn attach(&mut self, info: DeviceInfo, cx: &mut Context<Self>) {
        let session = &mut self.session;
        session._reconnect = None;
        session.busy = None;
        session.load_error = None;
        session.enumerated = None;
        session.status = info.status.clone();
        session.info = Some(info);
        session.phase = Phase::Loading;
        self.learn_controller();
        self.load(cx);
    }

    fn detach(&mut self, expected: bool, cx: &mut Context<Self>) {
        let awaited = expected || self.session._reconnect.is_some();
        let session = &mut self.session;
        session.info = None;
        session.status = None;
        session.enumerated = None;
        session.load_error = None;
        session.busy = None;
        session.pressed.clear();
        session.config.sync(None);
        session.remap.sync(None);
        session.shortcuts.sync(None);
        session.phase = if awaited { Phase::Reconnecting } else { Phase::Idle };
        session._reconnect = awaited.then(|| Self::give_up_later(cx));
    }

    /// The dongle never went away, or never came back.
    fn give_up_later(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RECONNECT_TIMEOUT).await;
            let _ = this.update(cx, |this, cx| {
                this.session._reconnect = None;
                if this.session.busy == Some(Busy::Reconnecting) {
                    this.session.busy = None;
                }
                if this.session.phase == Phase::Reconnecting {
                    this.session.phase = Phase::Idle;
                }
                cx.notify();
            });
        })
    }

    fn learn_controller(&mut self) {
        if let Some(pairings) = self.session.status.as_ref().and_then(|status| status.pairings.as_ref()) {
            self.names.learn(pairings, self.session.identity().as_ref());
        }
    }

    /// Runs device I/O off the UI thread and hands the result back, unless the
    /// dongle was replaced meanwhile.
    fn device_task<R: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&DeviceManager) -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        let Some(serial) = self.session.info.as_ref().map(|info| info.session) else { return };
        let app = Arc::clone(&self.app);
        let work = cx.background_executor().spawn(async move { app.device().map(work) });
        cx.spawn(async move |this, cx| {
            let Some(result) = work.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.session.info.as_ref().is_some_and(|info| info.session == serial) {
                    done(this, result, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.device_task(
            cx,
            |device| (client::read_config(device), client::read_remap(device), client::read_shortcuts(device)),
            |this, (config, remap, shortcuts), cx| {
                let session = &mut this.session;
                let mut failure = None;
                match config {
                    Ok(config) => {
                        session.enumerated.get_or_insert(config);
                        session.config.sync(Some(config));
                    }
                    Err(error) => failure = Some(error),
                }
                match remap {
                    Ok(remap) => session.remap.sync(Some(remap)),
                    Err(error) => failure = failure.or(Some(error)),
                }
                match shortcuts {
                    Ok(shortcuts) => session.shortcuts.sync(Some(shortcuts)),
                    Err(error) => failure = failure.or(Some(error)),
                }
                session.phase = Phase::Ready;
                if session.busy == Some(Busy::Reloading) {
                    session.busy = None;
                }
                session.load_error = failure.as_ref().map(|error| error.message().into());
                if let Some(error) = failure {
                    this.report(error, cx);
                }
            },
        );
    }

    fn report(&self, error: ClientError, cx: &mut Context<Self>) {
        self.toast(Tone::Danger, error.message(), cx);
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.session.idle() {
            self.session.busy = Some(Busy::Reloading);
            self.load(cx);
            cx.notify();
        }
    }

    /// Writes the draft and saves it to flash. The draft becomes clean only
    /// after the whole transaction. `done` gets the fields the firmware did not
    /// keep.
    pub fn save_config(&mut self, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Vec<ConfigField>, &mut Context<Self>) + 'static) {
        let Some(draft) = self.session.config.draft().filter(|_| self.session.idle()).copied() else { return };
        self.session.busy = Some(Busy::SavingConfig);
        let requested = draft;
        self.device_task(
            cx,
            move |device| client::apply_config(device, &draft),
            move |this, result, cx| {
                this.session.busy = None;
                match result {
                    Ok(kept) => {
                        let rejected = requested.changes(&kept);
                        this.session.config.sync(Some(kept));
                        done(this, rejected, cx);
                    }
                    Err(error) => this.report(error, cx),
                }
            },
        );
        cx.notify();
    }

    pub fn save_remap(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.session.remap.draft().filter(|_| self.session.idle()).cloned() else { return };
        self.session.busy = Some(Busy::SavingRemap);
        self.device_task(
            cx,
            move |device| client::apply_remap(device, &draft),
            |this, result, cx| {
                this.session.busy = None;
                match result {
                    Ok(kept) => {
                        this.session.remap.sync(Some(kept));
                        this.toast(Tone::Success, t!("staged.saved"), cx);
                    }
                    Err(error) => this.report(error, cx),
                }
            },
        );
        cx.notify();
    }

    pub fn save_shortcuts(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.session.shortcuts.draft().filter(|_| self.session.idle()).cloned() else { return };
        self.session.busy = Some(Busy::SavingShortcuts);
        self.device_task(
            cx,
            move |device| client::apply_shortcuts(device, &draft),
            |this, result, cx| {
                this.session.busy = None;
                match result {
                    Ok(kept) => {
                        this.session.shortcuts.sync(Some(kept));
                        this.toast(Tone::Success, t!("staged.saved"), cx);
                    }
                    Err(error) => this.report(error, cx),
                }
            },
        );
        cx.notify();
    }

    /// Makes the dongle leave the bus and come back, which applies its USB
    /// settings. Drafts are kept.
    pub fn reconnect_usb(&mut self, cx: &mut Context<Self>) {
        if !self.session.idle() {
            return;
        }
        self.session.busy = Some(Busy::Reconnecting);
        self.session._reconnect = Some(Self::give_up_later(cx));
        self.device_task(cx, client::reconnect_usb, |this, result, cx| {
            if let Err(error) = result {
                this.session._reconnect = None;
                this.session.busy = None;
                this.report(error, cx);
            }
        });
        cx.notify();
    }

    pub fn manage_pairing(&mut self, action: PairingAction, address: Address, cx: &mut Context<Self>) {
        let Some(serial) = self.session.info.as_ref().map(|info| info.session).filter(|_| self.session.idle()) else {
            return;
        };
        self.session.busy = Some(Busy::ManagingPairing);
        self.device_task(
            cx,
            move |device| device.manage_pairing(serial, action, address),
            move |this, result, cx| {
                this.session.busy = None;
                let sent = match action {
                    PairingAction::Disconnect => t!("pairings.sent.disconnect"),
                    PairingAction::Remove => t!("pairings.sent.remove"),
                    PairingAction::Unpair => t!("pairings.sent.unpair"),
                };
                match result {
                    Ok(()) => this.toast(Tone::Success, sent, cx),
                    Err(error) if error == "pairingChanged" => this.toast(Tone::Danger, t!("pairings.changed"), cx),
                    Err(_) => this.toast(Tone::Danger, t!("pairings.failed"), cx),
                }
            },
        );
        cx.notify();
    }

    /// Streams the held buttons into [`Session::pressed`] until the matching
    /// [`Self::end_capture`]. The dongle ignores its shortcuts meanwhile.
    pub fn begin_capture(&mut self, cx: &mut Context<Self>) {
        self.session.captures += 1;
        self.session.pressed.clear();
        if self.session.captures > 1 {
            return;
        }
        self.device_task(cx, client::start_shortcut_learning, |_, _, _| {});
        let app = Arc::clone(&self.app);
        self.session._capture = Some(cx.spawn(async move |_, cx| loop {
            if let Some(device) = app.device() {
                device.start_input();
            }
            cx.background_executor().timer(INPUT_RENEWAL).await;
        }));
    }

    pub fn end_capture(&mut self) {
        self.session.captures = self.session.captures.saturating_sub(1);
        if self.session.captures == 0 {
            self.session._capture = None;
            self.session.pressed.clear();
            if let Some(device) = self.app.device() {
                device.stop_input();
            }
        }
    }
}
