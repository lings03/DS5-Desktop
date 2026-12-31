mod commands;
mod device;
mod flyout;
mod notify;
mod profiles;
mod settings;
mod shell;
mod tray;
mod updates;
mod usb_health;

use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use device::{DeviceEvent, DeviceManager};
use flyout::{FlyoutKind, PendingFlyout};
use notify::{BatteryAlerts, ConnectionDebounce};
use profiles::store::ProfileStore;
use profiles::Profiles;
use settings::SettingsStore;
use shell::{ControllerState, Shell, MAIN_WINDOW};
use tray::TrayState;

pub const EVENT_DEVICE_CONNECTED: &str = "ds5://device-connected";
pub const EVENT_DEVICE_DISCONNECTED: &str = "ds5://device-disconnected";
pub const EVENT_STATUS: &str = "ds5://status";
pub const EVENT_INPUT_REPORT: &str = "ds5://input-report";

/// Passed by the autostart registry entry, so a login launch can stay in the tray.
pub const AUTOSTART_ARG: &str = "--autostart";
const UPDATE_TRAY_ARG: &str = "--updated-in-tray";
// Private run_return codes. A portable update relaunches after Tauri has
// released its single-instance lock, independent of the old launch arguments.
const RESTART_VISIBLE: i32 = 100;
const RESTART_TRAY: i32 = 101;

fn restart_args(env: &mut tauri::Env, code: i32) {
    env.args_os.truncate(1);
    if code == RESTART_TRAY {
        env.args_os.push(UPDATE_TRAY_ARG.into());
    }
}

#[derive(Default)]
struct Notifier {
    battery: BatteryAlerts,
    connection: ConnectionDebounce,
}

