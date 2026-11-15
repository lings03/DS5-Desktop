//! Flyout notification: a small frameless, transparent, always-on-top window
//! at the bottom-right of the primary monitor's work area. It is shown
//! without activation so it never takes focus from a game.
//!
//! Sequence: Rust emits `ds5://flyout-show` to the flyout webview (and keeps
//! the payload for a webview that has not loaded yet). The webview renders,
//! measures itself and calls `flyout_ready(height)`; Rust then sizes,
//! positions and shows the window. The webview animates, waits ~4 s and calls
//! `flyout_dismissed`; a click calls `flyout_clicked`.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::notify::BatteryAlert;
use crate::profiles::store::Identity;
use crate::settings;
use crate::shell::{self, ControllerState, Model};

pub const FLYOUT_WINDOW: &str = "flyout";
pub const EVENT_FLYOUT_SHOW: &str = "ds5://flyout-show";
/// Logical width of the window, including the transparent margin the card's
/// shadow is drawn in.
const WIDTH: f64 = 380.0;
const DEFAULT_HEIGHT: f64 = 120.0;
/// Gap between the window and the work-area edges, logical pixels. The card
/// itself sits another margin inside the window.
const EDGE_GAP: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FlyoutKind {
    Connected,
    Disconnected,
    BatteryLow,
    BatteryCritical,
    ChargeComplete,
    /// A per-game profile took effect (`profileName`, `emulatedModel`).
    ProfileActivated,
    /// A profile's identity override ended (`profileName`, `emulatedModel`).
    ProfileDeactivated,
    /// The flap breaker stopped identity switching.
    ProfileSwitchingSuspended,
}

