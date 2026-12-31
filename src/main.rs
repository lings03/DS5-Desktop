// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

rust_i18n::i18n!("locales", fallback = "en");

mod autostart;
mod backend;
mod device;
mod flyout;
mod i18n;
mod instance;
mod legacy;
mod model;
mod notify;
mod profiles;
mod settings;
mod shell;
mod tray;
mod ui;
mod updates;
mod usb_health;

/// Passed to the relaunched copy after an unattended update.
const UPDATE_TRAY_ARG: &str = "--updated-in-tray";
// Exit codes of the event loop. A portable update relaunches after the single
// instance is released, independent of the old launch arguments.
const RESTART_VISIBLE: i32 = 100;
const RESTART_TRAY: i32 = 101;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,ds5dongle_desktop=info")).init();
    let has = |argument: &str| std::env::args().any(|given| given == argument);
    let Some(instance) = instance::Instance::acquire() else { return };
    let (app, events) = backend::Backend::new();
    legacy::import(&app);
    instance.listen(app.clone());

    let hidden = has(UPDATE_TRAY_ARG) || (has(autostart::ARGUMENT) && app.settings.snapshot().start_minimized);
    let code = ui::run(app, events, hidden);
    if matches!(code, RESTART_VISIBLE | RESTART_TRAY) {
        instance.release();
        restart(code == RESTART_TRAY);
    }
}

fn restart(tray: bool) {
    let started = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).args(tray.then_some(UPDATE_TRAY_ARG)).spawn());
    if let Err(error) = started {
        log::error!("cannot start the updated version: {error}");
    }
}
