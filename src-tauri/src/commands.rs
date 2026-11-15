//! Tauri commands for the device backend. The webview reaches the dongle only
//! through these; the report allow-list lives in `device::protocol`.

use tauri::{AppHandle, State};

use crate::device::protocol::DongleStatus;
use crate::device::{DeviceInfo, DeviceManager};
use crate::settings::{self, DesktopSettings};
use crate::shell::{Shell, ShellStrings};
use crate::tray;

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

#[tauri::command]
pub fn set_desktop_settings(app: AppHandle, settings: DesktopSettings) -> Result<DesktopSettings, String> {
    settings::set(&app, settings)
}

/// Translated tray strings from the webview (follows the i18next language).
#[tauri::command]
pub fn set_shell_strings(app: AppHandle, shell: State<'_, Shell>, strings: ShellStrings) {
    if let Ok(mut guard) = shell.strings.lock() {
        *guard = strings;
    }
    tray::refresh(&app);
}
