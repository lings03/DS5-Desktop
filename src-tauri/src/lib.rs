mod commands;
mod device;

use tauri::{AppHandle, Emitter, Manager};

use device::{DeviceEvent, DeviceManager};

pub const EVENT_DEVICE_CONNECTED: &str = "ds5://device-connected";
pub const EVENT_DEVICE_DISCONNECTED: &str = "ds5://device-disconnected";
pub const EVENT_STATUS: &str = "ds5://status";
pub const EVENT_INPUT_REPORT: &str = "ds5://input-report";

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("ds5dongle_desktop_lib=info")).init();

    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let manager = DeviceManager::start(move |event| on_device_event(&handle, event));
            app.manage(manager);
            if let Some(window) = app.get_webview_window("main") {
                window.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::device_info,
            commands::device_status,
            commands::get_feature,
            commands::set_feature,
            commands::start_input_reports,
            commands::stop_input_reports,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn on_device_event(app: &AppHandle, event: DeviceEvent) {
    let result = match &event {
        DeviceEvent::Connected(info) => app.emit(EVENT_DEVICE_CONNECTED, info),
        DeviceEvent::Disconnected { expected } => {
            app.emit(EVENT_DEVICE_DISCONNECTED, serde_json::json!({ "expected": expected }))
        }
        DeviceEvent::Status(status) => app.emit(EVENT_STATUS, status),
        DeviceEvent::Input(report) => app.emit(EVENT_INPUT_REPORT, report),
    };
    if let Err(error) = result {
        log::warn!("emit failed: {error}");
    }
}
