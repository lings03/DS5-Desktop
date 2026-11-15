//! Tauri commands for the device backend. The webview reaches the dongle only
//! through these; the report allow-list lives in `device::protocol`.

use tauri::State;

use crate::device::protocol::DongleStatus;
use crate::device::{DeviceInfo, DeviceManager};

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
