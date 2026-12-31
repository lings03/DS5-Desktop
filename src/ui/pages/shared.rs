//! Parts several pages use.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, relative, AnyElement, App, Context, Entity, FontWeight, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Subscription, Window,
};
use rust_i18n::t;

use crate::device::protocol::BatteryStatus;
use crate::i18n::plural;
use crate::model::device::{battery_tone, signal_quality, BatteryTone};
use crate::model::profiles::{overriding_profile, MappingPart};
use crate::settings::write_json;
use crate::ui::kit::*;
use crate::ui::state::{AppState, Busy, Phase, Route};
use crate::ui::theme::*;

pub fn battery_color(battery: Option<&BatteryStatus>, p: &Palette) -> gpui_kit::Hsla {
    match battery_tone(battery) {
        BatteryTone::Normal | BatteryTone::Charging | BatteryTone::Full => p.success,
        BatteryTone::Low => p.warning_fill,
        BatteryTone::Critical => p.danger,
        BatteryTone::Unknown => p.text_tertiary,
    }
}

/// Text beside a battery turns coloured only when the level needs attention.
pub fn battery_text_color(battery: Option<&BatteryStatus>, p: &Palette) -> Option<gpui_kit::Hsla> {
    match battery_tone(battery) {
        BatteryTone::Low => Some(p.warning),
        BatteryTone::Critical => Some(p.danger),
        _ => None,
    }
}

fn battery_fraction(battery: Option<&BatteryStatus>) -> f32 {
    battery.filter(|b| !b.error).map_or(0., |b| f32::from(b.percent) / 100.)
}

pub fn battery_bar(battery: Option<&BatteryStatus>, cx: &App) -> impl IntoElement {
    let p = cx.palette();
    div().flex_1().h(px(6.)).rounded_full().bg(p.bg_inset).border_1().border_color(p.border).child(
        div().h_full().rounded_full().bg(battery_color(battery, &p)).w(relative(battery_fraction(battery))),
    )
}

pub fn battery_glyph(battery: Option<&BatteryStatus>, cx: &App) -> impl IntoElement {
    let p = cx.palette();
    let charging = battery.is_some_and(|b| b.charging);
    h_flex()
        .flex_none()
        .items_center()
        .gap(px(1.))
        .child(
            h_flex()
                .relative()
                .w(px(44.))
                .h(px(22.))
                .p(px(2.))
                .rounded(px(6.))
                .border_2()
                .border_color(p.text_secondary)
                .child(
                    div()
                        .h_full()
                        .rounded(px(3.))
                        .bg(battery_color(battery, &p))
                        .w(relative(battery_fraction(battery).max(0.04))),
                )
                .when(charging, |body| {
                    body.child(
                        h_flex()
                            .absolute()
                            .inset_0()
                            .items_center()
                            .justify_center()
                            .child(icon_sized("zap", 14.).text_color(p.text)),
                    )
                }),
        )
        .child(div().w(px(3.)).h(px(8.)).rounded_r(px(1.)).bg(p.text_secondary))
}

/// Four ascending bars, like the Windows network icon.
pub fn signal_bars(rssi: Option<i8>, cx: &App) -> impl IntoElement {
    let p = cx.palette();
    let bars = signal_quality(rssi).map_or(0, |quality| quality.bars);
    h_flex().items_end().gap(px(1.5)).size(px(14.)).children((1..=4u8).map(|bar| {
        div()
            .flex_1()
            .h(relative(f32::from(bar) * 0.25))
            .rounded(px(1.))
            .bg(if bar <= bars { p.text_secondary } else { p.border_strong })
    }))
}

pub fn signal_text(rssi: Option<i8>) -> SharedString {
    signal_quality(rssi).map_or_else(|| t!("signal.unknown"), |quality| t!(quality.label())).into()
}

/// The states around an editor page: nothing to edit yet, loading, and a dongle
/// that went away while edits were pending. They stay; the editor is read-only
/// until it is back.
pub enum Gate {
    /// Show this instead of the editor.
    Blocked(AnyElement),
    /// Show the editor, below this notice.
    Open(Option<AnyElement>),
}

