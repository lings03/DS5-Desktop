mod commands;
mod device;
mod settings;
mod shell;
mod tray;

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use device::{DeviceEvent, DeviceManager};
use settings::SettingsStore;
use shell::{ControllerState, Shell, MAIN_WINDOW};
use tray::TrayState;

pub const EVENT_DEVICE_CONNECTED: &str = "ds5://device-connected";
pub const EVENT_DEVICE_DISCONNECTED: &str = "ds5://device-disconnected";
pub const EVENT_STATUS: &str = "ds5://status";
pub const EVENT_INPUT_REPORT: &str = "ds5://input-report";

/// Passed by the autostart registry entry, so a login launch can stay in the tray.
pub const AUTOSTART_ARG: &str = "--autostart";

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("ds5dongle_desktop_lib=info")).init();
    let started_by_autostart = std::env::args().any(|arg| arg == AUTOSTART_ARG);

    let app = tauri::Builder::default()
        // Must be first: a second launch only focuses the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| shell::show_main(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])))
        .manage(Shell::default())
        .manage(TrayState::default())
        .setup(move |app| {
            let handle = app.handle().clone();
            app.manage(SettingsStore::load(&handle));
            tray::create(&handle)?;

            let events = handle.clone();
            app.manage(DeviceManager::start(move |event| on_device_event(&events, event)));

            let stay_hidden = started_by_autostart && settings::get(&handle).start_minimized;
            if !stay_hidden {
                shell::show_main(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != MAIN_WINDOW {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if app.state::<Shell>().is_quitting() {
                    return;
                }
                if settings::get(app).close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    app.state::<Shell>().quit(app);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::device_info,
            commands::device_status,
            commands::get_feature,
            commands::set_feature,
            commands::start_input_reports,
            commands::stop_input_reports,
            commands::get_desktop_settings,
            commands::set_desktop_settings,
            commands::set_shell_strings,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app, event| {
        // Hidden windows keep the app alive in the tray; only Quit exits.
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() && !app.state::<Shell>().is_quitting() {
                api.prevent_exit();
            }
        }
    });
}

fn on_device_event(app: &AppHandle, event: DeviceEvent) {
    let shell = app.state::<Shell>();
    let result = match &event {
        DeviceEvent::Connected(info) => {
            shell.set_controller(ControllerState::from_info(info));
            tray::refresh(app);
            app.emit(EVENT_DEVICE_CONNECTED, info)
        }
        DeviceEvent::Disconnected { expected } => {
            shell.set_controller(ControllerState::default());
            tray::refresh(app);
            app.emit(EVENT_DEVICE_DISCONNECTED, serde_json::json!({ "expected": expected }))
        }
        DeviceEvent::Status(status) => {
            let mut controller = shell.controller();
            controller.status = Some(status.clone());
            shell.set_controller(controller);
            tray::refresh(app);
            app.emit(EVENT_STATUS, status)
        }
        DeviceEvent::Input(report) => app.emit(EVENT_INPUT_REPORT, report),
    };
    if let Err(error) = result {
        log::warn!("emit failed: {error}");
    }
}
