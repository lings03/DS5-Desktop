//! Tray icon: tooltip with the controller summary, a menu with open /
//! status / per-game profile status / pause per-game switching / start with
//! Windows / quit, and left click to open the window.

use std::sync::Mutex;

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::shell::{self, Shell};

const TRAY_ID: &str = "main";
const MENU_OPEN: &str = "open";
const MENU_STATUS: &str = "status";
const MENU_PROFILE: &str = "profile";
const MENU_PAUSE_PROFILES: &str = "pause-profiles";
const MENU_AUTOSTART: &str = "autostart";
const MENU_QUIT: &str = "quit";

pub struct Tray {
    icon: TrayIcon,
    open: MenuItem<tauri::Wry>,
    status: MenuItem<tauri::Wry>,
    profile: MenuItem<tauri::Wry>,
    pause_profiles: CheckMenuItem<tauri::Wry>,
    autostart: CheckMenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

#[derive(Default)]
pub struct TrayState(pub Mutex<Option<Tray>>);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let strings = app.state::<Shell>().strings();
    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let paused = crate::settings::get(app).profiles_paused;

    let open = MenuItem::with_id(app, MENU_OPEN, &strings.tray_open, true, None::<&str>)?;
    let status = MenuItem::with_id(app, MENU_STATUS, &strings.tray_no_controller, false, None::<&str>)?;
    let profile = MenuItem::with_id(app, MENU_PROFILE, &strings.tray_profile_none, false, None::<&str>)?;
    let pause_profiles =
        CheckMenuItem::with_id(app, MENU_PAUSE_PROFILES, &strings.tray_pause_profiles, true, paused, None::<&str>)?;
    let autostart =
        CheckMenuItem::with_id(app, MENU_AUTOSTART, &strings.tray_autostart, true, autostart_enabled, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, &strings.tray_quit, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &status,
            &profile,
            &PredefinedMenuItem::separator(app)?,
            &pause_profiles,
            &autostart,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(&strings.app_name)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN => shell::show_main(app),
            MENU_PAUSE_PROFILES => toggle_profiles_paused(app),
            MENU_AUTOSTART => toggle_autostart(app),
            MENU_QUIT => app.state::<Shell>().quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                shell::show_main(tray.app_handle());
            }
        });
    if let Some(icon) = tray_image(app) {
        builder = builder.icon(icon);
    }
    let icon = builder.build(app)?;

    let tray = Tray { icon, open, status, profile, pause_profiles, autostart, quit };
    if let Ok(mut guard) = app.state::<TrayState>().0.lock() {
        *guard = Some(tray);
    }
    refresh(app);
    Ok(())
}

/// The tray draws at the small icon size (16 px at 100 % scaling). Loading that
/// size from the executable's icon picks the simplified small artwork, instead
/// of Windows shrinking the 32 px window icon with its signal arcs.
fn tray_image(app: &AppHandle) -> Option<Image<'static>> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
        let size = match unsafe { GetSystemMetrics(SM_CXSMICON) } {
            n if n > 0 => n as u32,
            _ => 16,
        };
        if let Ok(image) = Image::from_app_icon_resource(size) {
            return Some(image);
        }
    }
    app.default_window_icon().map(|image| image.clone().to_owned())
}

/// Re-applies strings, tooltip, status lines and the check marks.
pub fn refresh(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let strings = shell.strings();
    let summary = shell.controller().summary(&strings);
    let profile = crate::profiles::state(app).map(|state| shell::profile_summary(&state, &strings));
    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let paused = crate::settings::get(app).profiles_paused;
    let state = app.state::<TrayState>();
    let Ok(guard) = state.0.lock() else { return };
    let Some(tray) = guard.as_ref() else { return };
    let _ = tray.open.set_text(&strings.tray_open);
    let _ = tray.status.set_text(&summary);
    let _ = tray.profile.set_text(profile.as_deref().unwrap_or(&strings.tray_profile_none));
    let _ = tray.pause_profiles.set_text(&strings.tray_pause_profiles);
    let _ = tray.pause_profiles.set_checked(paused);
    let _ = tray.autostart.set_text(&strings.tray_autostart);
    let _ = tray.autostart.set_checked(autostart_enabled);
    let _ = tray.quit.set_text(&strings.tray_quit);
    let tooltip = match &profile {
        Some(line) if line != &strings.tray_profile_none => format!("{} · {}\n{}", strings.app_name, summary, line),
        _ => format!("{} · {}", strings.app_name, summary),
    };
    let _ = tray.icon.set_tooltip(Some(tooltip));
}

/// [`refresh`] from a background thread. Menu updates run on the main thread
/// and a direct call waits for it; Quit holds the main thread while the
/// profile engine and the device worker finish, so they must never wait back.
pub fn refresh_later(app: &AppHandle) {
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || refresh(&handle)) {
        log::warn!("tray refresh failed: {error}");
    }
}

pub fn set_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    let result = if enabled { launcher.enable() } else { launcher.disable() };
    result.map_err(|e| e.to_string())
}

fn toggle_autostart(app: &AppHandle) {
    let enabled = app.autolaunch().is_enabled().unwrap_or(false);
    if let Err(error) = set_autostart(app, !enabled) {
        log::warn!("autostart toggle failed: {error}");
    }
    refresh(app);
    crate::settings::notify_changed(app);
}

/// Pausing clears the overlay; un-pausing also lifts a flap suspension.
fn toggle_profiles_paused(app: &AppHandle) {
    let mut settings = crate::settings::get(app);
    settings.profiles_paused = !settings.profiles_paused;
    if let Err(error) = crate::settings::set(app, settings) {
        log::warn!("pause toggle failed: {error}");
        refresh(app);
    }
}
