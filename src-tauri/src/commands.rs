//! Tauri commands for the device backend. The webview reaches the dongle only
//! through these; the report allow-list lives in `device::protocol`.

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::device::protocol::{Address, DongleStatus, PairingAction};
use crate::device::{DeviceInfo, DeviceManager};
use crate::flyout::{self, FlyoutKind, FlyoutPayload};
use crate::profiles::engine::EngineState;
use crate::profiles::store::ProfileConfig;
use crate::profiles::watcher::{self, RunningApp};
use crate::profiles::{Profiles, EVENT_PROFILES_CONFIG};
use crate::settings::{self, DesktopSettings};
use crate::shell::{ControllerState, Shell, ShellStrings, MAIN_WINDOW};
use crate::tray;
use crate::usb_health::{UsbHealth, UsbWarning};

/// The connected, verified dongle, or `null`.
#[tauri::command]
pub fn device_info(manager: State<'_, DeviceManager>) -> Option<DeviceInfo> {
    manager.current()
}

/// The last polled status, or `null`.
#[tauri::command]
pub fn device_status(manager: State<'_, DeviceManager>) -> Option<DongleStatus> {
    manager.current().and_then(|info| info.status)
}

#[tauri::command]
pub async fn manage_pairing(
    manager: State<'_, DeviceManager>,
    session: u64,
    action: PairingAction,
    address: Address,
) -> Result<(), String> {
    manager.manage_pairing(session, action, address).await
}

/// Set while the USB host controller next to the gamepad is out of resources.
#[tauri::command]
pub fn usb_warning(health: State<'_, UsbHealth>) -> Option<UsbWarning> {
    health.current()
}

/// GET_REPORT, allow-listed: 0xF7, 0xF8, 0xF9, 0xFA, 0xFB. Returns the report
/// id followed by the payload.
#[tauri::command]
pub async fn get_feature(manager: State<'_, DeviceManager>, report_id: u8) -> Result<Vec<u8>, String> {
    manager.get_feature(report_id).await
}

/// SET_REPORT, allow-listed: 0xF6 (commands 0x01/0x02/0x03/0x05), 0xFA, 0xFB.
/// `data` excludes the report id. Resolves after the 50 ms settle.
#[tauri::command]
pub async fn set_feature(manager: State<'_, DeviceManager>, report_id: u8, data: Vec<u8>) -> Result<(), String> {
    manager.set_feature(report_id, data).await
}

/// Starts (or renews, for 30 s) forwarding of input report 0x01 button changes.
#[tauri::command]
pub fn start_input_reports(manager: State<'_, DeviceManager>) {
    manager.start_input();
}

#[tauri::command]
pub fn stop_input_reports(manager: State<'_, DeviceManager>) {
    manager.stop_input();
}

#[tauri::command]
pub fn get_desktop_settings(app: AppHandle) -> DesktopSettings {
    settings::get(&app)
}

/// Fields missing from `settings` keep their current value, so a UI that does
/// not know a newer setting cannot reset it.
#[tauri::command]
pub fn set_desktop_settings(app: AppHandle, settings: serde_json::Value) -> Result<DesktopSettings, String> {
    settings::update(&app, settings)
}

/// Shows a sample flyout (current controller, or a sample one), regardless of
/// the notification switches.
#[tauri::command]
pub fn preview_flyout(app: AppHandle, shell: State<'_, Shell>) {
    let mut controller = shell.controller();
    if !controller.connected {
        controller = ControllerState {
            connected: true,
            product_id: crate::device::protocol::PID_DUALSENSE_EDGE,
            status: None,
        };
    }
    let mut payload = FlyoutPayload::new(FlyoutKind::Connected, &controller);
    payload.battery_percent.get_or_insert(80);
    flyout::show(&app, payload);
}

/// For the flyout webview after it loaded: a payload it missed.
#[tauri::command]
pub fn flyout_pending(app: AppHandle) -> Option<FlyoutPayload> {
    flyout::take_pending(&app)
}

/// The flyout rendered and measured itself (logical px): place and show it.
#[tauri::command]
pub fn flyout_ready(app: AppHandle, height: f64) {
    flyout::ready(&app, height);
}

#[tauri::command]
pub fn flyout_dismissed(app: AppHandle) {
    flyout::dismiss(&app);
}

#[tauri::command]
pub fn flyout_clicked(app: AppHandle) {
    flyout::clicked(&app);
}

/// Translated tray strings from the webview (follows the i18next language).
#[tauri::command]
pub fn set_shell_strings(app: AppHandle, shell: State<'_, Shell>, strings: ShellStrings) {
    if let Ok(mut guard) = shell.strings.lock() {
        *guard = strings;
    }
    tray::refresh(&app);
}

/// The main window reports whether it holds unsaved edits, so Quit can ask first.
#[tauri::command]
pub fn set_unsaved_changes(shell: State<'_, Shell>, unsaved: bool) {
    shell.set_unsaved(unsaved);
}

/// Quit after the user confirmed dropping unsaved edits.
#[tauri::command]
pub fn quit_app(app: AppHandle, shell: State<'_, Shell>) {
    shell.quit_now(&app);
}

// ---- per-game profiles ------------------------------------------------------

#[tauri::command]
pub fn get_profile_config(profiles: State<'_, Profiles>) -> ProfileConfig {
    profiles.config()
}

/// Validates and saves the whole document; returns the normalised result.
/// Rejected documents leave the stored one untouched.
#[tauri::command]
pub fn set_profile_config(
    app: AppHandle,
    profiles: State<'_, Profiles>,
    config: ProfileConfig,
) -> Result<ProfileConfig, String> {
    let saved = profiles.set_config(config)?;
    if let Err(error) = app.emit(EVENT_PROFILES_CONFIG, &saved) {
        log::warn!("emit failed: {error}");
    }
    Ok(saved)
}

#[tauri::command]
pub fn get_profile_state(profiles: State<'_, Profiles>) -> EngineState {
    profiles.state()
}

/// Same as the tray item; persisted in the desktop settings. Pausing clears
/// the overlay; un-pausing also lifts a flap suspension.
#[tauri::command]
pub fn set_profiles_paused(app: AppHandle, paused: bool) -> Result<DesktopSettings, String> {
    let mut settings = settings::get(&app);
    settings.profiles_paused = paused;
    settings::set(&app, settings)
}

/// Re-enables identity switching after the flap breaker suspended it.
#[tauri::command]
pub fn resume_profile_identity(profiles: State<'_, Profiles>) {
    profiles.resume();
}

/// Processes with a visible top-level window (this app excluded), for the
/// "add from running apps" picker.
#[tauri::command]
pub async fn list_running_apps() -> Vec<RunningApp> {
    watcher::visible_apps()
}

/// Native "open file" dialog for an executable; the full path, or `null` when
/// cancelled.
#[tauri::command]
pub async fn pick_executable(app: AppHandle, title: Option<String>, filter_name: Option<String>) -> Option<String> {
    let mut dialog = app
        .dialog()
        .file()
        .add_filter(filter_name.unwrap_or_else(|| "Programs".into()), &["exe"]);
    if let Some(title) = title {
        dialog = dialog.set_title(title);
    }
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        dialog = dialog.set_parent(&window);
    }
    let picked = dialog.blocking_pick_file()?;
    picked.into_path().ok().map(|path| path.to_string_lossy().into_owned())
}