impl From<BatteryAlert> for FlyoutKind {
    fn from(alert: BatteryAlert) -> Self {
        match alert {
            BatteryAlert::Low => FlyoutKind::BatteryLow,
            BatteryAlert::Critical => FlyoutKind::BatteryCritical,
            BatteryAlert::ChargeComplete => FlyoutKind::ChargeComplete,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlyoutPayload {
    pub kind: FlyoutKind,
    pub model: Option<&'static str>,
    pub presented_model: Option<&'static str>,
    pub battery_percent: Option<u8>,
    pub charging: bool,
    /// Profile kinds: the profile's name.
    pub profile_name: Option<String>,
    /// Profile kinds: the model the profile presents to the PC
    /// (`dualsense` / `dualsense-edge`), `null` for a mapping-only profile.
    pub emulated_model: Option<&'static str>,
}

impl FlyoutPayload {
    pub fn new(kind: FlyoutKind, controller: &ControllerState) -> Self {
        let battery = controller.battery().filter(|b| !b.error);
        Self {
            kind,
            model: controller.model().map(|m| m.key()),
            presented_model: controller.presented_model().map(|m| m.key()),
            battery_percent: battery.map(|b| b.percent),
            charging: battery.is_some_and(|b| b.charging),
            profile_name: None,
            emulated_model: None,
        }
    }

    pub fn profile(
        kind: FlyoutKind,
        controller: &ControllerState,
        profile_name: Option<String>,
        emulated: Option<Identity>,
    ) -> Self {
        Self {
            profile_name,
            emulated_model: emulated.and_then(|identity| match identity {
                Identity::Native => None,
                Identity::Dualsense => Some(Model::DualSense.key()),
                Identity::DualsenseEdge => Some(Model::DualSenseEdge.key()),
            }),
            ..Self::new(kind, controller)
        }
    }
}

/// Payload waiting for a webview that was still loading.
#[derive(Default)]
pub struct PendingFlyout(Mutex<Option<FlyoutPayload>>);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, FLYOUT_WINDOW, WebviewUrl::App("index.html?flyout".into()))
        .title("DS5 Bridge")
        .inner_size(WIDTH, DEFAULT_HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()?;
    platform::make_non_activating(&window);
    Ok(())
}

fn enabled(app: &AppHandle, kind: FlyoutKind) -> bool {
    let settings = settings::get(app);
    match kind {
        FlyoutKind::Connected => settings.notify_connected,
        FlyoutKind::Disconnected => settings.notify_disconnected,
        FlyoutKind::BatteryLow | FlyoutKind::BatteryCritical => settings.notify_low_battery,
        FlyoutKind::ChargeComplete => settings.notify_charge_complete,
        FlyoutKind::ProfileActivated | FlyoutKind::ProfileDeactivated | FlyoutKind::ProfileSwitchingSuspended => {
            settings.notify_profile_switch
        }
    }
}

/// Shows a flyout if that kind is enabled in the settings.
pub fn notify(app: &AppHandle, kind: FlyoutKind, controller: &ControllerState) {
    if enabled(app, kind) {
        show(app, FlyoutPayload::new(kind, controller));
    }
}

/// A profile flyout, if profile notifications are enabled.
pub fn notify_profile(
    app: &AppHandle,
    kind: FlyoutKind,
    controller: &ControllerState,
    profile_name: Option<String>,
    emulated: Option<Identity>,
) {
    if enabled(app, kind) {
        show(app, FlyoutPayload::profile(kind, controller, profile_name, emulated));
    }
}

pub fn show(app: &AppHandle, payload: FlyoutPayload) {
    if let Ok(mut pending) = app.state::<PendingFlyout>().0.lock() {
        *pending = Some(payload.clone());
    }
    if let Err(error) = app.emit_to(FLYOUT_WINDOW, EVENT_FLYOUT_SHOW, payload) {
        log::warn!("flyout emit failed: {error}");
    }
}

/// For a flyout webview that just loaded: the payload it missed, if any.
pub fn take_pending(app: &AppHandle) -> Option<FlyoutPayload> {
    app.state::<PendingFlyout>().0.lock().ok().and_then(|mut pending| pending.take())
}

/// The webview rendered a payload and measured it: place and show.
pub fn ready(app: &AppHandle, height: f64) {
    if let Ok(mut pending) = app.state::<PendingFlyout>().0.lock() {
        pending.take();
    }
    let Some(window) = app.get_webview_window(FLYOUT_WINDOW) else { return };
    let monitor = app.primary_monitor().ok().flatten().or_else(|| window.current_monitor().ok().flatten());
    let Some(monitor) = monitor else { return };
    let scale = monitor.scale_factor();
    let width = (WIDTH * scale).round() as i32;
    let height = (height.clamp(40.0, 400.0) * scale).round() as i32;
    let gap = (EDGE_GAP * scale).round() as i32;
    let (right, bottom) = platform::work_area().unwrap_or_else(|| {
        let position = monitor.position();
        let size = monitor.size();
        (position.x + size.width as i32, position.y + size.height as i32)
    });
    let x = right - width - gap;
    let y = bottom - height - gap;
    platform::show_without_activation(&window, x, y, width, height);
}

pub fn dismiss(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(FLYOUT_WINDOW) {
        platform::hide(&window);
    }
}

pub fn clicked(app: &AppHandle) {
    dismiss(app);
    shell::show_main(app);
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, GWL_EXSTYLE,
        HWND_TOPMOST, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    fn hwnd(window: &WebviewWindow) -> Option<HWND> {
        window.hwnd().ok().map(|hwnd| hwnd.0 as HWND)
    }

    /// WS_EX_NOACTIVATE: clicks and showing never activate the window, so a
    /// fullscreen game keeps focus. WS_EX_TOOLWINDOW: no taskbar / Alt-Tab entry.
    pub fn make_non_activating(window: &WebviewWindow) {
        let Some(hwnd) = hwnd(window) else { return };
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize);
        }
    }

    /// Bottom-right corner of the primary monitor's work area (excludes the
    /// taskbar), physical pixels.
    pub fn work_area() -> Option<(i32, i32)> {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rect as *mut RECT).cast(), 0) };
        (ok != 0).then_some((rect.right, rect.bottom))
    }

    pub fn show_without_activation(window: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) {
        let Some(hwnd) = hwnd(window) else { return };
        unsafe {
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    pub fn hide(window: &WebviewWindow) {
        let Some(hwnd) = hwnd(window) else { return };
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    use tauri::{PhysicalPosition, PhysicalSize};

    pub fn make_non_activating(_window: &WebviewWindow) {}

    pub fn work_area() -> Option<(i32, i32)> {
        None
    }

    pub fn show_without_activation(window: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) {
        let _ = window.set_size(PhysicalSize::new(width as u32, height as u32));
        let _ = window.set_position(PhysicalPosition::new(x, y));
        let _ = window.show();
    }

    pub fn hide(window: &WebviewWindow) {
        let _ = window.hide();
    }
}
