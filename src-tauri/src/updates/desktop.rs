use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::{background, bootsel, github, ready, Updates};
use crate::device::DeviceManager;
use crate::settings::SettingsStore;
use crate::shell::{Shell, MAIN_WINDOW};

const EVENT: &str = "ds5://desktop-update";
const CACHE: &str = "desktop-update.json";
const SEEN_VERSION: &str = "desktop-version.txt";
const DAY_MS: u64 = 86_400_000;
const MAX_EXE: u64 = 64 * 1024 * 1024;

// Keep the verified bytes private to this process. Restart never depends on
// another network request or on a previously downloaded, writable executable.
pub(super) struct Prepared {
    version: String,
    setup: bool,
    bytes: Vec<u8>,
}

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
    upgrade: Option<Upgrade>,
}

#[derive(Clone, Serialize)]
struct Upgrade {
    from: Option<String>,
    to: String,
}

#[derive(Copy, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Checking,
    Downloading,
    Installing,
    Ready,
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

fn remember_version(dir: &Path, current: &str) {
    if let Err(e) = fs::create_dir_all(dir).and_then(|_| fs::write(dir.join(SEEN_VERSION), current)) {
        log::warn!("could not save the acknowledged Desktop version: {e}");
    }
}

// Run only at startup. A check or a downloaded installer is not an upgrade.
// A tray restart can be followed by another upgrade before the window opens.
fn pending_upgrade(dir: &Path, current: &str, saved: Option<&Check>) -> Option<Upgrade> {
    let previous = fs::read_to_string(dir.join(SEEN_VERSION)).ok().and_then(|v| stable(v.trim()));
    if let Some(previous) = previous {
        let from = previous.to_string();
        return newer(current, &from).then(|| Upgrade { from: Some(from), to: current.into() });
    }
    // A pre-1.2.2 portable updater recorded the destination but not the old
    // version. Show just this release rather than guessing a starting version.
    if saved.is_some_and(|c| c.last_checked.is_some() && c.latest.as_deref() == Some(current)) {
        return Some(Upgrade { from: None, to: current.into() });
    }
    remember_version(dir, current);
    None
}

