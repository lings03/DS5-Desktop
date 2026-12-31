//! Settings of this application, not of the dongle. They apply immediately.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window,
};
use rust_i18n::t;

use super::shared::follow;
use crate::backend::Event;
use crate::flyout::{FlyoutKind, FlyoutPayload};
use crate::i18n::{self, plural, Language};
use crate::model::release_notes::{self, Release};
use crate::settings::{Corner, DesktopSettings, ThemeMode};
use crate::shell::Model;
use crate::ui::kit::*;
use crate::ui::state::AppState;
use crate::ui::theme::*;
use crate::updates::desktop::{Phase, Upgrade};

pub struct SettingsPage {
    state: Entity<AppState>,
}

/// A switch of [`DesktopSettings`]: its key in the locale files and its field.
type Toggle = (&'static str, fn(&mut DesktopSettings) -> &mut bool);

const STARTUP: [Toggle; 3] = [
    ("autostart", |s| &mut s.autostart),
    ("startMinimized", |s| &mut s.start_minimized),
    ("closeToTray", |s| &mut s.close_to_tray),
];
const NOTIFICATIONS: [Toggle; 6] = [
    ("notifyConnected", |s| &mut s.notify_connected),
    ("notifyDisconnected", |s| &mut s.notify_disconnected),
    ("notifyLowBattery", |s| &mut s.notify_low_battery),
    ("notifyChargeComplete", |s| &mut s.notify_charge_complete),
    ("notifyProfileSwitch", |s| &mut s.notify_profile_switch),
    ("notifyUsbResources", |s| &mut s.notify_usb_resources),
];

impl SettingsPage {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        follow(&state, cx);
        Self { state }
    }

    /// Stores a change made by a control.
    fn update<T: 'static>(
        &self,
        change: impl Fn(&mut DesktopSettings, T) + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let state = self.state.clone();
        move |value, _, cx| state.update(cx, |state, cx| state.update_settings(|settings| change(settings, value), cx))
    }

    fn toggle(&self, (key, field): Toggle, disabled: bool, cx: &App) -> SettingRow {
        let label = SharedString::from(t!(format!("settings.{key}.label")));
        let checked = *field(&mut self.state.read(cx).settings.clone());
        SettingRow::new(key, label.clone())
            .description(t!(format!("settings.{key}.description")))
            .disabled(disabled)
            .control(switch(key, label, checked, disabled, self.update(move |s, value| *field(s) = value)))
    }

    /// Choosing a corner shows a notification there.
    fn corner(&self, cx: &App) -> SettingRow {
        let name = |corner| match corner {
            Corner::TopLeft => t!("settings.notifyCorner.topLeft"),
            Corner::TopRight => t!("settings.notifyCorner.topRight"),
            Corner::BottomLeft => t!("settings.notifyCorner.bottomLeft"),
            Corner::BottomRight => t!("settings.notifyCorner.bottomRight"),
        };
        let state = self.state.clone();
        SettingRow::new("notify-corner", t!("settings.notifyCorner.label"))
            .description(t!("settings.notifyCorner.description"))
            .control(select(
                "notify-corner",
                Some(&self.state.read(cx).settings.notify_corner),
                Corner::ALL.map(|corner| Choice::new(corner, name(corner))).to_vec(),
                "",
                false,
                move |corner, _, cx| {
                    state.update(cx, |state, cx| state.update_settings(|settings| settings.notify_corner = corner, cx));
                    preview(&state, cx);
                },
            ))
    }

    fn appearance(&self, cx: &App) -> Group {
        let settings = &self.state.read(cx).settings;
        let theme = segmented(
            "theme",
            &settings.theme,
            vec![
                Choice::new(ThemeMode::System, t!("settings.theme.system")),
                Choice::new(ThemeMode::Light, t!("settings.theme.light")),
                Choice::new(ThemeMode::Dark, t!("settings.theme.dark")),
            ],
            false,
            cx,
            self.update(|s, theme| s.theme = theme),
        );
        let language = select(
            "language",
            Some(&settings.language.unwrap_or_else(i18n::language)),
            Language::ALL.map(|language| Choice::new(language, language.name())).to_vec(),
            "",
            false,
            self.update(|s, language| s.language = Some(language)),
        );
        Group::new(t!("settings.groups.appearance"))
            .icon("palette")
            .flush()
            .child(
                SettingRow::new("theme", t!("settings.theme.label"))
                    .description(t!("settings.theme.description"))
                    .control(theme),
            )
            .child(
                SettingRow::new("language", t!("settings.language.label"))
                    .description(t!("settings.language.description"))
                    .control(language),
            )
    }

    fn updates(&self, cx: &App) -> Group {
        let app = self.state.read(cx);
        let settings = &app.settings;
        let status = &app.desktop_update;
        let version = status.check.latest.clone().filter(|_| status.available);
        let restarting = status.phase == Phase::Installing;
        let downloading = status.phase == Phase::Downloading;
        let checked = match status.check.last_checked.and_then(local_time) {
            Some(time) => t!("updates.desktop.checked", time = time),
            None => t!("updates.desktop.manual"),
        };
        let up_to_date = status.phase == Phase::Idle && status.check.latest.is_some() && version.is_none();
        let state = self.state.clone();
        let check = button("check-updates", t!("updates.check"))
            .icon(icon("refresh-cw"))
            .loading(status.phase == Phase::Checking)
            .disabled(downloading || restarting)
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.check_desktop_update(cx)));
        let current = SettingRow::new("version", t!("updates.desktop.current", version = env!("CARGO_PKG_VERSION")))
            .description(checked)
            .when(up_to_date, |row| row.tag(tag(Tone::Success, t!("updates.current"), cx)))
            .control(check)
            .children(status.error.as_deref().map(|error| Notice::new(Tone::Danger).child(update_error(error))))
            .children(version.map(|version| self.available(version, cx)));

        let days = if settings.update_checks { settings.update_interval_days } else { 0 };
        let mut schedule = vec![Choice::new(0, t!("updates.desktop.off"))];
        schedule.extend([1, 3, 7, 14, 30].map(|days| Choice::new(days, plural("updates.desktop.days", usize::from(days)))));
        let schedule = select("schedule", Some(&days), schedule, "", false, self.update(|s, days| {
            s.update_checks = days != 0;
            s.auto_install &= days != 0;
            if days != 0 {
                s.update_interval_days = days;
            }
        }));
        let automatic = settings.update_checks;
        let auto_label = SharedString::from(t!("updates.desktop.autoInstall"));
        Group::new(t!("updates.desktop.title"))
            .icon("refresh-cw")
            .flush()
            .actions(
                Button::new("history")
                    .ghost()
                    .small()
                    .icon(icon("history"))
                    .label(t!("updates.notes.history"))
                    .on_click(|_, window, cx| show_notes(None, window, cx, |_| {})),
            )
            .child(current)
            .child(
                SettingRow::new("schedule", t!("updates.desktop.schedule"))
                    .description(t!("updates.desktop.scheduleHelp"))
                    .control(schedule),
            )
            .child(
                SettingRow::new("auto-install", auto_label.clone())
                    .description(t!("updates.desktop.autoHelp"))
                    .disabled(!automatic)
                    .control(switch(
                        "auto-install",
                        auto_label,
                        automatic && settings.auto_install,
                        !automatic,
                        self.update(|s, value| s.auto_install = value),
                    )),
            )
    }

    /// A newer version: download it, then restart into it.
    fn available(&self, version: String, cx: &App) -> Notice {
        let app = self.state.read(cx);
        let status = &app.desktop_update;
        let restarting = status.phase == Phase::Installing;
        let downloading = status.phase == Phase::Downloading;
        let ready = restarting || status.phase == Phase::Ready;
        let blocked = app.update_blocked().filter(|_| ready && !restarting);
        let title = if ready {
            t!("updates.desktop.ready", version = version)
        } else {
            t!("updates.desktop.available", version = version)
        };
        let text = if downloading {
            Some(t!("updates.progress.downloading"))
        } else if restarting {
            Some(t!("updates.progress.installing"))
        } else if let Some(blocked) = blocked {
            Some(t!(blocked))
        } else if ready && app.settings.update_checks && app.settings.auto_install {
            Some(t!("updates.desktop.deferred"))
        } else {
            ready.then(|| t!("updates.desktop.restartHelp"))
        };
        let state = self.state.clone();
        let (label, sign) = if ready {
            (t!("updates.desktop.restart"), "refresh-cw")
        } else {
            (t!("updates.desktop.download"), "download")
        };
        let action = primary_button("update", label)
            .small()
            .icon(icon(sign))
            .loading(downloading || restarting)
            .disabled(status.phase == Phase::Checking || blocked.is_some())
            .on_click(move |_, _, cx| {
                state.update(cx, |state, cx| {
                    if ready {
                        state.install_desktop_update(version.clone(), cx);
                    } else {
                        state.download_desktop_update(version.clone(), cx);
                    }
                })
            });
        Notice::new(Tone::Info).title(title).action(action).children(text)
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let preview = button("preview", t!("settings.preview"))
            .small()
            .icon(icon("bell"))
            .on_click(move |_, _, cx| preview(&state, cx));
        let autostart = self.state.read(cx).settings.autostart;
        Page::new(t!("settings.title"))
            .description(t!("settings.description"))
            .child(self.appearance(cx))
            .child(self.updates(cx))
            .child(
                Group::new(t!("settings.groups.startup"))
                    .icon("monitor-cog")
                    .flush()
                    .children(STARTUP.map(|toggle| self.toggle(toggle, toggle.0 == "startMinimized" && !autostart, cx))),
            )
            .child(
                Group::new(t!("settings.groups.notifications"))
                    .description(t!("settings.notificationsDescription"))
                    .icon("bell")
                    .flush()
                    .actions(preview)
                    .child(self.corner(cx))
                    .children(NOTIFICATIONS.map(|toggle| self.toggle(toggle, false, cx))),
            )
    }
}

