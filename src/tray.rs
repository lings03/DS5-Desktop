//! Tray icon: tooltip with the controller summary, a menu with open / status /
//! per-game profile status / pause switching / start with Windows / quit, and
//! left click to open the window. Lives on the UI thread.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::backend::{App, Event};
use crate::{settings, shell};
use rust_i18n::t;

const OPEN: &str = "open";
const PAUSE_PROFILES: &str = "pause-profiles";
const AUTOSTART: &str = "autostart";
const QUIT: &str = "quit";

pub struct Tray {
    icon: TrayIcon,
    open: MenuItem,
    status: MenuItem,
    profile: MenuItem,
    pause_profiles: CheckMenuItem,
    autostart: CheckMenuItem,
    quit: MenuItem,
}

impl Tray {
    pub fn new(app: &App) -> anyhow::Result<Self> {
        let open = MenuItem::with_id(OPEN, "", true, None);
        let status = MenuItem::new("", false, None);
        let profile = MenuItem::new("", false, None);
        let pause_profiles = CheckMenuItem::with_id(PAUSE_PROFILES, "", true, false, None);
        let autostart = CheckMenuItem::with_id(AUTOSTART, "", true, false, None);
        let quit = MenuItem::with_id(QUIT, "", true, None);
        let menu = Menu::with_items(&[
            &open,
            &PredefinedMenuItem::separator(),
            &status,
            &profile,
            &PredefinedMenuItem::separator(),
            &pause_profiles,
            &autostart,
            &quit,
        ])?;

        let handler = App::clone(app);
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            let changed = match event.id().as_ref() {
                OPEN => return handler.send(Event::ShowWindow),
                QUIT => return handler.send(Event::Quit),
                // Pausing clears the overlay; un-pausing also lifts a flap suspension.
                PAUSE_PROFILES => settings::update(&handler, |s| s.profiles_paused = !s.profiles_paused),
                AUTOSTART => settings::update(&handler, |s| s.autostart = !s.autostart),
                _ => return,
            };
            if let Err(error) = changed {
                log::warn!("tray change failed: {error}");
                // The menu already flipped its check mark.
                handler.send(Event::Settings(settings::get(&handler)));
            }
        })));
        let handler = App::clone(app);
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                handler.send(Event::ShowWindow);
            }
        }));

        let icon =
            TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_icon(image()?).build()?;
        let tray = Self { icon, open, status, profile, pause_profiles, autostart, quit };
        tray.refresh(app);
        Ok(tray)
    }

    /// Re-applies the texts, the tooltip and the check marks.
    pub fn refresh(&self, app: &App) {
        let settings = settings::get(app);
        let summary = shell::controller_summary(&app.controller());
        let idle = t!("tray.profileNone");
        let profile = app.profiles().map_or_else(|| idle.clone(), |profiles| shell::profile_summary(&profiles.state()));
        self.open.set_text(t!("tray.open"));
        self.status.set_text(&summary);
        self.profile.set_text(&profile);
        self.pause_profiles.set_text(t!("tray.pauseProfiles"));
        self.pause_profiles.set_checked(settings.profiles_paused);
        self.autostart.set_text(t!("tray.autostart"));
        self.autostart.set_checked(settings.autostart);
        self.quit.set_text(t!("tray.quit"));
        let mut tooltip = format!("{} · {summary}", t!("app.name"));
        if profile != idle {
            tooltip.push('\n');
            tooltip.push_str(&profile);
        }
        let _ = self.icon.set_tooltip(Some(tooltip));
    }
}

/// The tray draws at the small icon size (16 px at 100 % scaling). Loading that
/// size from the executable's icon keeps the larger controls drawn for it.
fn image() -> anyhow::Result<Icon> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    let size = match unsafe { GetSystemMetrics(SM_CXSMICON) } {
        size if size > 0 => size as u32,
        _ => 16,
    };
    // winresource numbers the application icon 1.
    Ok(Icon::from_resource(1, Some((size, size)))?)
}
