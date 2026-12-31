//! When to show a flyout: pure state machines, and what feeds them.

use std::thread;
use std::time::{Duration, Instant};

use crate::backend::{App, Event};
use crate::device::protocol::BatteryStatus;
use crate::device::DeviceEvent;
use crate::flyout::FlyoutKind;
use crate::shell::ControllerState;

pub const LOW_PERCENT: u8 = 20;
pub const CRITICAL_PERCENT: u8 = 10;
/// The battery is reported in 10 % steps and readings near a boundary can
/// flicker by one step. A spent threshold re-arms when charging, or once the
/// level is two steps above it, so a 20 %/30 % flicker does not repeat alerts.
pub const REARM_MARGIN: u8 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryAlert {
    Low,
    Critical,
    ChargeComplete,
}

/// One alert per threshold per discharge.
#[derive(Debug, Default)]
pub struct BatteryAlerts {
    primed: bool,
    low_spent: bool,
    critical_spent: bool,
    was_charging: bool,
}

impl BatteryAlerts {
    /// Forget everything (controller disconnected).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn update(&mut self, battery: &BatteryStatus) -> Option<BatteryAlert> {
        if battery.error {
            return None;
        }
        let was_charging = std::mem::replace(&mut self.was_charging, battery.charging);
        let first = !std::mem::replace(&mut self.primed, true);

        if battery.charging || battery.full {
            self.low_spent = false;
            self.critical_spent = false;
            return (battery.full && was_charging && !first).then_some(BatteryAlert::ChargeComplete);
        }

        let percent = battery.percent;
        if percent >= LOW_PERCENT + REARM_MARGIN {
            self.low_spent = false;
        }
        if percent >= CRITICAL_PERCENT + REARM_MARGIN {
            self.critical_spent = false;
        }

        if first {
            // The "connected" flyout already shows the level; do not follow it
            // with a low-battery alert for a threshold crossed before we looked.
            self.low_spent = percent <= LOW_PERCENT;
            self.critical_spent = percent <= CRITICAL_PERCENT;
            return None;
        }

        if percent <= CRITICAL_PERCENT && !self.critical_spent {
            self.critical_spent = true;
            self.low_spent = true;
            return Some(BatteryAlert::Critical);
        }
        if percent <= LOW_PERCENT && !self.low_spent {
            self.low_spent = true;
            return Some(BatteryAlert::Low);
        }
        None
    }
}

/// A disconnect is announced only if the controller stays away for a while,
/// so a USB reconnect / identity switch (gone for a second or two) or a short
/// glitch shows nothing at all.
pub const DISCONNECT_GRACE: Duration = Duration::from_secs(4);
/// After a reconnect / identity command we sent, allow for a slow first-time
/// enumeration of the other identity.
pub const EXPECTED_DISCONNECT_GRACE: Duration = Duration::from_secs(15);

#[derive(Debug, Default)]
pub struct ConnectionDebounce {
    pending_disconnect: Option<Instant>,
}

impl ConnectionDebounce {
    pub fn on_disconnected(&mut self, now: Instant, expected: bool) {
        let grace = if expected { EXPECTED_DISCONNECT_GRACE } else { DISCONNECT_GRACE };
        self.pending_disconnect = Some(now + grace);
    }

    /// Whether to announce this connection: not when it ends a pending,
    /// unannounced disconnect.
    pub fn on_connected(&mut self) -> bool {
        self.pending_disconnect.take().is_none()
    }

    /// True once, when a pending disconnect is due to be announced.
    pub fn poll(&mut self, now: Instant) -> bool {
        match self.pending_disconnect {
            Some(due) if now >= due => {
                self.pending_disconnect = None;
                true
            }
            _ => false,
        }
    }
}

#[derive(Debug, Default)]
pub struct Notifier {
    battery: BatteryAlerts,
    connection: ConnectionDebounce,
}

/// Runs on the device worker thread, right after the event.
pub fn on_device_event(app: &App, event: DeviceEvent) {
    // For a status, the time it was read. The profile engine uses it to tell
    // old reads from new ones.
    if let Some(profiles) = app.profiles() {
        profiles.device_event(&event, Instant::now());
    }
    match &event {
        DeviceEvent::Connected(info) => {
            let controller = ControllerState::from_info(info);
            app.set_controller(controller.clone());
            let announce = app.notifier.lock().map(|mut n| {
                n.battery.reset();
                if let Some(battery) = controller.battery() {
                    // Primes the thresholds; the connected flyout shows the level.
                    n.battery.update(&battery);
                }
                n.connection.on_connected()
            });
            if announce.unwrap_or(true) {
                app.notify(FlyoutKind::Connected);
            }
        }
        DeviceEvent::Disconnected { expected } => {
            app.set_controller(ControllerState::default());
            if let Ok(mut n) = app.notifier.lock() {
                n.battery.reset();
                n.connection.on_disconnected(Instant::now(), *expected);
            }
        }
        DeviceEvent::Status(status) => {
            app.set_controller(ControllerState { status: Some(status.clone()), ..app.controller() });
            let alert =
                status.battery.and_then(|battery| app.notifier.lock().ok().and_then(|mut n| n.battery.update(&battery)));
            if let Some(alert) = alert {
                app.notify(alert.into());
            }
        }
        DeviceEvent::Input(_) => {}
    }
    app.send(Event::Device(event));
}