/// A sample notification, about the connected controller if there is one.
fn preview(state: &Entity<AppState>, cx: &App) {
    let app = &state.read(cx).app;
    let controller = app.controller();
    let mut payload = FlyoutPayload::new(FlyoutKind::Connected, &controller);
    if !controller.connected {
        payload.model = Some(Model::DualSenseEdge);
    }
    payload.battery_percent.get_or_insert(80);
    app.send(Event::Flyout(payload));
}

/// The updater reports short codes.
pub fn update_error(code: &str) -> SharedString {
    i18n::lookup(&format!("updates.errors.{code}")).unwrap_or_else(|| t!("updates.errors.unknown")).into()
}

/// "2026-12-31 19:05" from milliseconds since the epoch.
fn local_time(milliseconds: u64) -> Option<String> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // FILETIME counts 100 ns from 1601.
    let ticks = milliseconds.checked_mul(10_000)?.checked_add(116_444_736_000_000_000)?;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let ok = unsafe {
        FileTimeToSystemTime(&file, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
    };
    ok.then(|| {
        format!("{}-{:02}-{:02} {:02}:{:02}", local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute)
    })
}

/// What changed in this application: since the previous version after an
/// upgrade, else every version on record. `on_close` runs however it is closed.
pub fn show_notes(upgrade: Option<Upgrade>, window: &mut Window, cx: &mut App, on_close: impl Fn(&mut App) + 'static) {
    let title = if upgrade.is_some() { t!("updates.notes.desktop") } else { t!("updates.notes.history") };
    // Only plain text also names the dialog for a screen reader.
    let title = SharedString::from(title);
    let description = upgrade.as_ref().map(|upgrade| match &upgrade.from {
        Some(from) => t!("updates.notes.upgraded", from = from, to = upgrade.to),
        None => t!("updates.notes.current", to = upgrade.to),
    });
    let releases = release_notes::desktop(
        upgrade.as_ref().and_then(|upgrade| upgrade.from.as_deref()),
        upgrade.as_ref().map(|upgrade| upgrade.to.as_str()),
    );
    let file = release_notes::notes_language(i18n::language());
    let full = SharedString::from(format!("https://github.com/lings03/DS5-Desktop/blob/master/docs/updates/{file}.md"));
    let on_close = Rc::new(on_close);
    window.open_dialog(cx, move |dialog, _, cx| {
        let p = cx.palette();
        let (closed, done) = (on_close.clone(), on_close.clone());
        dialog
            .title(title.clone())
            .w(px(560.))
            .on_close(move |_, _, cx| closed(cx))
            .child(
                v_flex()
                    .gap_4()
                    .children(description.clone().map(|text| div().text_color(p.text_secondary).child(text)))
                    .child(release_list(&releases, cx)),
            )
            .footer(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(external_link("full-history", t!("updates.notes.full"), full.clone(), cx))
                    .child(primary_button("notes-done", t!("updates.notes.done")).on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        done(cx);
                    })),
            )
    });
}

/// Versions with their changes, newest first.
pub fn release_list(releases: &[Release], cx: &App) -> AnyElement {
    let p = cx.palette();
    // The texts line up behind the longest label.
    let labels = releases.iter().flat_map(|release| &release.changes).map(|change| change.label.chars().count());
    let label_width = px(14. + 7. * labels.max().unwrap_or(0).max(4) as f32);
    v_flex()
        .gap_4()
        .children(releases.iter().enumerate().map(|(index, release)| {
            let version = release.version.trim_start_matches('v');
            v_flex()
                .gap_2()
                .when(index > 0, |section| section.pt_4().border_t_1().border_color(p.border))
                .child(
                    div()
                        .pb_1()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("v{version}")),
                )
                .children(release.changes.iter().map(|change| {
                    h_flex()
                        .items_start()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .w(label_width)
                                .pt(px(1.))
                                .child(tag(Tone::Neutral, change.label.clone(), cx)),
                        )
                        .child(div().flex_1().min_w_0().child(change.text.clone()))
                }))
        }))
        .into_any_element()
}