#[tauri::command]
pub fn acknowledge_desktop_update(app: AppHandle) {
    let updates = app.state::<Updates>();
    let pending = updates.desktop.lock().unwrap().upgrade.take();
    if let (Some(upgrade), Ok(dir)) = (pending, app.path().app_config_dir()) {
        remember_version(&dir, &upgrade.to);
    }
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
    let mut pending = updates.desktop_task.try_lock().map_err(|_| "busy")?;
    publish(app, Phase::Checking, None, None);
    match release() {
        Ok((version, _)) => {
            if pending.as_ref().is_some_and(|p| p.version != version) {
                *pending = None;
            }
            let check = Check { latest: Some(version), last_checked: Some(now()) };
            if let Ok(dir) = app.path().app_config_dir() {
                let saved =
                    fs::create_dir_all(&dir).and_then(|_| fs::write(dir.join(CACHE), serde_json::to_vec(&check)?));
                if let Err(e) = saved {
                    log::warn!("could not save last desktop check: {e}");
                }
            }
            let phase = if pending.is_some() { Phase::Ready } else { Phase::Idle };
            Ok(publish(app, phase, None, Some(check)))
        }
        Err(error) => {
            let phase = if pending.is_some() { Phase::Ready } else { Phase::Error };
            Ok(publish(app, phase, Some(error), None))
        }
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
        && app.state::<DeviceManager>().confirmed_idle()
        && app.get_webview_window(MAIN_WINDOW).and_then(|w| w.is_visible().ok()) == Some(false)
        && bootsel::usb_idle()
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
fn fetch(version: &str) -> Result<Prepared, String> {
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
    Ok(Prepared { version: version.into(), setup, bytes })
}

#[cfg(not(windows))]
fn fetch(_: &str) -> Result<Prepared, String> {
    Err("unavailable".into())
}

fn download(app: &AppHandle, version: &str) -> Result<Status, String> {
    let updates = app.state::<Updates>();
    let mut pending = updates.desktop_task.try_lock().map_err(|_| "busy")?;
    let status = desktop_update_status(app.clone());
    if !status.available || status.check.latest.as_deref() != Some(version) {
        return Err("changed".into());
    }
    if pending.is_none() {
        publish(app, Phase::Downloading, None, None);
        match fetch(version) {
            Ok(package) => *pending = Some(package),
            Err(code) => return Ok(publish(app, Phase::Error, Some(code), None)),
        }
    }
    Ok(publish(app, Phase::Ready, None, None))
}

#[tauri::command]
pub async fn download_desktop_update(app: AppHandle, version: String) -> Result<Status, String> {
    background(move || download(&app, &version)).await
}

#[cfg(windows)]
fn installer_args(automatic: bool) -> &'static [&'static str] {
    // Tauri NSIS uses /S for silent mode, /R to relaunch on success.
    if automatic {
        &["/UPDATE", "/S", "/R", "/ARGS", crate::UPDATE_TRAY_ARG]
    } else {
        &["/UPDATE", "/S", "/R"]
    }
}

#[cfg(windows)]
fn apply(app: &AppHandle, package: &Prepared, automatic: bool) -> Result<(), String> {
    use std::io::Write;
    if installed()? != package.setup {
        return Err("changed".into());
    }
    let dir = app.path().app_cache_dir().map_err(|_| "install")?.join("updates");
    fs::create_dir_all(&dir).map_err(|_| "install")?;
    let mut file = tempfile::Builder::new().suffix(".exe").tempfile_in(&dir).map_err(|_| "install")?;
    file.write_all(&package.bytes).and_then(|_| file.as_file().sync_all()).map_err(|_| "install")?;
    let path = file.into_temp_path();
    // The user may have opened the window or plugged in a controller since the last tick.
    ready(app)?;
    if automatic && !can_auto_install(app) {
        return Err("busy".into());
    }
    publish(app, Phase::Installing, None, None);
    if package.setup {
        let installer = dir.join("DS5-Desktop-update.exe");
        path.persist(&installer).map_err(|_| "install")?;
        std::process::Command::new(installer).args(installer_args(automatic)).spawn().map_err(|_| "install")?;
        app.state::<Shell>().exit(app, 0);
    } else {
        self_replace::self_replace(&path).map_err(|_| "install")?;
        app.state::<Shell>().exit(app, if automatic { crate::RESTART_TRAY } else { crate::RESTART_VISIBLE });
    }
    Ok(())
}

#[cfg(not(windows))]
fn apply(_: &AppHandle, _: &Prepared, _: bool) -> Result<(), String> {
    Err("unavailable".into())
}

fn install(app: &AppHandle, version: &str, automatic: bool) -> Result<(), String> {
    let updates = app.state::<Updates>();
    let mut pending = updates.desktop_task.try_lock().map_err(|_| "busy")?;
    let package = pending.as_ref().filter(|p| p.version == version).ok_or("changed")?;
    let _install = updates.begin(app)?;
    let result = apply(app, package, automatic);
    if let Err(code) = &result {
        if code == "changed" {
            *pending = None;
            publish(app, Phase::Error, Some(code.clone()), None);
        } else {
            let error = (!(automatic && code == "busy")).then(|| code.clone());
            publish(app, Phase::Ready, error, None);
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
    if !cfg!(debug_assertions) {
        if let Ok(dir) = app.path().app_config_dir() {
            let upgrade = pending_upgrade(&dir, env!("CARGO_PKG_VERSION"), saved.as_ref());
            app.state::<Updates>().desktop.lock().unwrap().upgrade = upgrade;
        }
    }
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
    let Some(version) = status.check.latest else { return Ok(()) };
    if status.phase != Phase::Ready {
        if let Some(error) = download(app, &version)?.error {
            return Err(error);
        }
    }
    if can_auto_install(app) {
        match install(app, &version, true) {
            Err(code) if code == "busy" => return Ok(()),
            result => result?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_wait_for_an_upgrade_and_remain_pending_until_acknowledged() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let available = Check { latest: Some("1.2.2".into()), last_checked: Some(100) };
        assert!(pending_upgrade(dir, "1.1.1", None).is_none());
        assert!(pending_upgrade(dir, "1.1.1", Some(&available)).is_none());
        assert_eq!(pending_upgrade(dir, "1.2.1", None).unwrap().from.as_deref(), Some("1.1.1"));
        let pending = pending_upgrade(dir, "1.2.2", Some(&available)).unwrap();
        assert_eq!(pending.from.as_deref(), Some("1.1.1"));
        assert_eq!(pending.to, "1.2.2");
        remember_version(dir, &pending.to);
        assert!(pending_upgrade(dir, "1.2.2", Some(&available)).is_none());
        assert!(pending_upgrade(dir, "1.2.0", None).is_none());
    }

    #[test]
    fn legacy_portable_update_only_promises_the_current_version() {
        let dir = tempfile::tempdir().unwrap();
        let check = Check { latest: Some("1.2.2".into()), last_checked: Some(100) };
        let upgrade = pending_upgrade(dir.path(), "1.2.2", Some(&check)).unwrap();
        assert!(upgrade.from.is_none());
        remember_version(dir.path(), &upgrade.to);
        assert!(pending_upgrade(dir.path(), "1.2.2", Some(&check)).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn both_update_paths_are_silent_and_only_automatic_restarts_in_the_tray() {
        assert_eq!(installer_args(false), ["/UPDATE", "/S", "/R"]);
        assert_eq!(installer_args(true), ["/UPDATE", "/S", "/R", "/ARGS", crate::UPDATE_TRAY_ARG]);
    }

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
