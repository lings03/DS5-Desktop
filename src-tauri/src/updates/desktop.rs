use std::fs;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::{background, github, ready, Updates};
use crate::device::DeviceManager;
use crate::settings::SettingsStore;
use crate::shell::{Shell, MAIN_WINDOW};

const EVENT: &str = "ds5://desktop-update";
const CACHE: &str = "desktop-update.json";
const DAY_MS: u64 = 86_400_000;
const MAX_EXE: u64 = 64 * 1024 * 1024;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Check {
    latest: Option<String>,
    last_checked: Option<u64>,
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    #[serde(flatten)]
    check: Check,
    available: bool,
    phase: Phase,
    error: Option<String>,
}

#[derive(Copy, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Checking,
    Downloading,
    Installing,
    Deferred,
    Error,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn due(last: Option<u64>, days: u8, time: u64) -> bool {
    last.is_none_or(|last| time < last || time - last >= u64::from(days.max(1)) * DAY_MS)
}

fn stable(version: &str) -> Option<Version> {
    Version::parse(version).ok().filter(|v| v.pre.is_empty() && v.build.is_empty())
}

fn newer(latest: &str, current: &str) -> bool {
    matches!((stable(latest), stable(current)), (Some(a), Some(b)) if a > b)
}

fn publish(app: &AppHandle, phase: Phase, error: Option<String>, check: Option<Check>) -> Status {
    let updates = app.state::<Updates>();
    let mut status = updates.desktop.lock().unwrap();
    if let Some(check) = check {
        status.available = check.latest.as_deref().is_some_and(|v| newer(v, env!("CARGO_PKG_VERSION")));
        status.check = check;
    }
    status.error = error;
    status.phase = phase;
    let _ = app.emit(EVENT, &*status);
    status.clone()
}

#[tauri::command]
pub fn desktop_update_status(app: AppHandle) -> Status {
    app.state::<Updates>().desktop.lock().unwrap().clone()
}

fn filename(version: &str, installed: bool) -> String {
    let variant = if installed { "setup" } else { "portable" };
    format!("DS5-Dongle_{version}_x64-{variant}.exe")
}

fn release() -> Result<(String, github::Release), String> {
    let release = github::latest(github::DESKTOP)?;
    let version = release.name.as_deref().and_then(stable).ok_or("release")?.to_string();
    if !release.has(&filename(&version, true)) || !release.has(&filename(&version, false)) {
        return Err("release".into());
    }
    Ok((version, release))
}

fn check(app: &AppHandle) -> Result<Status, String> {
    let updates = app.state::<Updates>();
    let _task = updates.desktop_task.try_lock().map_err(|_| "busy")?;
    publish(app, Phase::Checking, None, None);
    match release() {
        Ok((version, _)) => {
            let check = Check { latest: Some(version), last_checked: Some(now()) };
            if let Ok(dir) = app.path().app_config_dir() {
                let saved =
                    fs::create_dir_all(&dir).and_then(|_| fs::write(dir.join(CACHE), serde_json::to_vec(&check)?));
                if let Err(e) = saved {
                    log::warn!("could not save last desktop check: {e}");
                }
            }
            Ok(publish(app, Phase::Idle, None, Some(check)))
        }
        Err(error) => Ok(publish(app, Phase::Error, Some(error), None)),
    }
}

#[tauri::command]
pub async fn check_desktop_update(app: AppHandle) -> Result<Status, String> {
    background(move || check(&app)).await
}

fn can_auto_install(app: &AppHandle) -> bool {
    let settings = app.state::<SettingsStore>().snapshot();
    settings.update_checks
        && settings.auto_install
        && ready(app).is_ok()
        && app.state::<DeviceManager>().current().is_none()
        && app.get_webview_window(MAIN_WINDOW).and_then(|w| w.is_visible().ok()) == Some(false)
}

// The project builds per-user NSIS installers and standalone binaries. A
// portable copy can coexist with an installation, even in the same account.
#[cfg(windows)]
fn installed() -> Result<bool, String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let key = RegKey::predef(HKEY_CURRENT_USER);
    let exe = std::env::current_exe().map_err(|_| "install")?;
    let Ok(uninstall) = key.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DS5 Dongle") else {
        return Ok(false);
    };
    let path: String = uninstall.get_value("InstallLocation").map_err(|_| "install")?;
    let installed = std::path::Path::new(path.trim_matches('"')).join("ds5dongle-desktop.exe");
    Ok(installed.as_os_str().eq_ignore_ascii_case(exe.as_os_str()))
}