/// Announces a disconnect once it has lasted past the grace period.
pub fn spawn_disconnect_announcer(app: App) {
    let spawned = thread::Builder::new().name("ds5-notify".into()).spawn(move || loop {
        thread::sleep(Duration::from_millis(500));
        let due = app.notifier.lock().map(|mut n| n.connection.poll(Instant::now())).unwrap_or(false);
        if due && !app.controller().connected {
            app.notify(FlyoutKind::Disconnected);
        }
    });
    if let Err(error) = spawned {
        log::warn!("notification thread failed to start: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::protocol::{battery_from, POWER_CHARGING, POWER_DISCHARGING, POWER_FULL};

    fn discharging(percent: u8) -> BatteryStatus {
        battery_from(percent / 10, POWER_DISCHARGING)
    }

    fn run(alerts: &mut BatteryAlerts, samples: &[BatteryStatus]) -> Vec<Option<BatteryAlert>> {
        samples.iter().map(|b| alerts.update(b)).collect()
    }

    #[test]
    fn alerts_once_per_threshold_per_discharge() {
        let mut alerts = BatteryAlerts::default();
        let fired = run(
            &mut alerts,
            &[discharging(50), discharging(30), discharging(20), discharging(20), discharging(10), discharging(0)],
        );
        assert_eq!(fired, vec![None, None, Some(BatteryAlert::Low), None, Some(BatteryAlert::Critical), None]);
    }

    #[test]
    fn jumping_straight_to_critical_fires_only_critical() {
        let mut alerts = BatteryAlerts::default();
        let fired = run(&mut alerts, &[discharging(30), discharging(10), discharging(20)]);
        assert_eq!(fired, vec![None, Some(BatteryAlert::Critical), None]);
    }

    #[test]
    fn flicker_at_the_boundary_does_not_repeat() {
        let mut alerts = BatteryAlerts::default();
        let fired = run(&mut alerts, &[discharging(30), discharging(20), discharging(30), discharging(20)]);
        assert_eq!(fired, vec![None, Some(BatteryAlert::Low), None, None]);
        // Two steps above re-arms.
        assert_eq!(run(&mut alerts, &[discharging(40), discharging(20)]), vec![None, Some(BatteryAlert::Low)]);
    }

    #[test]
    fn charging_rearms_both_thresholds() {
        let mut alerts = BatteryAlerts::default();
        run(&mut alerts, &[discharging(30), discharging(10)]);
        let fired = run(
            &mut alerts,
            &[battery_from(1, POWER_CHARGING), discharging(20), discharging(10)],
        );
        assert_eq!(fired, vec![None, Some(BatteryAlert::Low), Some(BatteryAlert::Critical)]);
    }

    #[test]
    fn first_sample_after_connect_is_silent() {
        let mut alerts = BatteryAlerts::default();
        assert_eq!(alerts.update(&discharging(10)), None);
        assert_eq!(alerts.update(&discharging(0)), None, "critical already spent");

        alerts.reset();
        assert_eq!(alerts.update(&discharging(20)), None);
        assert_eq!(alerts.update(&discharging(10)), Some(BatteryAlert::Critical), "critical not yet spent");
    }

    #[test]
    fn charge_complete_after_charging_only() {
        let mut alerts = BatteryAlerts::default();
        assert_eq!(alerts.update(&battery_from(10, POWER_FULL)), None, "already full when connected");
        assert_eq!(alerts.update(&battery_from(10, POWER_FULL)), None);

        alerts.reset();
        let fired = run(
            &mut alerts,
            &[battery_from(8, POWER_CHARGING), battery_from(9, POWER_CHARGING), battery_from(10, POWER_FULL)],
        );
        assert_eq!(fired, vec![None, None, Some(BatteryAlert::ChargeComplete)]);
        assert_eq!(alerts.update(&battery_from(10, POWER_FULL)), None, "only once");
    }

    #[test]
    fn error_states_are_ignored() {
        let mut alerts = BatteryAlerts::default();
        alerts.update(&discharging(30));
        assert_eq!(alerts.update(&battery_from(1, 0x0B)), None);
        assert_eq!(alerts.update(&discharging(20)), Some(BatteryAlert::Low));
    }

    #[test]
    fn short_disconnects_are_not_announced() {
        let now = Instant::now();
        let mut debounce = ConnectionDebounce::default();
        assert!(debounce.on_connected(), "first connection is announced");

        debounce.on_disconnected(now, false);
        assert!(!debounce.poll(now + Duration::from_secs(1)));
        assert!(!debounce.on_connected(), "silent reconnect");
        assert!(!debounce.poll(now + Duration::from_secs(10)));

        debounce.on_disconnected(now, false);
        assert!(debounce.poll(now + DISCONNECT_GRACE));
        assert!(!debounce.poll(now + DISCONNECT_GRACE * 2), "announced once");
        assert!(debounce.on_connected(), "reconnect after an announced disconnect");
    }

    #[test]
    fn expected_disconnects_get_a_longer_grace() {
        let now = Instant::now();
        let mut debounce = ConnectionDebounce::default();
        debounce.on_disconnected(now, true);
        assert!(!debounce.poll(now + Duration::from_secs(10)));
        assert!(debounce.poll(now + EXPECTED_DISCONNECT_GRACE));
    }
}