#[derive(Default)]
struct NotifierState(Mutex<Notifier>);

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("ds5dongle_desktop_lib=info")).init();
    let started_by_autostart = std::env::args().any(|arg| arg == AUTOSTART_ARG);
    let updated_in_tray = std::env::args().any(|arg| arg == UPDATE_TRAY_ARG);

    let app = tauri::Builder::default()
        // Must be first: a second launch only focuses the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| shell::show_main(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])))
        // Opens the project links in the default browser; the capability
        // limits it to the hosts listed in capabilities/default.json.
        .plugin(tauri_plugin_opener::init())
        // Native file dialog, used from Rust only (pick_executable); the
        // webview is granted no dialog permission.
        .plugin(tauri_plugin_dialog::init())
        .manage(Shell::default())
        .manage(TrayState::default())
        .manage(NotifierState::default())
        .manage(PendingFlyout::default())
        .manage(updates::Updates::default())
        .manage(usb_health::UsbHealth::default())
        .setup(move |app| {
            let handle = app.handle().clone();
            app.manage(SettingsStore::load(&handle));
            // Before the device starts: it forwards device events to the engine.
            let store = ProfileStore::load(handle.path().app_config_dir().ok());
            let paused = settings::get(&handle).profiles_paused;
            app.manage(Profiles::start(&handle, store, paused));
            tray::create(&handle)?;
            flyout::create(&handle)?;

            let events = handle.clone();
            app.manage(DeviceManager::start(move |event| on_device_event(&events, event)));
            spawn_disconnect_announcer(handle.clone());
            usb_health::start(handle.clone());

            let stay_hidden = updated_in_tray || (started_by_autostart && settings::get(&handle).start_minimized);
            if !stay_hidden {
                shell::show_main(&handle);
            }
            updates::desktop::start(handle);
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
                // Either way the window stays until Quit decides: hidden to
                // the tray, or kept while the user is asked about unsaved edits.
                api.prevent_close();
                if settings::get(app).close_to_tray {
                    let _ = window.hide();
                } else {
                    app.state::<Shell>().quit(app);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::device_info,
            commands::device_status,
            commands::manage_pairing,
            commands::usb_warning,
            commands::get_feature,
            commands::set_feature,
            commands::start_input_reports,
            commands::stop_input_reports,
            commands::get_desktop_settings,
            commands::set_desktop_settings,
            commands::set_shell_strings,
            commands::preview_flyout,
            commands::flyout_pending,
            commands::flyout_ready,
            commands::flyout_dismissed,
            commands::flyout_clicked,
            commands::set_unsaved_changes,
            commands::quit_app,
            commands::get_profile_config,
            commands::set_profile_config,
            commands::get_profile_state,
            commands::set_profiles_paused,
            commands::resume_profile_identity,
            commands::list_running_apps,
            commands::pick_executable,
            updates::desktop::desktop_update_status,
            updates::desktop::acknowledge_desktop_update,
            updates::desktop::check_desktop_update,
            updates::desktop::download_desktop_update,
            updates::desktop::install_desktop_update,
            updates::firmware::firmware_target,
            updates::firmware::check_firmware_update,
            updates::firmware::install_firmware,
            updates::firmware::cancel_firmware_update,
            updates::firmware::firmware_progress,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    let mut env = app.env();
    let code = app.run_return(|app, event| {
        // Hidden windows keep the app alive in the tray; only Quit exits.
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() && !app.state::<Shell>().is_quitting() {
                api.prevent_exit();
            }
        }
    });
    if matches!(code, RESTART_VISIBLE | RESTART_TRAY) {
        restart_args(&mut env, code);
        tauri::process::restart(&env);
    }
    std::process::exit(code);
}

#[test]
fn portable_restart_does_not_replay_login_or_previous_update_flags() {
    let mut env = tauri::Env::default();
    env.args_os = vec!["desktop.exe".into(), AUTOSTART_ARG.into()];
    restart_args(&mut env, RESTART_TRAY);
    assert_eq!(env.args_os, ["desktop.exe", UPDATE_TRAY_ARG]);
    restart_args(&mut env, RESTART_VISIBLE);
    assert_eq!(env.args_os, ["desktop.exe"]);
}

fn on_device_event(app: &AppHandle, event: DeviceEvent) {
    // On the device worker thread, right after the event: for a status, the
    // time it was read. The engine uses it to tell old reads from new ones.
    profiles::on_device_event(app, &event, Instant::now());
    let shell = app.state::<Shell>();
    let notifier = app.state::<NotifierState>();
    let result = match &event {
        DeviceEvent::Connected(info) => {
            let controller = ControllerState::from_info(info);
            shell.set_controller(controller.clone());
            tray::refresh_later(app);
            let announce = notifier.0.lock().map(|mut n| {
                n.battery.reset();
                if let Some(battery) = controller.battery() {
                    // Primes the thresholds; the connected flyout shows the level.
                    n.battery.update(&battery);
                }
                n.connection.on_connected()
            });
            if announce.unwrap_or(true) {
                flyout::notify(app, FlyoutKind::Connected, &controller);
            }
            app.emit(EVENT_DEVICE_CONNECTED, info)
        }
        DeviceEvent::Disconnected { expected } => {
            shell.set_controller(ControllerState::default());
            tray::refresh_later(app);
            if let Ok(mut n) = notifier.0.lock() {
                n.battery.reset();
                n.connection.on_disconnected(Instant::now(), *expected);
            }
            app.emit(EVENT_DEVICE_DISCONNECTED, serde_json::json!({ "expected": expected }))
        }
        DeviceEvent::Status(status) => {
            let mut controller = shell.controller();
            controller.status = Some(status.clone());
            shell.set_controller(controller.clone());
            tray::refresh_later(app);
            let alert = status
                .battery
                .and_then(|battery| notifier.0.lock().ok().and_then(|mut n| n.battery.update(&battery)));
            if let Some(alert) = alert {
                flyout::notify(app, alert.into(), &controller);
            }
            app.emit(EVENT_STATUS, status)
        }
        DeviceEvent::Input(report) => app.emit(EVENT_INPUT_REPORT, report),
    };
    if let Err(error) = result {
        log::warn!("emit failed: {error}");
    }
}

/// Announces a disconnect once it has lasted past the grace period.
fn spawn_disconnect_announcer(app: AppHandle) {
    let spawned = thread::Builder::new().name("ds5-notify".into()).spawn(move || loop {
        thread::sleep(Duration::from_millis(500));
        let due = app
            .state::<NotifierState>()
            .0
            .lock()
            .map(|mut n| n.connection.poll(Instant::now()))
            .unwrap_or(false);
        if due && !app.state::<Shell>().controller().connected {
            flyout::notify(&app, FlyoutKind::Disconnected, &ControllerState::default());
        }
    });
    if let Err(error) = spawned {
        log::warn!("notification thread failed to start: {error}");
    }
}