#[cfg(windows)]
fn apply(app: &AppHandle, version: &str, automatic: bool) -> Result<(), String> {
    use std::io::Write;
    if cfg!(debug_assertions) || !cfg!(target_arch = "x86_64") {
        return Err("unavailable".into());
    }
    if !newer(version, env!("CARGO_PKG_VERSION")) {
        return Err("changed".into());
    }
    let (latest, release) = release()?;
    if latest != version {
        return Err("changed".into());
    }
    let setup = installed()?;
    let bytes = release.download(github::DESKTOP, &filename(version, setup), MAX_EXE)?;
    if !bytes.starts_with(b"MZ") {
        return Err("integrity".into());
    }
    let dir = app.path().app_cache_dir().map_err(|_| "install")?.join("updates");
    fs::create_dir_all(&dir).map_err(|_| "install")?;
    let mut file = tempfile::Builder::new().suffix(".exe").tempfile_in(&dir).map_err(|_| "install")?;
    file.write_all(&bytes).and_then(|_| file.as_file().sync_all()).map_err(|_| "install")?;
    let path = file.into_temp_path();
    // Recheck switches, device, unsaved edits and visibility after network I/O.
    ready(app)?;
    if automatic && !can_auto_install(app) {
        return Err("busy".into());
    }
    publish(app, Phase::Installing, None, None);
    if setup {
        let installer = dir.join("DS5-Desktop-update.exe");
        path.persist(&installer).map_err(|_| "install")?;
        let mut command = std::process::Command::new(installer);
        command.args(["/UPDATE", if automatic { "/S" } else { "/P" }, "/R"]);
        if automatic {
            command.args(["/ARGS", crate::AUTOSTART_ARG]);
        }
        command.spawn().map_err(|_| "install")?;
    } else {
        self_replace::self_replace(&path).map_err(|_| "install")?;
    }
    app.state::<Shell>().exit(app, !setup);
    Ok(())
}

#[cfg(not(windows))]
fn apply(_: &AppHandle, _: &str, _: bool) -> Result<(), String> {
    Err("unavailable".into())
}

fn install(app: &AppHandle, version: &str, automatic: bool) -> Result<(), String> {
    let updates = app.state::<Updates>();
    let _task = updates.desktop_task.try_lock().map_err(|_| "busy")?;
    let _install = updates.begin(app)?;
    publish(app, Phase::Downloading, None, None);
    let result = apply(app, version, automatic);
    if let Err(code) = &result {
        if automatic && code == "busy" {
            publish(app, Phase::Deferred, None, None);
        } else {
            publish(app, Phase::Error, Some(code.clone()), None);
        }
    }
    result
}

#[tauri::command]
pub async fn install_desktop_update(app: AppHandle, version: String) -> Result<(), String> {
    background(move || install(&app, &version, false)).await
}

pub fn start(app: AppHandle) {
    let saved = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|dir| fs::read(dir.join(CACHE)).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    publish(&app, Phase::Idle, None, saved);
    let spawned = thread::Builder::new().name("ds5-updates".into()).spawn(move || {
        // Tray mode can suspend the webview, so it must not own this timer.
        thread::sleep(Duration::from_secs(5));
        loop {
            let delay = if tick(&app).is_ok() { 30 } else { 3600 };
            thread::sleep(Duration::from_secs(delay));
        }
    });
    if let Err(error) = spawned {
        log::warn!("update timer failed to start: {error}");
    }
}

fn tick(app: &AppHandle) -> Result<(), String> {
    let settings = app.state::<SettingsStore>().snapshot();
    if !settings.update_checks {
        return Ok(());
    }
    let mut status = desktop_update_status(app.clone());
    if status.error.as_deref() == Some("changed")
        || due(status.check.last_checked, settings.update_interval_days, now())
    {
        status = check(app)?;
        if let Some(error) = status.error {
            return Err(error);
        }
    }
    if !status.available
        || !settings.auto_install
        || matches!(status.phase, Phase::Checking | Phase::Installing | Phase::Downloading)
    {
        return Ok(());
    }
    if can_auto_install(app) {
        if let Some(version) = status.check.latest {
            match install(app, &version, true) {
                Err(code) if code == "busy" => return Ok(()),
                result => result?,
            }
        }
    } else if status.phase == Phase::Idle {
        publish(app, Phase::Deferred, None, None);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_survives_restarts_and_clock_changes() {
        assert!(due(None, 7, 0));
        assert!(!due(Some(100), 3, 3 * DAY_MS + 99));
        assert!(due(Some(100), 3, 3 * DAY_MS + 100));
        assert!(due(Some(100), 7, 99));
        assert!(!due(Some(100), 30, 15 * DAY_MS));
    }

    #[test]
    fn updates_only_move_to_a_newer_stable_version() {
        assert!(newer("1.10.0", "1.9.9"));
        for version in ["latest", "1.0.1", "1.0.2", "1.1.0-rc.1", "1.2.3+build"] {
            assert!(!newer(version, "1.0.2"));
        }
    }

    #[test]
    #[ignore = "read-only check of public GitHub releases"]
    fn live_desktop_release() {
        let (version, assets) = release().unwrap();
        for setup in [true, false] {
            let bytes = assets.download(github::DESKTOP, &filename(&version, setup), MAX_EXE).unwrap();
            assert!(bytes.starts_with(b"MZ"));
        }
    }
}
