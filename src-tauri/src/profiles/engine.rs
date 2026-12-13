//! Per-game profile engine: decides which runtime overlay the dongle should
//! carry and which runtime commands get it there. Pure: inputs are plain
//! values (profile config, running set, foreground process, device signals,
//! the clock) and the output is a list of [`RuntimeCommand`]s; the service in
//! `profiles/mod.rs` owns the Win32 polling and the device I/O.
//!
//! Decisions:
//! - **Identity follows running.** The first enabled profile (list order) with
//!   an identity and a running executable wins. It is only an override when
//!   it differs from the physical controller (`link.real_edge`). After the
//!   last matching process exits it is held for `exitGraceSeconds`. Window
//!   focus never changes the identity: every change re-enumerates the device.
//! - **Mapping follows the foreground**, once the foreground process has been
//!   stable for [`FOREGROUND_DEBOUNCE`]. A part the foreground profile does not
//!   define is cleared, so the dongle's stored (global) table applies.
//!
//! Reconcile: the engine keeps a belief of what the overlay on the dongle is
//! (parts, mode and, for parts this session wrote, the content), refreshed by
//! every status read *after* our last command, and sends only the difference.
//!
//! Hardware guard rails (all enforced in [`Engine::tick`] / [`Engine::on_sent`]):
//! - nothing is sent unless the device is present and its status is the
//!   extended layout (`status_version >= 1` with runtime fields);
//! - nothing is sent from an identity command until the device came back
//!   (`Connected`), a status read at least [`SETTLE_MIN`] later shows it did
//!   not re-enumerate, or [`SETTLE_TIMEOUT`] passed while still connected;
//! - two identity commands are at least [`IDENTITY_MIN_INTERVAL`] apart;
//! - the flap breaker: an override that is lost while its game is still
//!   running (lease ran out, dongle rebooted) is re-applied, but only
//!   [`FLAP_REAPPLIES`] times within [`FLAP_WINDOW`]; the next one is not sent
//!   and identity driving is suspended (mapping keeps working) until
//!   [`Engine::resume`]. Launching a game again is a new application, not a
//!   re-application, and is limited only by the interval above;
//! - an identity override is never requested while the physical model is
//!   unknown (no status, or no controller connected);
//! - after a failed command nothing is sent for [`FAILURE_BACKOFF`].

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::matching::{ExePattern, ProcessId, RunningSet};
use super::store::{Identity, ProfileConfig};
use crate::device::protocol::{
    remap_report, DongleStatus, RemapTable, RuntimeCommand, RuntimeMode, RuntimeStatus, RUNTIME_PART_IDENTITY, RUNTIME_PART_REMAP,
    RUNTIME_PART_SHORTCUTS, RUNTIME_SHORTCUTS_PER_COMMAND, SHORTCUT_SLOT_COUNT, SHORTCUT_SLOT_SIZE,
};

pub const FOREGROUND_DEBOUNCE: Duration = Duration::from_millis(800);
/// The firmware lease is 30 s; renew well inside it.
pub const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(5);
pub const IDENTITY_MIN_INTERVAL: Duration = Duration::from_secs(8);
/// Re-applications of a lost override that are tolerated within
/// [`FLAP_WINDOW`] (a resume from sleep or a re-plugged dongle each cost one).
/// Needing more means something keeps undoing the override, and every round
/// re-enumerates the controller under the running game.
pub const FLAP_REAPPLIES: usize = 2;
pub const FLAP_WINDOW: Duration = Duration::from_secs(300);
/// A status read this long after an identity command, on the same handle,
/// means the device did not re-enumerate (presented identity unchanged).
pub const SETTLE_MIN: Duration = Duration::from_secs(1);
pub const SETTLE_TIMEOUT: Duration = crate::device::REENUMERATION_WINDOW;
pub const FAILURE_BACKOFF: Duration = Duration::from_secs(2);

const MODE_NONE: u8 = 0xFF;

pub type ShortcutSlot = [u8; SHORTCUT_SLOT_SIZE];
pub type ShortcutTable = [ShortcutSlot; SHORTCUT_SLOT_COUNT];

/// An enabled profile, ready for matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledProfile {
    pub id: String,
    pub name: String,
    pub patterns: Vec<ExePattern>,
    pub identity: Identity,
    pub remap: Option<RemapTable>,
    pub shortcuts: Option<ShortcutTable>,
}