pub fn device_gate(state: &Entity<AppState>, has_draft: bool, dirty: usize, cx: &App) -> Gate {
    let app = state.read(cx);
    let session = &app.session;
    let waiting = matches!(session.phase, Phase::Loading | Phase::Reconnecting);
    let reconnecting = session.phase == Phase::Reconnecting;
    if has_draft {
        let notice = (!session.connected()).then(|| {
            let title = if waiting { t!("status.reconnecting") } else { t!("gate.disconnectedTitle") };
            let text = if dirty > 0 { plural("gate.keptEdits", dirty).into() } else { t!("gate.readOnly") };
            Notice::new(if waiting { Tone::Info } else { Tone::Warning }).title(title).child(text).into_any_element()
        });
        return Gate::Open(notice);
    }
    if waiting {
        let text = if reconnecting { t!("status.reconnecting") } else { t!("status.reading") };
        return Gate::Blocked(
            h_flex()
                .py_10()
                .gap_3()
                .items_center()
                .justify_center()
                .text_color(cx.palette().text_secondary)
                .child(Spinner::new())
                .child(text)
                .into_any_element(),
        );
    }
    if let Some(error) = session.load_error.clone().filter(|_| session.connected()) {
        let state = state.clone();
        let retry = button("retry", t!("common.retry"))
            .small()
            .loading(session.busy == Some(Busy::Reloading))
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.reload(cx)));
        return Gate::Blocked(
            Notice::new(Tone::Danger).title(t!("errors.readFailed")).child(error).action(retry).into_any_element(),
        );
    }
    let state = state.clone();
    Gate::Blocked(
        empty("unplug", t!("gate.noControllerTitle"), t!("gate.noControllerBody"), cx)
            .child(
                button("how-to-connect", t!("gate.howToConnect"))
                    .icon(icon("arrow-right"))
                    .on_click(move |_, _, cx| state.update(cx, |state, cx| state.navigate(Route::Overview, cx))),
            )
            .into_any_element(),
    )
}

/// Appears at the bottom of a page once there is something to apply.
pub struct UnsavedBar {
    pub count: usize,
    pub saving: bool,
    /// Why it cannot be saved right now; disables the button.
    pub blocked: Option<SharedString>,
    /// In place of "n unsaved changes".
    pub message: Option<SharedString>,
    /// In place of "Apply & save", with its tooltip.
    pub save: Option<(SharedString, SharedString)>,
}

impl UnsavedBar {
    pub fn new(count: usize, saving: bool) -> Self {
        Self { count, saving, blocked: None, message: None, save: None }
    }

    /// `None` while there is nothing to save.
    pub fn render(
        self,
        on_save: impl Fn(&mut Window, &mut App) + 'static,
        on_discard: impl Fn(&mut Window, &mut App) + 'static,
        cx: &App,
    ) -> Option<impl IntoElement> {
        if self.count == 0 {
            return None;
        }
        let (label, hint) =
            self.save.unwrap_or_else(|| (t!("staged.save").into(), t!("staged.saveHint").into()));
        let blocked = self.blocked.is_some();
        let on_save: Save = Rc::new(on_save);
        let shortcut = SaveKey((!blocked && !self.saving).then(|| on_save.clone()));
        let buttons = h_flex()
            .flex_none()
            .gap_2()
            .child(shortcut)
            .child(
                Button::new("discard")
                    .ghost()
                    .icon(icon("undo-2"))
                    .label(t!("staged.discard"))
                    .disabled(self.saving)
                    .on_click(move |_, window, cx| on_discard(window, cx)),
            )
            .child(
                primary_button("save", label)
                    .tooltip(self.blocked.clone().unwrap_or(hint))
                    .loading(self.saving)
                    .disabled(blocked)
                    .on_click(move |_, window, cx| on_save(window, cx)),
            );
        let text = self.message.unwrap_or_else(|| plural("staged.unsavedCount", self.count).into());
        let dot = div().size(px(7.)).flex_none().rounded_full().bg(cx.palette().accent).into_any_element();
        Some(action_bar(dot, text, self.blocked, buttons, cx))
    }
}

type Save = Rc<dyn Fn(&mut Window, &mut App)>;

/// Ctrl+S, for as long as this is on screen. `None` while it cannot be saved.
#[derive(IntoElement)]
struct SaveKey(Option<Save>);

struct SaveKeyState {
    save: Option<Save>,
    _keys: Subscription,
}

impl RenderOnce for SaveKey {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state("save-key", cx, |_, cx| SaveKeyState {
            save: None,
            _keys: cx.observe_keystrokes(|this: &mut SaveKeyState, event, window, cx| {
                let keys = &event.keystroke;
                let pressed = keys.key == "s" && keys.modifiers.control && !keys.modifiers.alt && !keys.modifiers.shift;
                if let Some(save) = this.save.clone().filter(|_| pressed && !window.has_active_dialog(cx)) {
                    save(window, cx);
                }
            }),
        });
        state.update(cx, |state, _| state.save = self.0);
        div()
    }
}

/// After saving something that only takes effect once the dongle re-enumerates.
pub fn reconnect_bar(
    fields: SharedString,
    busy: bool,
    on_reconnect: impl Fn(&mut Window, &mut App) + 'static,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let buttons = h_flex()
        .flex_none()
        .gap_2()
        .child(
            Button::new("later")
                .ghost()
                .label(t!("usb.later"))
                .disabled(busy)
                .on_click(move |_, window, cx| on_dismiss(window, cx)),
        )
        .child(
            primary_button("reconnect-now", t!("usb.reconnectNow"))
                .loading(busy)
                .on_click(move |_, window, cx| on_reconnect(window, cx)),
        );
    let sign = icon_sized("rotate-cw", 16.).text_color(cx.palette().accent_text).into_any_element();
    action_bar(sign, t!("usb.savedNeedsReconnect").into(), Some(t!("usb.fieldsWaiting", fields = fields).into()), buttons, cx)
}