impl CompiledProfile {
    fn has_mapping(&self) -> bool {
        self.remap.is_some() || self.shortcuts.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledConfig {
    pub enabled: bool,
    pub exit_grace: Duration,
    /// Enabled profiles only, in priority order.
    pub profiles: Vec<CompiledProfile>,
}

impl Default for CompiledConfig {
    fn default() -> Self {
        Self::compile(&ProfileConfig::default())
    }
}

impl CompiledConfig {
    /// `config` is expected to be validated (see `store::normalize`); a blob
    /// of the wrong size is ignored here rather than trusted.
    pub fn compile(config: &ProfileConfig) -> Self {
        let profiles = config
            .profiles
            .iter()
            .filter(|p| p.enabled)
            .map(|p| CompiledProfile {
                id: p.id.clone(),
                name: p.name.clone(),
                patterns: p.executables.iter().map(|e| ExePattern::parse(e)).collect(),
                identity: p.identity,
                remap: p.remap.as_deref().and_then(|r| remap_report(r).ok()),
                shortcuts: p.shortcuts.as_ref().and_then(|slots| shortcut_table(slots)),
            })
            .collect();
        Self { enabled: config.enabled, exit_grace: Duration::from_secs(config.exit_grace_seconds.into()), profiles }
    }

    /// Whether the running-process set matters at all (keeps the watcher idle).
    pub fn watches_running(&self) -> bool {
        self.enabled && self.profiles.iter().any(|p| p.identity != Identity::Native && !p.patterns.is_empty())
    }

    /// Whether the foreground process matters at all.
    pub fn watches_foreground(&self) -> bool {
        self.enabled && self.profiles.iter().any(|p| p.has_mapping() && !p.patterns.is_empty())
    }

    pub fn identity_match(&self, running: &RunningSet) -> Option<&CompiledProfile> {
        self.profiles
            .iter()
            .find(|p| p.identity != Identity::Native && p.patterns.iter().any(|pattern| running.contains(pattern)))
    }

    pub fn mapping_match(&self, foreground: &ProcessId) -> Option<&CompiledProfile> {
        self.profiles
            .iter()
            .find(|p| p.has_mapping() && p.patterns.iter().any(|pattern| pattern.matches(foreground)))
    }

    fn profile(&self, id: &str) -> Option<&CompiledProfile> {
        self.profiles.iter().find(|p| p.id == id)
    }
}

fn shortcut_table(slots: &[Vec<u8>]) -> Option<ShortcutTable> {
    if slots.len() != SHORTCUT_SLOT_COUNT {
        return None;
    }
    let mut table = [[0u8; SHORTCUT_SLOT_SIZE]; SHORTCUT_SLOT_COUNT];
    for (out, slot) in table.iter_mut().zip(slots) {
        *out = slot.as_slice().try_into().ok()?;
    }
    Some(table)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessSnapshot {
    pub running: RunningSet,
    pub foreground: Option<ProcessId>,
}

pub struct Inputs<'a> {
    pub config: &'a CompiledConfig,
    pub processes: &'a ProcessSnapshot,
    /// The master pause (tray / setting).
    pub paused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityWant {
    /// Leave whatever the dongle has (physical model unknown).
    Keep,
    /// No identity override.
    Clear,
    Override(RuntimeMode),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desired {
    pub identity: IdentityWant,
    pub remap: Option<RemapTable>,
    pub shortcuts: Option<ShortcutTable>,
}

impl Default for Desired {
    fn default() -> Self {
        Self { identity: IdentityWant::Clear, remap: None, shortcuts: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Content<T> {
    /// Written by this session.
    Known(T),
    /// Active on the dongle, content unknown (left over, or half written).
    Unknown,
}

/// What the dongle's overlay is believed to be.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Overlay {
    /// Expected firmware counter after the last successful command.
    generation: u8,
    /// Identity override byte, `None` when the identity part is inactive.
    mode: Option<u8>,
    remap: Option<Content<RemapTable>>,
    shortcuts: Option<Content<ShortcutTable>>,
}

impl Overlay {
    fn parts(&self) -> u8 {
        let mut parts = 0;
        if self.mode.is_some() {
            parts |= RUNTIME_PART_IDENTITY;
        }
        if self.remap.is_some() {
            parts |= RUNTIME_PART_REMAP;
        }
        if self.shortcuts.is_some() {
            parts |= RUNTIME_PART_SHORTCUTS;
        }
        parts
    }

    /// An unexpected change can replace a table without changing its part bit.
    /// Trust cached bytes only while the firmware counter agrees with us.
    fn from_status(runtime: RuntimeStatus, previous: Option<Overlay>) -> Self {
        let RuntimeStatus { mode, parts, generation, .. } = runtime;
        let previous = previous.filter(|old| old.generation == generation).unwrap_or_default();
        Self {
            generation,
            mode: (parts & RUNTIME_PART_IDENTITY != 0 && mode != MODE_NONE).then_some(mode),
            remap: (parts & RUNTIME_PART_REMAP != 0).then(|| previous.remap.unwrap_or(Content::Unknown)),
            shortcuts: (parts & RUNTIME_PART_SHORTCUTS != 0).then(|| previous.shortcuts.unwrap_or(Content::Unknown)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FirmwareSupport {
    /// No device, or no status read yet.
    Unknown,
    Supported,
    /// Status layout older than version 1: no runtime profile.
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SuspendReason {
    /// The identity had to be applied too often (flap breaker).
    IdentityFlapping,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayParts {
    /// `dualsense` / `dualsenseEdge` override, or `null` for none.
    pub identity: Option<Identity>,
    pub remap: bool,
    pub shortcuts: bool,
}

/// What the UI and the tray show. Emitted on every change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineState {
    /// Master switch from the profile document.
    pub enabled: bool,
    pub paused: bool,
    pub suspended: Option<SuspendReason>,
    pub firmware: FirmwareSupport,
    pub device_present: bool,
    /// Physical controller model, when the firmware reports it.
    pub controller: Option<Identity>,
    /// Profile the identity follows (running, or within the exit grace).
    pub identity_profile_id: Option<String>,
    pub identity_profile_name: Option<String>,
    /// Its processes exited; the override is held for the exit grace.
    pub identity_lingering: bool,
    /// Profile the mapping follows (foreground).
    pub mapping_profile_id: Option<String>,
    pub mapping_profile_name: Option<String>,
    /// Debounced foreground executable, while any profile has a mapping.
    pub foreground: Option<String>,
    pub desired: OverlayParts,
    /// What the dongle reports (or what we wrote since its last status).
    pub applied: OverlayParts,
}

#[derive(Debug, Clone)]
struct Hold {
    profile_id: String,
    identity: Identity,
    last_seen: Instant,
    running: bool,
}

pub struct Engine {
    present: bool,
    /// Last status, whether or not it predates our last command.
    status: Option<DongleStatus>,
    /// `None` until a supported status was read on the current connection.
    overlay: Option<Overlay>,
    /// Since an identity command, until the device settled.
    settling_since: Option<Instant>,
    last_command_at: Option<Instant>,
    last_identity_at: Option<Instant>,
    /// Bumped whenever a new identity hold starts (a game launch, or a
    /// different profile taking over); unchanged while one hold persists.
    hold_epoch: u64,
    /// The hold the last `SetMode` was sent for. A `SetMode` for the same
    /// hold is a re-application: the dongle lost what we had written.
    applied_epoch: Option<u64>,
    identity_reapplies: VecDeque<Instant>,
    backoff_until: Option<Instant>,
    /// The table the planned two-part shortcut write carries.
    pending_shortcuts: Option<ShortcutTable>,

    fg_candidate: Option<ProcessId>,
    fg_since: Option<Instant>,
    fg_stable: Option<ProcessId>,
    /// The foreground has been stable at least once since start.
    fg_settled: bool,
    hold: Option<Hold>,
    mapping_profile: Option<(String, String)>,
    identity_profile_name: Option<String>,
    suspended: Option<SuspendReason>,
    desired: Desired,
    enabled: bool,
    paused: bool,
    watching_foreground: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            present: false,
            status: None,
            overlay: None,
            settling_since: None,
            last_command_at: None,
            last_identity_at: None,
            hold_epoch: 0,
            applied_epoch: None,
            identity_reapplies: VecDeque::new(),
            backoff_until: None,
            pending_shortcuts: None,
            fg_candidate: None,
            fg_since: None,
            fg_stable: None,
            fg_settled: false,
            hold: None,
            mapping_profile: None,
            identity_profile_name: None,
            suspended: None,
            desired: Desired::default(),
            enabled: true,
            paused: false,
            watching_foreground: false,
        }
    }

    // ---- device signals -------------------------------------------------

    /// A verified dongle connected; `status` was read on the new handle, so it
    /// is newer than anything we sent on the old one.
    pub fn on_connected(&mut self, status: Option<DongleStatus>) {
        self.present = true;
        self.settling_since = None;
        let previous = self.overlay.take();
        self.status = status;
        self.overlay = self.status.as_ref().and_then(supported_runtime).map(|r| Overlay::from_status(r, previous));
    }

    /// `expected`: after an identity / reconnect command. The overlay
    /// survives that; after an unplanned disconnect forget what we wrote.
    pub fn on_disconnected(&mut self, expected: bool) {
        self.present = false;
        self.status = None;
        if !expected {
            self.overlay = None;
            self.settling_since = None;
        }
        // An expected disconnect keeps `settling_since` and the overlay belief:
        // nothing is sent until the next `Connected` anyway, which ends it.
    }

    /// A status poll, read by the device worker at `read_at`. A read that
    /// predates our last command does not tell us what that command did, so
    /// it only updates the link / firmware information.
    pub fn on_status(&mut self, status: DongleStatus, read_at: Instant) {
        if !self.present {
            return;
        }
        let fresh = self.last_command_at.is_none_or(|sent| read_at > sent);
        let runtime = supported_runtime(&status);
        self.status = Some(status);
        if !fresh {
            return;
        }
        self.overlay = runtime.map(|r| Overlay::from_status(r, self.overlay.take()));
        if let Some(since) = self.settling_since {
            if read_at >= since + SETTLE_MIN {
                // Same handle, well after the command: no re-enumeration.
                self.settling_since = None;
            }
        }
    }

    // ---- control ----------------------------------------------------------

    /// Re-enables identity driving after the flap breaker tripped.
    pub fn resume(&mut self) {
        self.suspended = None;
        self.identity_reapplies.clear();
        self.applied_epoch = None;
    }

    pub fn firmware(&self) -> FirmwareSupport {
        match &self.status {
            None => FirmwareSupport::Unknown,
            Some(status) if supported_runtime(status).is_some() => FirmwareSupport::Supported,
            Some(_) => FirmwareSupport::Unsupported,
        }
    }

    /// The physical controller: `Some(true)` for an Edge, `None` if unknown.
    fn real_edge(&self) -> Option<bool> {
        let link = self.status.as_ref()?.link?;
        link.controller_connected.then_some(link.real_edge)
    }

    // ---- decision -----------------------------------------------------------

    /// Re-evaluates the desired overlay and returns the commands that move
    /// the dongle towards it, in order. The caller sends them one by one,
    /// reports each with [`Engine::on_sent`] and stops at the first failure.
    pub fn tick(&mut self, inputs: &Inputs<'_>, now: Instant) -> Vec<RuntimeCommand> {
        let config = inputs.config;
        self.enabled = config.enabled;
        self.paused = inputs.paused;
        self.watching_foreground = config.watches_foreground();
        let active = config.enabled && !inputs.paused;

        // Foreground, debounced.
        if inputs.processes.foreground != self.fg_candidate || self.fg_since.is_none() {
            self.fg_candidate = inputs.processes.foreground.clone();
            self.fg_since = Some(now);
        }
        if self.fg_since.is_some_and(|since| now.duration_since(since) >= FOREGROUND_DEBOUNCE) {
            self.fg_stable = self.fg_candidate.clone();
            self.fg_settled = true;
        }

        self.update_hold(config, &inputs.processes.running, active, now);
        self.identity_profile_name =
            self.hold.as_ref().and_then(|h| config.profile(&h.profile_id)).map(|p| p.name.clone());

        let mapping = if active { self.fg_stable.as_ref().and_then(|fg| config.mapping_match(fg)) } else { None };
        self.mapping_profile = mapping.map(|p| (p.id.clone(), p.name.clone()));
        self.desired = Desired {
            identity: self.identity_want(active),
            remap: mapping.and_then(|p| p.remap),
            shortcuts: mapping.and_then(|p| p.shortcuts),
        };

        if !self.may_send(now) {
            return Vec::new();
        }
        self.plan(now)
    }

    fn update_hold(&mut self, config: &CompiledConfig, running: &RunningSet, active: bool, now: Instant) {
        if !active {
            self.hold = None;
            return;
        }
        if let Some(profile) = config.identity_match(running) {
            let same_hold =
                self.hold.as_ref().is_some_and(|h| h.profile_id == profile.id && h.identity == profile.identity);
            if !same_hold {
                self.hold_epoch += 1;
            }
            self.hold =
                Some(Hold { profile_id: profile.id.clone(), identity: profile.identity, last_seen: now, running: true });
            return;
        }
        let Some(hold) = self.hold.as_mut() else { return };
        let unchanged = config.profile(&hold.profile_id).is_some_and(|p| p.identity == hold.identity);
        if !unchanged || now.duration_since(hold.last_seen) >= config.exit_grace {
            self.hold = None;
        } else {
            hold.running = false;
        }
    }

    fn identity_want(&self, active: bool) -> IdentityWant {
        if !active || self.suspended.is_some() {
            return IdentityWant::Clear;
        }
        let Some(wants_edge) = self.hold.as_ref().and_then(|h| h.identity.wants_edge()) else {
            return IdentityWant::Clear;
        };
        match self.real_edge() {
            None => IdentityWant::Keep,
            Some(real_edge) if real_edge == wants_edge => IdentityWant::Clear,
            Some(_) => IdentityWant::Override(if wants_edge { RuntimeMode::DualSenseEdge } else { RuntimeMode::DualSense }),
        }
    }

    /// Present, extended status, settled, not backing off.
    fn may_send(&mut self, now: Instant) -> bool {
        if !self.present || self.overlay.is_none() || self.firmware() != FirmwareSupport::Supported {
            return false;
        }
        if let Some(since) = self.settling_since {
            if now.duration_since(since) < SETTLE_TIMEOUT {
                return false;
            }
            self.settling_since = None;
        }
        self.backoff_until.is_none_or(|until| now >= until)
    }

    fn plan(&mut self, now: Instant) -> Vec<RuntimeCommand> {
        let Some(overlay) = self.overlay.clone() else { return Vec::new() };
        let mut commands = Vec::new();
        let mut clear = 0u8;

        // Until the foreground has been stable once (startup), leave the
        // mapping parts alone rather than clear what may be wanted a moment later.
        if self.fg_settled {
            self.plan_mapping(&overlay, &mut commands, &mut clear);
        }
        if clear != 0 {
            commands.insert(0, RuntimeCommand::Clear(clear));
        }

        // Identity last: it may re-enumerate, after which nothing is sent
        // until the device settled. The mapping survives re-enumeration.
        if let Some(identity) = self.plan_identity(&overlay, now) {
            commands.push(identity);
        } else if commands.is_empty() && self.keepalive_due(&overlay, now) {
            commands.push(RuntimeCommand::Keepalive);
        }
        commands
    }

    fn plan_mapping(&mut self, overlay: &Overlay, commands: &mut Vec<RuntimeCommand>, clear: &mut u8) {
        match (&self.desired.remap, &overlay.remap) {
            (Some(want), Some(Content::Known(have))) if want == have => {}
            (Some(want), _) => commands.push(RuntimeCommand::SetRemap(*want)),
            (None, Some(_)) => *clear |= RUNTIME_PART_REMAP,
            (None, None) => {}
        }
        match (&self.desired.shortcuts, &overlay.shortcuts) {
            (Some(want), Some(Content::Known(have))) if want == have => {}
            (Some(want), _) => {
                self.pending_shortcuts = Some(*want);
                let (head, tail) = want.split_at(RUNTIME_SHORTCUTS_PER_COMMAND);
                commands.push(RuntimeCommand::SetShortcuts { first: 0, slots: head.to_vec() });
                commands.push(RuntimeCommand::SetShortcuts {
                    first: RUNTIME_SHORTCUTS_PER_COMMAND as u8,
                    slots: tail.to_vec(),
                });
            }
            (None, Some(_)) => *clear |= RUNTIME_PART_SHORTCUTS,
            (None, None) => {}
        }
    }

    fn plan_identity(&mut self, overlay: &Overlay, now: Instant) -> Option<RuntimeCommand> {
        let command = match self.desired.identity {
            IdentityWant::Keep => None,
            IdentityWant::Clear => overlay.mode.is_some().then_some(RuntimeCommand::Clear(RUNTIME_PART_IDENTITY)),
            IdentityWant::Override(mode) => {
                (overlay.mode != Some(mode.byte())).then_some(RuntimeCommand::SetMode(mode))
            }
        }?;
        if self.last_identity_at.is_some_and(|at| now.duration_since(at) < IDENTITY_MIN_INTERVAL) {
            return None;
        }
        if matches!(command, RuntimeCommand::SetMode(_)) && self.is_reapplication() {
            while self.identity_reapplies.front().is_some_and(|at| now.duration_since(*at) >= FLAP_WINDOW) {
                self.identity_reapplies.pop_front();
            }
            if self.identity_reapplies.len() >= FLAP_REAPPLIES {
                log::warn!(
                    "the identity override was lost more than {FLAP_REAPPLIES} times within {}s; \
                     suspending identity switching",
                    FLAP_WINDOW.as_secs()
                );
                self.suspended = Some(SuspendReason::IdentityFlapping);
                self.desired.identity = IdentityWant::Clear;
                return overlay.mode.is_some().then_some(RuntimeCommand::Clear(RUNTIME_PART_IDENTITY));
            }
        }
        Some(command)
    }

    /// A `SetMode` now would be for the hold the previous one was sent for.
    fn is_reapplication(&self) -> bool {
        self.applied_epoch == Some(self.hold_epoch)
    }

    fn keepalive_due(&self, overlay: &Overlay, now: Instant) -> bool {
        let mut wanted = 0u8;
        match self.desired.identity {
            IdentityWant::Override(_) | IdentityWant::Keep => wanted |= RUNTIME_PART_IDENTITY,
            IdentityWant::Clear => {}
        }
        if self.desired.remap.is_some() {
            wanted |= RUNTIME_PART_REMAP;
        }
        if self.desired.shortcuts.is_some() {
            wanted |= RUNTIME_PART_SHORTCUTS;
        }
        overlay.parts() & wanted != 0
            && self.last_command_at.is_none_or(|at| now.duration_since(at) >= KEEPALIVE_INTERVAL)
    }

    /// Records a command the caller sent (`ok`: the device accepted the
    /// write). Unsent commands from a plan must not be reported.
    pub fn on_sent(&mut self, command: &RuntimeCommand, ok: bool, now: Instant) {
        self.last_command_at = Some(now);
        let identity = match command {
            RuntimeCommand::SetMode(_) => true,
            RuntimeCommand::Clear(parts) => *parts == 0 || parts & RUNTIME_PART_IDENTITY != 0,
            _ => false,
        };
        if identity {
            self.last_identity_at = Some(now);
            self.settling_since = Some(now);
        }
        if let RuntimeCommand::SetMode(_) = command {
            if self.is_reapplication() {
                self.identity_reapplies.push_back(now);
            }
            self.applied_epoch = Some(self.hold_epoch);
        }
        if !ok {
            self.backoff_until = Some(now + FAILURE_BACKOFF);
            if let (RuntimeCommand::SetShortcuts { .. }, Some(overlay)) = (command, self.overlay.as_mut()) {
                if overlay.shortcuts.is_some() {
                    overlay.shortcuts = Some(Content::Unknown);
                }
            }
            return;
        }
        let Some(overlay) = self.overlay.as_mut() else { return };
        // runtime_profile.cpp increments once per write (including each
        // shortcut chunk and clear). A keepalive only renews the lease.
        if !matches!(command, RuntimeCommand::Keepalive) {
            overlay.generation = overlay.generation.wrapping_add(1);
        }
        match command {
            RuntimeCommand::SetMode(mode) => {
                overlay.mode = (*mode != RuntimeMode::NoOverride).then_some(mode.byte());
            }
            RuntimeCommand::Clear(parts) => {
                let parts = if *parts == 0 { 0xFF } else { *parts };
                if parts & RUNTIME_PART_IDENTITY != 0 {
                    overlay.mode = None;
                }
                if parts & RUNTIME_PART_REMAP != 0 {
                    overlay.remap = None;
                }
                if parts & RUNTIME_PART_SHORTCUTS != 0 {
                    overlay.shortcuts = None;
                }
            }
            RuntimeCommand::SetRemap(table) => overlay.remap = Some(Content::Known(*table)),
            RuntimeCommand::SetShortcuts { first, slots } => {
                let complete = *first as usize == RUNTIME_SHORTCUTS_PER_COMMAND
                    && overlay.shortcuts.is_some()
                    && self.pending_shortcuts.is_some_and(|p| p[RUNTIME_SHORTCUTS_PER_COMMAND..] == slots[..]);
                overlay.shortcuts = Some(match (complete, self.pending_shortcuts) {
                    (true, Some(table)) => Content::Known(table),
                    _ => Content::Unknown,
                });
            }
            RuntimeCommand::Keepalive => {}
        }
    }

    /// Best-effort cleanup when the app quits: clear every part the dongle
    /// carries, except an identity that was changed too recently (the lease
    /// drops it within 30 s instead). Empty when nothing may be sent.
    pub fn shutdown_commands(&mut self, now: Instant) -> Vec<RuntimeCommand> {
        if !self.may_send(now) {
            return Vec::new();
        }
        let Some(overlay) = &self.overlay else { return Vec::new() };
        let mut parts = overlay.parts();
        if self.last_identity_at.is_some_and(|at| now.duration_since(at) < IDENTITY_MIN_INTERVAL) {
            parts &= !RUNTIME_PART_IDENTITY;
        }
        if parts == 0 {
            Vec::new()
        } else {
            vec![RuntimeCommand::Clear(parts)]
        }
    }

    pub fn state(&self) -> EngineState {
        let applied = self.overlay.as_ref().map_or_else(OverlayParts::default, |o| OverlayParts {
            identity: o.mode.and_then(identity_of),
            remap: o.remap.is_some(),
            shortcuts: o.shortcuts.is_some(),
        });
        let desired_identity = match self.desired.identity {
            IdentityWant::Override(mode) => identity_of(mode.byte()),
            IdentityWant::Keep => applied.identity,
            IdentityWant::Clear => None,
        };
        EngineState {
            enabled: self.enabled,
            paused: self.paused,
            suspended: self.suspended,
            firmware: self.firmware(),
            device_present: self.present,
            controller: self.real_edge().map(|edge| if edge { Identity::DualsenseEdge } else { Identity::Dualsense }),
            identity_profile_id: self.hold.as_ref().map(|h| h.profile_id.clone()),
            identity_profile_name: self.identity_profile_name.clone(),
            identity_lingering: self.hold.as_ref().is_some_and(|h| !h.running),
            mapping_profile_id: self.mapping_profile.as_ref().map(|(id, _)| id.clone()),
            mapping_profile_name: self.mapping_profile.as_ref().map(|(_, name)| name.clone()),
            foreground: if self.watching_foreground { self.fg_stable.as_ref().map(|p| p.name.clone()) } else { None },
            desired: OverlayParts {
                identity: desired_identity,
                remap: self.desired.remap.is_some(),
                shortcuts: self.desired.shortcuts.is_some(),
            },
            applied,
        }
    }
}

fn supported_runtime(status: &DongleStatus) -> Option<RuntimeStatus> {
    if status.status_version < 1 {
        return None;
    }
    status.runtime
}

fn identity_of(mode: u8) -> Option<Identity> {
    match mode {
        0x00 => Some(Identity::Dualsense),
        0x01 => Some(Identity::DualsenseEdge),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::protocol::{parse_extended_status, parse_legacy_status};
    use crate::profiles::store::Profile;

    const ID: u8 = RUNTIME_PART_IDENTITY;
    const REMAP: u8 = RUNTIME_PART_REMAP;
    const SHORTCUTS: u8 = RUNTIME_PART_SHORTCUTS;
    const LEASE: Duration = Duration::from_secs(30);

    /// Firmware model: applies commands like `runtime_profile.cpp`.
    struct FakeDongle {
        real_edge: bool,
        generation: u8,
        mode: u8,
        parts: u8,
        lease_until: Instant,
        remap: Option<RemapTable>,
        shortcuts: ShortcutTable,
    }

    impl FakeDongle {
        fn new(real_edge: bool, now: Instant) -> Self {
            Self {
                real_edge,
                generation: 0,
                mode: MODE_NONE,
                parts: 0,
                lease_until: now,
                remap: None,
                shortcuts: [[0xFF, 0, 0, 0, 0, 0, 0]; 9],
            }
        }

        fn apply(&mut self, command: &RuntimeCommand, now: Instant) {
            if !matches!(command, RuntimeCommand::Keepalive) {
                self.generation = self.generation.wrapping_add(1);
            }
            match command {
                RuntimeCommand::SetMode(mode) => {
                    self.mode = mode.byte();
                    if self.mode == MODE_NONE {
                        self.parts &= !ID;
                    } else {
                        self.parts |= ID;
                    }
                }
                RuntimeCommand::SetRemap(table) => {
                    self.remap = Some(*table);
                    self.parts |= REMAP;
                }
                RuntimeCommand::SetShortcuts { first, slots } => {
                    if self.parts & SHORTCUTS == 0 {
                        self.shortcuts = [[0xFF, 0, 0, 0, 0, 0, 0]; 9];
                    }
                    for (i, slot) in slots.iter().enumerate() {
                        self.shortcuts[*first as usize + i] = *slot;
                    }
                    self.parts |= SHORTCUTS;
                }
                RuntimeCommand::Keepalive => {}
                RuntimeCommand::Clear(parts) => {
                    let parts = if *parts == 0 { 0x07 } else { *parts };
                    if parts & ID != 0 {
                        self.mode = MODE_NONE;
                    }
                    self.parts &= !parts;
                }
            }
            if self.parts != 0 {
                self.lease_until = now + LEASE;
            }
        }

        fn status(&mut self, now: Instant) -> DongleStatus {
            if self.parts != 0 && now >= self.lease_until {
                self.parts = 0;
                self.mode = MODE_NONE;
                self.generation = self.generation.wrapping_add(1);
            }
            let mut status = status_bytes(self.real_edge, self.mode, self.parts);
            status.runtime.as_mut().unwrap().generation = self.generation;
            status
        }
    }

    fn status_bytes(real_edge: bool, mode: u8, parts: u8) -> DongleStatus {
        let mut payload = [0u8; 63];
        let link = 0x01 | if real_edge { 0x02 } else { 0 };
        payload[..12].copy_from_slice(&[0xC4, 0x80, 1, link, 8, 0, 0, mode, parts, 30, 1, 0]);
        parse_extended_status(&payload).unwrap()
    }

    struct Harness {
        engine: Engine,
        config: CompiledConfig,
        snapshot: ProcessSnapshot,
        paused: bool,
        now: Instant,
        dongle: FakeDongle,
        /// Commands that reach the device fail while set.
        failing: bool,
    }

    impl Harness {
        fn new(profiles: Vec<Profile>, real_edge: bool) -> Self {
            let config = ProfileConfig { profiles, ..Default::default() };
            let now = Instant::now();
            Self {
                engine: Engine::new(),
                config: CompiledConfig::compile(&config),
                snapshot: ProcessSnapshot::default(),
                paused: false,
                now,
                dongle: FakeDongle::new(real_edge, now),
                failing: false,
            }
        }

        fn connected(profiles: Vec<Profile>, real_edge: bool) -> Self {
            let mut h = Self::new(profiles, real_edge);
            h.connect();
            h
        }

        fn connect(&mut self) {
            let status = self.dongle.status(self.now);
            self.engine.on_connected(Some(status));
        }

        fn set_grace(&mut self, seconds: u64) {
            self.config.exit_grace = Duration::from_secs(seconds);
        }

        fn advance(&mut self, millis: u64) {
            self.now += Duration::from_millis(millis);
        }

        /// A status poll read now.
        fn poll(&mut self) {
            let status = self.dongle.status(self.now);
            self.engine.on_status(status, self.now);
        }

        fn running(&mut self, names: &[&str]) {
            self.snapshot.running = names.iter().map(|n| ProcessId::new(n, None)).collect();
        }

        fn foreground(&mut self, name: Option<&str>) {
            self.snapshot.foreground = name.map(|n| ProcessId::new(n, None));
        }

        /// One engine tick; sends like the service does.
        fn tick(&mut self) -> Vec<RuntimeCommand> {
            let inputs = Inputs { config: &self.config, processes: &self.snapshot, paused: self.paused };
            let planned = self.engine.tick(&inputs, self.now);
            let mut sent = Vec::new();
            for command in planned {
                let ok = !self.failing;
                if ok {
                    self.dongle.apply(&command, self.now);
                }
                self.engine.on_sent(&command, ok, self.now);
                sent.push(command);
                if !ok {
                    break;
                }
            }
            sent
        }

        /// Ticks every 250 ms for `millis`, polling status every 2 s like the
        /// device worker; returns everything sent.
        fn run_for(&mut self, millis: u64) -> Vec<RuntimeCommand> {
            let mut sent = Vec::new();
            let mut elapsed = 0;
            while elapsed < millis {
                self.advance(250);
                elapsed += 250;
                if elapsed % 2000 == 0 {
                    self.poll();
                }
                sent.extend(self.tick());
            }
            sent
        }

        /// The identity command re-enumerates: the device drops off and comes
        /// back with the overlay intact.
        fn reenumerate(&mut self) {
            self.engine.on_disconnected(true);
            self.advance(1500);
            self.connect();
        }
    }

    fn game(id: &str, exe: &str, identity: Identity) -> Profile {
        Profile {
            id: id.into(),
            name: format!("Game {id}"),
            enabled: true,
            executables: vec![exe.into()],
            identity,
            remap: None,
            shortcuts: None,
        }
    }

    fn remap_table(seed: u8) -> Vec<u8> {
        (0..28u8).map(|i| if i == 0 { seed } else { i }).collect()
    }

    fn shortcut_slots(seed: u8) -> Vec<Vec<u8>> {
        (0..9u8).map(|i| vec![seed, i, 0, 0x04, 0x2B, 0, 0x04]).collect()
    }

    fn mapped(id: &str, exe: &str, remap: Option<u8>, shortcuts: Option<u8>) -> Profile {
        Profile { remap: remap.map(remap_table), shortcuts: shortcuts.map(shortcut_slots), ..game(id, exe, Identity::Native) }
    }

    fn set_mode_count(commands: &[RuntimeCommand]) -> usize {
        commands.iter().filter(|c| matches!(c, RuntimeCommand::SetMode(_))).count()
    }

    #[test]
    fn identity_follows_running_in_priority_order() {
        let mut h = Harness::connected(
            vec![
                game("a", "A.exe", Identity::Dualsense),
                game("b", "b.exe", Identity::DualsenseEdge),
            ],
            true,
        );
        h.running(&["explorer.exe"]);
        assert!(h.tick().is_empty(), "nothing matches");

        h.running(&["B.EXE", "a.exe"]);
        assert_eq!(h.tick(), vec![RuntimeCommand::SetMode(RuntimeMode::DualSense)], "first profile wins");
        let state = h.engine.state();
        assert_eq!(state.identity_profile_id.as_deref(), Some("a"));
        assert_eq!(state.identity_profile_name.as_deref(), Some("Game a"));
        assert_eq!(state.desired.identity, Some(Identity::Dualsense));
        assert_eq!(state.applied.identity, Some(Identity::Dualsense));
    }

    #[test]
    fn path_entries_match_only_that_file() {
        let mut profile = game("a", "C:/Games/A/game.exe", Identity::Dualsense);
        profile.executables.push("other.exe".into());
        let mut h = Harness::connected(vec![profile], true);
        h.snapshot.running = [ProcessId::new("game.exe", Some("D:\\Elsewhere\\game.exe"))].into_iter().collect();
        assert!(h.tick().is_empty());
        h.snapshot.running = [ProcessId::new("Game.exe", Some("c:\\games\\a\\GAME.EXE"))].into_iter().collect();
        assert_eq!(h.tick(), vec![RuntimeCommand::SetMode(RuntimeMode::DualSense)]);
    }

    #[test]
    fn requesting_the_real_model_is_not_an_override() {
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], false);
        h.running(&["a.exe"]);
        assert!(h.run_for(10_000).is_empty(), "a DualSense is already a DualSense");
        let state = h.engine.state();
        assert_eq!(state.identity_profile_id.as_deref(), Some("a"));
        assert_eq!(state.desired.identity, None);
        assert_eq!(state.controller, Some(Identity::Dualsense));

        let mut native = Harness::connected(vec![game("n", "n.exe", Identity::Native)], true);
        native.running(&["n.exe"]);
        assert!(native.run_for(10_000).is_empty());
        assert_eq!(native.engine.state().identity_profile_id, None);
    }

    #[test]
    fn identity_is_held_for_the_exit_grace() {
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        h.set_grace(10);
        h.running(&["a.exe"]);
        assert_eq!(set_mode_count(&h.tick()), 1);
        h.reenumerate();
        let running = h.run_for(20_000);
        assert!(running.iter().all(|c| *c == RuntimeCommand::Keepalive), "{running:?}");

        h.running(&[]);
        let during_grace = h.run_for(9_750);
        assert!(!during_grace.contains(&RuntimeCommand::Clear(ID)), "{during_grace:?}");
        assert!(h.engine.state().identity_lingering);

        // A launcher restarting the game within the grace changes nothing.
        h.running(&["a.exe"]);
        assert!(!h.run_for(500).iter().any(|c| matches!(c, RuntimeCommand::SetMode(_) | RuntimeCommand::Clear(_))));
        h.running(&[]);
        let after = h.run_for(10_250);
        assert_eq!(after.iter().filter(|c| **c == RuntimeCommand::Clear(ID)).count(), 1, "{after:?}");
        assert_eq!(h.engine.state().identity_profile_id, None);
    }

    #[test]
    fn keepalive_every_five_seconds_while_something_is_desired() {
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        h.running(&["a.exe"]);
        h.tick();
        h.reenumerate();
        let sent = h.run_for(60_000);
        assert!(sent.iter().all(|c| *c == RuntimeCommand::Keepalive), "{sent:?}");
        assert!((11..=12).contains(&sent.len()), "{} keepalives in 60 s", sent.len());
        assert_eq!(h.dongle.parts, ID, "lease kept alive");

        let mut idle = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        assert!(idle.run_for(60_000).is_empty(), "no keepalive with nothing desired");
    }

    #[test]
    fn identity_never_follows_focus() {
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        h.foreground(Some("a.exe"));
        assert!(h.run_for(5_000).is_empty(), "foreground alone does not switch identity");

        h.running(&["a.exe"]);
        assert_eq!(set_mode_count(&h.run_for(500)), 1);
        h.reenumerate();
        for fg in [Some("browser.exe"), None, Some("a.exe"), Some("discord.exe")] {
            h.foreground(fg);
            let sent = h.run_for(3_000);
            assert!(
                !sent.iter().any(|c| matches!(c, RuntimeCommand::SetMode(_) | RuntimeCommand::Clear(_))),
                "{sent:?}"
            );
        }
    }

    #[test]
    fn mapping_follows_the_debounced_foreground() {
        let mut h = Harness::connected(vec![mapped("m", "game.exe", Some(5), None)], false);
        h.foreground(Some("game.exe"));
        assert!(h.tick().is_empty(), "first sight starts the debounce");
        h.advance(500);
        assert!(h.tick().is_empty(), "500 ms is not stable yet");
        h.advance(300);
        let table = remap_report(&remap_table(5)).unwrap();
        assert_eq!(h.tick(), vec![RuntimeCommand::SetRemap(table)]);
        assert_eq!(h.engine.state().mapping_profile_id.as_deref(), Some("m"));
        assert_eq!(h.engine.state().foreground.as_deref(), Some("game.exe"));

        // A quick alt-tab and back does nothing.
        h.foreground(Some("browser.exe"));
        h.advance(400);
        assert!(h.tick().is_empty());
        h.foreground(Some("game.exe"));
        h.advance(400);
        assert!(h.tick().is_empty());
        h.advance(500);
        assert!(h.tick().is_empty(), "same table, nothing to send");

        h.foreground(Some("browser.exe"));
        h.tick();
        h.advance(800);
        assert_eq!(h.tick(), vec![RuntimeCommand::Clear(REMAP)], "global mapping applies again");
        assert_eq!(h.engine.state().mapping_profile_id, None);
    }

    #[test]
    fn extended_mapping_survives_profile_save_and_switches_back_to_legacy() {
        let mut extended = remap_table(5);
        extended.extend([27; 8]);
        extended.push(0xa1);
        extended.extend([27; 8]);
        extended.extend([95; 8]);
        extended.extend([0x80, 0xa2]);
        extended[28] = 12;
        extended[44] = 19;
        extended[52] = 65;
        let mut first = mapped("new", "new.exe", None, None);
        first.remap = Some(extended.clone());
        let config = super::super::store::normalize(ProfileConfig {
            profiles: vec![first, mapped("old", "old.exe", Some(5), None)],
            ..Default::default()
        }).unwrap();
        let mut h = Harness::connected(config.profiles, false);
        h.foreground(Some("new.exe"));
        let sent = h.run_for(1500);
        assert_eq!(sent.len(), 1);
        assert_eq!(&sent[0].encode().unwrap()[1..56], &extended);

        h.foreground(Some("old.exe"));
        let legacy = h.run_for(1500);
        assert_eq!(legacy.len(), 1);
        assert_eq!(&legacy[0].encode().unwrap()[29..], &[0; 34]);
    }

    #[test]
    fn shortcuts_go_out_as_eight_plus_one() {
        let mut h = Harness::connected(vec![mapped("s", "game.exe", None, Some(3))], false);
        h.foreground(Some("game.exe"));
        let sent = h.run_for(1_500);
        let slots = shortcut_slots(3);
        let slot = |i: usize| -> ShortcutSlot { slots[i].as_slice().try_into().unwrap() };
        assert_eq!(
            sent,
            vec![
                RuntimeCommand::SetShortcuts { first: 0, slots: (0..8).map(slot).collect() },
                RuntimeCommand::SetShortcuts { first: 8, slots: vec![slot(8)] },
            ]
        );
        for command in &sent {
            command.encode().expect("fits one report");
        }
        assert_eq!(h.dongle.shortcuts[8], slot(8));
        assert!(h.run_for(3_000).iter().all(|c| *c == RuntimeCommand::Keepalive), "complete, not re-sent");
    }

    #[test]
    fn half_written_shortcuts_are_rewritten() {
        let mut h = Harness::connected(vec![mapped("s", "game.exe", None, Some(3))], false);
        h.foreground(Some("game.exe"));
        h.run_for(750);
        h.advance(300);
        // First chunk lands, second fails.
        let inputs = Inputs { config: &h.config, processes: &h.snapshot, paused: false };
        let planned = h.engine.tick(&inputs, h.now);
        assert_eq!(planned.len(), 2);
        h.dongle.apply(&planned[0], h.now);
        h.engine.on_sent(&planned[0], true, h.now);
        h.engine.on_sent(&planned[1], false, h.now);
        assert!(h.tick().is_empty(), "backing off after the failure");
        h.advance(FAILURE_BACKOFF.as_millis() as u64);
        let retry = h.tick();
        assert_eq!(retry.len(), 2, "both chunks again: {retry:?}");
    }

    #[test]
    fn switching_mapping_profiles_sends_only_the_difference() {
        let mut h = Harness::connected(
            vec![mapped("both", "a.exe", Some(1), Some(1)), mapped("remap", "b.exe", Some(2), None)],
            true,
        );
        h.foreground(Some("a.exe"));
        let first = h.run_for(1_500);
        assert_eq!(first.len(), 3, "remap + two shortcut chunks: {first:?}");
        h.foreground(Some("b.exe"));
        let second = h.run_for(1_500);
        let table = remap_report(&remap_table(2)).unwrap();
        assert_eq!(second, vec![RuntimeCommand::Clear(SHORTCUTS), RuntimeCommand::SetRemap(table)]);
    }

    #[test]
    fn unexpected_generation_invalidates_tables_even_when_parts_are_unchanged() {
        let mut h = Harness::new(vec![mapped("a", "game.exe", Some(9), Some(3))], false);
        h.dongle.generation = 254;
        h.connect();
        h.foreground(Some("game.exe"));
        let first = h.run_for(2_000);
        assert_eq!(first.len(), 3); // One remap and two shortcut chunks wrap to 1.
        assert_eq!(h.dongle.generation, 1);
        h.reenumerate();
        assert_eq!(h.run_for(4_000), vec![RuntimeCommand::Keepalive]);

        // Another host command overwrites the remap. Status cannot tell us
        // which table changed, so restore both once.
        h.dongle.apply(&RuntimeCommand::SetRemap(remap_report(&[0; 28]).unwrap()), h.now);
        h.poll();
        assert_eq!(h.tick(), first);
        assert!(h.run_for(2_000).is_empty());
    }

    #[test]
    fn lost_overlay_is_reapplied() {
        let mut h = Harness::connected(
            vec![Profile { remap: Some(remap_table(9)), ..game("a", "a.exe", Identity::Dualsense) }],
            true,
        );
        h.running(&["a.exe"]);
        h.foreground(Some("a.exe"));
        let first = h.run_for(1_000);
        assert_eq!(set_mode_count(&first), 1);
        h.reenumerate();
        h.run_for(1_000);
        assert_eq!(h.dongle.parts, ID | REMAP);

        // The dongle rebooted (overlay gone) without the app noticing a disconnect.
        h.dongle = FakeDongle::new(true, h.now);
        h.advance(20_000);
        let reapplied = h.run_for(2_000);
        let table = remap_report(&remap_table(9)).unwrap();
        assert!(reapplied.contains(&RuntimeCommand::SetRemap(table)), "{reapplied:?}");
        assert_eq!(set_mode_count(&reapplied), 1);
        assert_eq!(h.dongle.parts, ID | REMAP);
    }

    #[test]
    fn a_status_read_before_our_command_is_not_evidence() {
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        let stale = h.dongle.status(h.now);
        let read_at = h.now;
        h.running(&["a.exe"]);
        h.advance(100);
        assert_eq!(set_mode_count(&h.tick()), 1);
        // The poll that was read just before the command arrives afterwards.
        h.engine.on_status(stale, read_at);
        h.advance(SETTLE_TIMEOUT.as_millis() as u64 + 8_000);
        let sent = h.tick();
        assert_eq!(set_mode_count(&sent), 0, "{sent:?}");
    }

    #[test]
    fn leftover_overlay_from_a_crashed_session_is_cleared() {
        let mut h = Harness::new(vec![mapped("m", "game.exe", Some(1), None)], true);
        h.dongle.apply(&RuntimeCommand::SetMode(RuntimeMode::DualSense), h.now);
        h.dongle.apply(&RuntimeCommand::SetRemap(remap_report(&[3; 28]).unwrap()), h.now);
        h.connect();
        // The identity goes at once; the mapping parts once the foreground
        // has been stable (startup debounce), whatever it turns out to be.
        assert_eq!(h.tick(), vec![RuntimeCommand::Clear(ID)]);
        h.reenumerate();
        assert_eq!(h.run_for(1_000), vec![RuntimeCommand::Clear(REMAP)]);
        assert_eq!(h.dongle.parts, 0);
        assert!(h.run_for(30_000).is_empty());
    }

    #[test]
    fn leftover_identity_we_want_is_adopted_and_unknown_tables_rewritten() {
        let mut h = Harness::new(
            vec![Profile { remap: Some(remap_table(4)), ..game("a", "a.exe", Identity::Dualsense) }],
            true,
        );
        h.dongle.apply(&RuntimeCommand::SetMode(RuntimeMode::DualSense), h.now);
        h.dongle.apply(&RuntimeCommand::SetRemap(remap_report(&[3; 28]).unwrap()), h.now);
        h.connect();
        h.running(&["a.exe"]);
        h.foreground(Some("a.exe"));
        let sent: Vec<_> = h.run_for(1_500).into_iter().filter(|c| *c != RuntimeCommand::Keepalive).collect();
        let table = remap_report(&remap_table(4)).unwrap();
        assert_eq!(sent, vec![RuntimeCommand::SetRemap(table)], "no identity command for the mode it already has");
    }

    #[test]
    fn old_firmware_gets_nothing() {
        let mut h = Harness::new(vec![mapped("m", "game.exe", Some(1), None), game("a", "a.exe", Identity::Dualsense)], true);
        let legacy = parse_legacy_status(&[0xC4, 0x80], None);
        h.engine.on_connected(Some(legacy.clone()));
        h.running(&["a.exe"]);
        h.foreground(Some("game.exe"));
        for _ in 0..40 {
            h.advance(250);
            h.engine.on_status(legacy.clone(), h.now);
            assert!(h.tick().is_empty());
        }
        assert_eq!(h.engine.state().firmware, FirmwareSupport::Unsupported);

        let mut unknown = Harness::new(vec![mapped("m", "game.exe", Some(1), None)], true);
        unknown.engine.on_connected(None);
        unknown.foreground(Some("game.exe"));
        assert!(unknown.run_for(1_500).is_empty(), "no status yet");
        assert_eq!(unknown.engine.state().firmware, FirmwareSupport::Unknown);
    }

    #[test]
    fn nothing_is_sent_while_the_device_is_absent() {
        let mut h = Harness::new(vec![mapped("m", "game.exe", Some(1), None), game("a", "a.exe", Identity::Dualsense)], true);
        h.running(&["a.exe"]);
        h.foreground(Some("game.exe"));
        assert!(h.run_for(3_000).is_empty(), "never connected");
        h.connect();
        let sent = h.tick();
        assert_eq!(sent.last(), Some(&RuntimeCommand::SetMode(RuntimeMode::DualSense)));

        // Between the expected disconnect and the next Connected: silence,
        // whatever happens to the desire.
        h.engine.on_disconnected(true);
        h.running(&[]);
        h.foreground(Some("other.exe"));
        assert!(h.run_for(20_000).is_empty());
        h.connect();
        let after = h.tick();
        assert_eq!(after, vec![RuntimeCommand::Clear(REMAP), RuntimeCommand::Clear(ID)], "{after:?}");
    }

    #[test]
    fn nothing_follows_an_identity_command_until_the_device_settled() {
        let mut h = Harness::connected(
            vec![Profile { remap: Some(remap_table(2)), ..game("a", "a.exe", Identity::Dualsense) }],
            true,
        );
        h.foreground(Some("a.exe"));
        h.tick();
        h.advance(800);
        h.running(&["a.exe"]);
        let first = h.tick();
        // Remap goes first, the identity command last.
        assert_eq!(first.len(), 2);
        assert_eq!(first[1], RuntimeCommand::SetMode(RuntimeMode::DualSense));

        // Without a re-enumeration: a status read a second later ends the wait.
        h.foreground(Some("other.exe"));
        h.advance(900);
        h.tick();
        h.poll(); // read 0.9 s after the command
        h.advance(100);
        assert!(h.tick().is_empty(), "too soon after the identity command");
        h.advance(500);
        h.poll();
        h.advance(300);
        assert_eq!(h.tick(), vec![RuntimeCommand::Clear(REMAP)]);
    }

    #[test]
    fn settle_times_out_while_connected() {
        let mut h = Harness::connected(
            vec![game("a", "a.exe", Identity::Dualsense), mapped("m", "m.exe", Some(1), None)],
            true,
        );
        h.running(&["a.exe"]);
        h.tick();
        h.foreground(Some("m.exe"));
        let mut quiet = Vec::new();
        for _ in 0..39 {
            h.advance(250);
            quiet.extend(h.tick());
        }
        assert!(quiet.is_empty(), "{quiet:?}");
        h.advance(250);
        assert_eq!(h.tick().len(), 1, "remap after the settle timeout");
    }

    #[test]
    fn identity_commands_are_rate_limited() {
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        h.set_grace(0);
        h.running(&["a.exe"]);
        assert_eq!(set_mode_count(&h.tick()), 1);
        let first_at = h.now;
        h.reenumerate();
        h.running(&[]);
        let mut cleared_at = None;
        for _ in 0..80 {
            h.advance(250);
            if h.tick().contains(&RuntimeCommand::Clear(ID)) {
                cleared_at = Some(h.now);
                break;
            }
        }
        let cleared_at = cleared_at.expect("cleared eventually");
        assert!(cleared_at.duration_since(first_at) >= IDENTITY_MIN_INTERVAL);
        assert!(cleared_at.duration_since(first_at) < IDENTITY_MIN_INTERVAL + Duration::from_millis(500));
    }

    #[test]
    fn flap_breaker_suspends_identity_but_not_mapping() {
        let mut h = Harness::connected(
            vec![Profile { remap: Some(remap_table(7)), ..game("a", "a.exe", Identity::Dualsense) }],
            true,
        );
        h.running(&["a.exe"]);
        h.foreground(Some("a.exe"));
        let mut applies = set_mode_count(&h.run_for(1_000));
        assert_eq!(applies, 1);
        h.reenumerate();

        // The overlay keeps getting lost while the game runs (here: the
        // dongle reboots). Two re-applications are tolerated.
        for reapplied in 1..=FLAP_REAPPLIES {
            h.advance(10_000);
            h.dongle = FakeDongle::new(true, h.now);
            applies += set_mode_count(&h.run_for(4_000));
            assert_eq!(applies, 1 + reapplied);
            assert_eq!(h.engine.state().suspended, None);
            h.reenumerate();
        }
        h.advance(10_000);
        h.dongle = FakeDongle::new(true, h.now);
        let next = h.run_for(4_000);
        assert_eq!(set_mode_count(&next), 0, "one re-application too many is not sent: {next:?}");
        let state = h.engine.state();
        assert_eq!(state.suspended, Some(SuspendReason::IdentityFlapping));
        assert_eq!(state.desired.identity, None);
        assert!(state.desired.remap && state.applied.remap, "mapping keeps working");
        assert_eq!(h.dongle.parts, REMAP);

        // Still suspended much later.
        assert_eq!(set_mode_count(&h.run_for(180_000)), 0);
        h.engine.resume();
        assert_eq!(set_mode_count(&h.run_for(1_000)), 1, "resumed");
        assert_eq!(h.engine.state().suspended, None);
    }

    #[test]
    fn relaunching_a_game_is_not_flapping() {
        // Closing and starting the game again is the user's doing, not a lost
        // override: each launch is a fresh application, however often.
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        h.set_grace(0);
        let mut applies = 0;
        for _ in 0..6 {
            h.running(&["a.exe"]);
            applies += set_mode_count(&h.run_for(10_000));
            h.running(&[]);
            h.run_for(10_000);
        }
        assert_eq!(applies, 6);
        assert_eq!(h.engine.state().suspended, None);
    }

    #[test]
    fn reapplications_spread_beyond_the_window_do_not_trip() {
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        h.running(&["a.exe"]);
        let mut applies = set_mode_count(&h.run_for(1_000));
        for _ in 0..4 {
            h.reenumerate();
            h.advance(160_000);
            h.dongle = FakeDongle::new(true, h.now);
            applies += set_mode_count(&h.run_for(4_000));
        }
        assert_eq!(applies, 5);
        assert_eq!(h.engine.state().suspended, None);
    }

    #[test]
    fn another_profile_taking_over_is_a_fresh_application() {
        // b.exe starts while a.exe (higher priority) is not running: the hold
        // changes profile, so re-applications counted for "a" do not carry over.
        let mut h = Harness::connected(
            vec![game("a", "a.exe", Identity::Dualsense), game("b", "b.exe", Identity::Dualsense)],
            true,
        );
        h.set_grace(0);
        h.running(&["a.exe"]);
        let mut applies = set_mode_count(&h.run_for(1_000));
        for _ in 0..FLAP_REAPPLIES {
            h.reenumerate();
            h.advance(10_000);
            h.dongle = FakeDongle::new(true, h.now);
            applies += set_mode_count(&h.run_for(4_000));
        }
        h.reenumerate();
        h.running(&["b.exe"]);
        h.advance(10_000);
        h.dongle = FakeDongle::new(true, h.now);
        applies += set_mode_count(&h.run_for(4_000));
        assert_eq!(applies, 2 + FLAP_REAPPLIES);
        assert_eq!(h.engine.state().suspended, None);
        assert_eq!(h.engine.state().identity_profile_id.as_deref(), Some("b"));
    }

    #[test]
    fn pause_clears_the_overlay() {
        let mut h = Harness::connected(
            vec![Profile { remap: Some(remap_table(1)), ..game("a", "a.exe", Identity::Dualsense) }],
            true,
        );
        h.running(&["a.exe"]);
        h.foreground(Some("a.exe"));
        h.run_for(1_000);
        h.reenumerate();
        h.run_for(10_000);
        assert_eq!(h.dongle.parts, ID | REMAP);

        h.paused = true;
        let sent = h.tick();
        assert_eq!(sent, vec![RuntimeCommand::Clear(REMAP), RuntimeCommand::Clear(ID)]);
        assert_eq!(h.dongle.parts, 0);
        let state = h.engine.state();
        assert!(state.paused);
        assert_eq!(state.identity_profile_id, None);
        assert_eq!(state.mapping_profile_id, None);
        h.reenumerate();
        assert!(h.run_for(30_000).is_empty());

        h.paused = false;
        let resumed = h.run_for(1_000);
        assert_eq!(set_mode_count(&resumed), 1);
    }

    #[test]
    fn disabled_master_switch_clears_too() {
        let mut h = Harness::connected(vec![mapped("m", "game.exe", Some(1), None)], false);
        h.foreground(Some("game.exe"));
        h.run_for(1_500);
        assert_eq!(h.dongle.parts, REMAP);
        h.config.enabled = false;
        assert_eq!(h.tick(), vec![RuntimeCommand::Clear(REMAP)]);
        assert!(!h.engine.state().enabled);
    }

    #[test]
    fn no_identity_override_while_the_controller_is_unknown() {
        let mut h = Harness::new(vec![game("a", "a.exe", Identity::Dualsense)], true);
        let mut payload = [0u8; 63];
        // Extended status, no controller connected.
        payload[..12].copy_from_slice(&[0xC4, 0x80, 1, 0x00, 0, 0, 0, 0xFF, 0, 0, 0, 0]);
        let no_controller = parse_extended_status(&payload).unwrap();
        h.engine.on_connected(Some(no_controller.clone()));
        h.running(&["a.exe"]);
        for _ in 0..20 {
            h.advance(250);
            h.engine.on_status(no_controller.clone(), h.now);
            assert!(h.tick().is_empty());
        }
        let state = h.engine.state();
        assert_eq!(state.controller, None);
        assert_eq!(state.identity_profile_id.as_deref(), Some("a"));
        assert_eq!(state.desired.identity, None);

        // The controller connects: now the model is known.
        h.engine.on_status(status_bytes(true, MODE_NONE, 0), h.now);
        assert_eq!(h.tick(), vec![RuntimeCommand::SetMode(RuntimeMode::DualSense)]);
    }

    #[test]
    fn removing_the_profile_ends_the_grace_early() {
        let mut h = Harness::connected(vec![game("a", "a.exe", Identity::Dualsense)], true);
        h.set_grace(60);
        h.running(&["a.exe"]);
        h.tick();
        h.reenumerate();
        h.run_for(10_000);
        h.running(&[]);
        h.run_for(1_000);
        assert!(h.engine.state().identity_lingering);
        h.config = CompiledConfig::default();
        assert_eq!(h.tick(), vec![RuntimeCommand::Clear(ID)]);
    }

    #[test]
    fn shutdown_clears_everything_except_a_fresh_identity() {
        let mut h = Harness::connected(
            vec![Profile { remap: Some(remap_table(1)), ..game("a", "a.exe", Identity::Dualsense) }],
            true,
        );
        h.running(&["a.exe"]);
        h.foreground(Some("a.exe"));
        h.run_for(1_000);
        h.reenumerate();
        h.run_for(1_000);
        assert_eq!(h.engine.shutdown_commands(h.now), vec![RuntimeCommand::Clear(REMAP)], "identity too recent");
        h.advance(10_000);
        assert_eq!(h.engine.shutdown_commands(h.now), vec![RuntimeCommand::Clear(ID | REMAP)]);

        h.engine.on_disconnected(false);
        assert!(h.engine.shutdown_commands(h.now).is_empty(), "absent");
    }

    #[test]
    fn state_serializes_in_camel_case() {
        let h = Harness::connected(vec![], true);
        let json = serde_json::to_value(h.engine.state()).unwrap();
        assert_eq!(json["firmware"], "supported");
        assert_eq!(json["devicePresent"], true);
        assert_eq!(json["controller"], "dualsenseEdge");
        assert_eq!(json["desired"]["identity"], serde_json::Value::Null);
        assert_eq!(json["suspended"], serde_json::Value::Null);
        assert_eq!(serde_json::to_value(SuspendReason::IdentityFlapping).unwrap(), "identityFlapping");
    }
}