fn action_bar(
    leading: AnyElement,
    text: SharedString,
    sub: Option<SharedString>,
    buttons: impl IntoElement,
    cx: &App,
) -> impl IntoElement {
    let p = cx.palette();
    h_flex()
        .items_center()
        .gap_4()
        .py_3()
        .px_4()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(p.border_strong)
        .bg(p.bg_overlay)
        .shadow_lg()
        .child(leading)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(text))
                .children(sub.map(|sub| div().text_size(TEXT_SM).text_color(p.text_secondary).child(sub))),
        )
        .child(buttons)
}

/// Saved USB settings that wait for the dongle to re-enumerate.
pub fn pending_reconnect(state: &Entity<AppState>, cx: &App) -> Option<impl IntoElement> {
    let session = &state.read(cx).session;
    let pending = session.pending_usb_fields();
    if pending.is_empty() || !session.connected() {
        return None;
    }
    let names: Vec<_> = pending.iter().map(|field| t!(format!("dongle.{}.label", field.key())).into_owned()).collect();
    let state = state.clone();
    Some(
        Notice::new(Tone::Warning)
            .title(t!("usb.pendingTitle"))
            .child(t!("usb.pendingBody", fields = names.join(&t!("common.listSeparator"))))
            .action(
                button("pending-reconnect", t!("usb.reconnectNow"))
                    .small()
                    .loading(session.busy == Some(Busy::Reconnecting))
                    .disabled(!session.idle())
                    .on_click(move |_, _, cx| state.update(cx, |state, cx| state.reconnect_usb(cx))),
            ),
    )
}

/// Windows ran out of USB resources next to the controller.
pub fn usb_warning(state: &Entity<AppState>, cx: &App) -> Option<impl IntoElement> {
    let warning = state.read(cx).usb_warning.as_ref()?;
    let names: Vec<_> = warning
        .devices
        .iter()
        .map(|device| if device.failed { t!("usbResources.failed", name = device.name).into_owned() } else { device.name.clone() })
        .collect();
    let devices = t!("usbResources.devices", names = names.join(&t!("common.listSeparator")));
    Some(
        Notice::new(Tone::Warning)
            .icon("usb")
            .title(t!("usbResources.title"))
            .child(t!("usbResources.body"))
            .child(div().font_weight(FontWeight::MEDIUM).child(devices)),
    )
}

const DISMISSED_FILE: &str = "dismissed-warnings.json";

/// Warnings the user closed, as the dismissed reason by setting. They stay
/// away, also after a restart, until their condition changes.
#[derive(Debug, Default)]
pub struct Dismissed {
    path: Option<PathBuf>,
    reasons: BTreeMap<String, String>,
}

impl Dismissed {
    pub fn load(dir: Option<&Path>) -> Self {
        let path = dir.map(|dir| dir.join(DISMISSED_FILE));
        let text = path.as_ref().and_then(|path| std::fs::read_to_string(path).ok());
        let reasons = text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        Self { path, reasons }
    }

    pub fn contains(&self, setting: &str, reason: &str) -> bool {
        self.reasons.get(setting).is_some_and(|dismissed| dismissed == reason)
    }

    pub fn insert(&mut self, setting: &str, reason: &str) {
        self.reasons.insert(setting.into(), reason.into());
        self.save();
    }

    /// Forgets a dismissal once its condition is gone or another one took over.
    pub fn follow(&mut self, setting: &str, reason: Option<&str>) {
        if self.reasons.get(setting).is_some_and(|dismissed| Some(dismissed.as_str()) != reason) {
            self.reasons.remove(setting);
            self.save();
        }
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Err(error) = write_json(path, &self.reasons) {
            log::warn!("cannot remember the dismissed warnings: {error}");
        }
    }
}

/// On the pages of the global tables: a profile's own table is what the
/// controller uses right now, so an edit here is not felt in that game.
pub fn profile_override(state: &Entity<AppState>, part: MappingPart, cx: &App) -> Option<impl IntoElement> {
    let (id, name) = overriding_profile(&state.read(cx).engine, part)?;
    let (title, body) = match part {
        MappingPart::Remap => {
            (t!("buttonsPage.overrideTitle", name = name), t!("buttonsPage.overrideBody", name = name))
        }
        MappingPart::Shortcuts => {
            (t!("shortcuts.overrideTitle", name = name), t!("shortcuts.overrideBody", name = name))
        }
    };
    let (state, id) = (state.clone(), id.to_owned());
    let open = button("open-profile", t!("buttonsPage.openProfile"))
        .small()
        .icon(icon("arrow-right"))
        .on_click(move |_, _, cx| state.update(cx, |state, cx| state.open_profile(&id, cx)));
    Some(Notice::new(Tone::Info).icon("layers").title(title).child(body).action(open))
}

/// Re-renders `V` whenever the shared state changes.
pub fn follow<V: 'static>(state: &Entity<AppState>, cx: &mut Context<V>) {
    cx.observe(state, |_, _, cx| cx.notify()).detach();
}
