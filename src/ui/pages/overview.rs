//! The start page: the connected controller, or how to connect one.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use rust_i18n::t;

use super::shared::*;
use crate::model::device::{supports_runtime_profiles, ControllerIdentity};
use crate::profiles::engine::FirmwareSupport;
use crate::shell::Model;
use crate::ui::artwork::artwork;
use crate::ui::kit::*;
use crate::ui::state::{AppState, Busy, Phase, Route};
use crate::ui::theme::*;

pub struct OverviewPage {
    state: Entity<AppState>,
}

impl OverviewPage {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        follow(&state, cx);
        Self { state }
    }
}

impl Render for OverviewPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = &self.state.read(cx).session;
        let content: Vec<AnyElement> = match session.identity() {
            Some(identity) if session.connected() => connected(&self.state, identity, cx),
            _ if matches!(session.phase, Phase::Loading | Phase::Reconnecting) => {
                vec![waiting(session.phase == Phase::Reconnecting, cx).into_any_element()]
            }
            _ => guide(cx),
        };
        let column = v_flex().w_full().max_w(CONTENT_WIDTH).mx_auto().px_8().pt_2().pb_6().gap_6();
        div()
            .id("overview")
            .size_full()
            .overflow_y_scroll()
            .child(column.children(usb_warning(&self.state, cx)).children(content))
    }
}

fn heading(text: impl Into<SharedString>) -> Div {
    div().font_family(FONT_DISPLAY).text_size(TEXT_2XL).line_height(px(32.)).font_weight(FontWeight::SEMIBOLD).child(text.into())
}

fn eyebrow(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(TEXT_SM)
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.palette().text_secondary)
        .child(text.into())
}

fn waiting(reconnecting: bool, cx: &App) -> impl IntoElement {
    let (title, hint) = if reconnecting {
        (t!("status.reconnecting"), t!("overview.reconnectingHint"))
    } else {
        (t!("status.connecting"), t!("overview.connectingHint"))
    };
    h_flex().items_center().gap_4().py_10().child(Spinner::new().large()).child(
        v_flex()
            .child(div().text_size(TEXT_XL).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_color(cx.palette().text_secondary).child(hint)),
    )
}

fn connected(state: &Entity<AppState>, identity: ControllerIdentity, cx: &App) -> Vec<AnyElement> {
    let p = cx.palette();
    let app = state.read(cx);
    let session = &app.session;
    let status = session.status.as_ref();
    let battery = status.and_then(|status| status.battery.as_ref());
    let rssi = status.and_then(|status| status.rssi);
    let profiles = supports_runtime_profiles(status);
    let engine = &app.engine;
    // The profile the PC's view of the controller comes from, when one emulates.
    let emulating_for = engine.identity_profile_name.clone().filter(|_| identity.emulated && engine.desired.identity.is_some());

    let charge = match battery {
        None => t!("battery.unknown"),
        Some(b) if b.error => t!("battery.error"),
        Some(b) if b.full => t!("battery.full"),
        Some(b) if b.charging => t!("battery.charging"),
        Some(b) if b.percent <= 10 => t!("battery.critical"),
        Some(b) if b.percent <= 20 => t!("battery.low"),
        Some(_) => t!("battery.onBattery"),
    };
    let attention = battery_text_color(battery, &p);
    let percent = battery.filter(|b| !b.error).map(|b| b.percent);
    let level = h_flex()
        .items_center()
        .gap_4()
        .when_some(attention, |row, color| row.text_color(color))
        .child(battery_glyph(battery, cx))
        .child(
            v_flex()
                .child(
                    h_flex()
                        .items_baseline()
                        .font_family(FONT_DISPLAY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(TEXT_HERO)
                        .line_height(px(54.))
                        .child(percent.map_or_else(|| "—".into(), |percent| percent.to_string()))
                        .when(percent.is_some(), |row| {
                            row.child(div().ml(px(2.)).text_size(px(26.)).opacity(0.7).child("%"))
                        }),
                )
                .child(div().when(attention.is_none(), |text| text.text_color(p.text_secondary)).child(charge)),
        );

    let chip = |active: bool| {
        h_flex()
            .items_center()
            .gap(px(6.))
            .h(px(26.))
            .px(px(10.))
            .rounded_full()
            .border_1()
            .border_color(p.border)
            .bg(if active { p.accent_soft } else { p.bg_subtle })
            .text_size(TEXT_SM)
            .text_color(if active { p.accent_text } else { p.text })
    };
    let mut chips = vec![chip(false).child(signal_bars(rssi, cx)).child(signal_text(rssi))];
    if let Some(plug) = status.and_then(|status| status.plug) {
        if plug.dock {
            chips.push(chip(false).child(icon_sized("plug-zap", 14.)).child(t!("chips.docked")));
        } else if plug.usb_power {
            chips.push(chip(false).child(icon_sized("battery-charging", 14.)).child(t!("chips.usbPower")));
        }
        if plug.headphones {
            chips.push(chip(false).child(icon_sized("headphones", 14.)).child(t!("chips.headphones")));
        }
    }
    if let Some(audio) = status.and_then(|status| status.audio) {
        if audio.mic_active {
            chips.push(chip(true).child(icon_sized("mic", 14.)).child(t!("chips.micActive")));
        }
        if audio.speaker_active {
            chips.push(chip(true).child(icon_sized("speaker", 14.)).child(t!("chips.speakerActive")));
        }
    }

    let presented = identity.emulated.then(|| match emulating_for {
        Some(name) => t!("overview.presentedFor", model = identity.presented.name(), name = name),
        None => t!("identity.presentedAs", model = identity.presented.name()),
    });
    let hero = card(cx).flex().items_center().gap_8().p_6().child(div().w(px(340.)).flex_none().child(artwork(identity.real, cx))).child(
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_5()
            .child(
                v_flex()
                    .gap_1()
                    .child(eyebrow(t!("overview.connectedController"), cx))
                    .child(heading(app.controller_name().unwrap_or_else(|| identity.real.name().into())))
                    .children(presented.map(|text| {
                        div().text_size(TEXT_SM).font_weight(FontWeight::MEDIUM).text_color(p.accent_text).child(text)
                    })),
            )
            .child(level)
            .child(h_flex().flex_wrap().gap_2().children(chips)),
    );

    let mut content = vec![hero.into_any_element()];
    if profiles == Some(false) {
        let state = state.clone();
        content.push(
            Notice::new(Tone::Info)
                .title(t!("overview.oldFirmwareTitle"))
                .child(t!("overview.oldFirmwareBody"))
                .action(
                    button("update-firmware", t!("updates.firmware.title"))
                        .small()
                        .on_click(move |_, _, cx| state.update(cx, |state, cx| state.navigate(Route::Firmware, cx))),
                )
                .into_any_element(),
        );
    }
    content.extend(pending_reconnect(state, cx).map(|notice| notice.into_any_element()));

    let unknown = || t!("common.unknown").into_owned();
    let signal = h_flex()
        .items_center()
        .gap_2()
        .child(signal_bars(rssi, cx))
        .child(signal_text(rssi))
        .children(rssi.map(|rssi| div().text_color(p.text_tertiary).child(format!("{rssi} dBm"))));
    let firmware = session.info.as_ref().map(|info| info.firmware_version.clone()).filter(|v| !v.is_empty());
    let support = match profiles {
        None => t!("common.unknown"),
        Some(true) => t!("overview.profileSupported"),
        Some(false) => t!("overview.profileUnsupported"),
    };
    let presented = h_flex()
        .items_center()
        .gap_2()
        .child(identity.presented.name())
        .when(identity.emulated, |row| row.child(tag(Tone::Info, t!("identity.emulatedShort"), cx)));
    content.push(
        h_flex()
            .items_stretch()
            .gap_4()
            .child(info_card(
                t!("overview.connection"),
                vec![
                    (t!("signal.label").into(), signal.into_any_element()),
                    (
                        t!("overview.firmware").into(),
                        div().font_family(FONT_MONO).child(firmware.unwrap_or_else(unknown)).into_any_element(),
                    ),
                    (t!("overview.profileSupport").into(), support.into_any_element()),
                ],
                cx,
            ))
            .child(info_card(
                t!("overview.identity"),
                vec![
                    (t!("overview.realModel").into(), identity.real.name().into_any_element()),
                    (t!("overview.presentedModel").into(), presented.into_any_element()),
                    (t!("overview.gameProfile").into(), active_profile(state, cx)),
                ],
                cx,
            ))
            .into_any_element(),
    );

    let reconnect = {
        let state = state.clone();
        button("reconnect", t!("usb.reconnect"))
            .loading(session.busy == Some(Busy::Reconnecting))
            .disabled(!session.idle())
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.reconnect_usb(cx)))
    };
    let open_profiles = {
        let state = state.clone();
        Button::new("open-profiles")
            .ghost()
            .label(t!("common.open"))
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.navigate(Route::Profiles, cx)))
    };
    content.push(
        h_flex()
            .items_stretch()
            .gap_4()
            .child(quick_action("rotate-cw", t!("usb.reconnect"), t!("usb.reconnectDescription"), reconnect, cx))
            .child(quick_action("layers", t!("overview.profilesTitle"), t!("overview.profilesDescription"), open_profiles, cx))
            .into_any_element(),
    );
    content
}

/// The identity profile first: it changes what the PC sees. Else the one the
/// mapping comes from.
fn active_profile(state: &Entity<AppState>, cx: &App) -> AnyElement {
    let engine = &state.read(cx).engine;
    if engine.firmware == FirmwareSupport::Unsupported {
        return t!("overview.gameProfileUnsupported").into_any_element();
    }
    if engine.paused {
        return t!("overview.gameProfilePaused").into_any_element();
    }
    let identity = engine.identity_profile_id.clone();
    let Some(id) = identity.clone().or_else(|| engine.mapping_profile_id.clone()).filter(|_| engine.enabled) else {
        return t!("overview.gameProfileNone").into_any_element();
    };
    let name = if identity.is_some() { &engine.identity_profile_name } else { &engine.mapping_profile_name };
    let name = name.clone().unwrap_or_else(|| id.clone());
    let label = if identity.is_none() {
        t!("overview.gameProfileButtons", name = name).into_owned()
    } else if engine.identity_lingering {
        t!("overview.gameProfileLingering", name = name).into_owned()
    } else {
        name
    };
    let state = state.clone();
    div()
        .id("active-profile")
        .truncate()
        .cursor_pointer()
        .text_color(cx.palette().accent_text)
        .hover(|style| style.underline())
        .on_click(move |_, _, cx| state.update(cx, |state, cx| state.open_profile(&id, cx)))
        .child(label)
        .into_any_element()
}

fn info_card(title: impl Into<SharedString>, rows: Vec<(SharedString, AnyElement)>, cx: &App) -> impl IntoElement {
    let p = cx.palette();
    card(cx)
        .flex_1()
        .min_w_0()
        .py_4()
        .px_5()
        .child(div().mb_2().font_weight(FontWeight::SEMIBOLD).child(title.into()))
        .children(rows.into_iter().enumerate().map(|(index, (label, value))| {
            h_flex()
                .justify_between()
                .gap_4()
                .py_2()
                .text_size(TEXT_SM)
                .when(index > 0, |row| row.border_t_1().border_color(p.border))
                .child(div().flex_none().text_color(p.text_secondary).child(label))
                .child(div().min_w_0().text_right().child(value))
        }))
}

fn quick_action(
    icon_name: &str,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    action: impl IntoElement,
    cx: &App,
) -> impl IntoElement {
    let p = cx.palette();
    card(cx)
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap_4()
        .py_4()
        .px_5()
        .child(
            h_flex()
                .flex_none()
                .size(px(36.))
                .items_center()
                .justify_center()
                .rounded(RADIUS_MD)
                .bg(p.bg_inset)
                .child(icon_sized(icon_name, 18.).text_color(p.text_secondary)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
                .child(div().text_size(TEXT_SM).text_color(p.text_secondary).child(description.into())),
        )
        .child(action)
}

/// What to do when there is no controller.
fn guide(cx: &App) -> Vec<AnyElement> {
    let p = cx.palette();
    let hero = card(cx)
        .flex()
        .items_center()
        .gap_8()
        .p_6()
        .child(div().w(px(280.)).flex_none().opacity(0.5).child(artwork(Model::DualSense, cx)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_3()
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(div().size(px(8.)).rounded_full().bg(p.text_tertiary))
                        .child(eyebrow(t!("status.waiting"), cx)),
                )
                .child(heading(t!("connect.title")))
                .child(div().text_color(p.text_secondary).child(t!("connect.lead"))),
        );

    let step = |number: usize, title: SharedString, lines: Vec<AnyElement>| {
        h_flex()
            .items_start()
            .gap_3()
            .child(
                h_flex()
                    .flex_none()
                    .size(px(24.))
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(p.accent_soft)
                    .text_size(TEXT_SM)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.accent_text)
                    .child(number.to_string()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .children(lines.into_iter().map(|line| {
                        div().text_size(TEXT_SM).text_color(p.text_secondary).child(line)
                    })),
            )
    };
    let steps = card(cx).flex_1().min_w_0().p_5().child(
        v_flex()
            .gap_4()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(t!("connect.stepsTitle")))
            .child(step(1, t!("connect.step1Title").into(), vec![t!("connect.step1").into_any_element()]))
            .child(step(2, t!("connect.step2Title").into(), vec![t!("connect.step2").into_any_element()]))
            .child(step(
                3,
                t!("connect.step3Title").into(),
                vec![with_keys(&t!("connect.step3"), cx), with_keys(&t!("connect.slotPairing"), cx)],
            )),
    );
    let gestures = card(cx)
        .flex_1()
        .min_w_0()
        .p_5()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(t!("connect.gesturesTitle")))
        .child(div().mt_1().mb_2().text_size(TEXT_SM).text_color(p.text_secondary).child(t!("connect.gesturesLead")))
        .children(["click", "double", "triple", "long"].into_iter().enumerate().map(|(index, gesture)| {
            h_flex()
                .items_start()
                .gap_3()
                .py_2()
                .text_size(TEXT_SM)
                .when(index > 0, |row| row.border_t_1().border_color(p.border))
                .child(
                    div()
                        .w(px(96.))
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM)
                        .child(t!(format!("connect.gesture.{gesture}"))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(p.text_secondary)
                        .child(t!(format!("connect.gesture.{gesture}Effect"))),
                )
        }));
    vec![hero.into_any_element(), h_flex().items_start().gap_4().child(steps).child(gestures).into_any_element()]
}

/// Text whose `<key>…</key>` parts are drawn as key caps.
pub fn with_keys(text: &str, cx: &App) -> AnyElement {
    let p = cx.palette();
    let mut row = h_flex().flex_wrap().items_center();
    for (index, part) in text.split("<key>").enumerate() {
        let (key, rest) = if index == 0 { (None, part) } else { part.split_once("</key>").map_or((None, part), |(k, r)| (Some(k), r)) };
        row = row.children(key.map(|key| {
            div()
                .mx_1()
                .px(px(6.))
                .rounded(px(4.))
                .border_1()
                .border_color(p.border_control_bottom)
                .bg(p.bg_card)
                .text_size(TEXT_XS)
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text)
                .child(key.to_owned())
        }));
        // Words wrap one by one, so the key caps flow with the text.
        row = row.children(wrap_units(rest).into_iter().map(|unit| div().child(unit)));
    }
    row.into_any_element()
}

/// Splits after spaces, and between Han characters and kana, where a line may
/// break.
fn wrap_units(text: &str) -> Vec<String> {
    let mut units = vec![String::new()];
    for character in text.chars() {
        let closing = matches!(character, '，' | '。' | '、' | '；' | '：' | '）' | '」' | '”' | 'ー' | 'っ' | 'ゃ' | 'ゅ' | 'ょ');
        if character >= '\u{2E80}' && !closing && units.last().is_some_and(|unit| !unit.is_empty()) {
            units.push(String::new());
        }
        if let Some(unit) = units.last_mut() {
            // A lone space would collapse at the end of its element.
            unit.push(if character == ' ' { '\u{a0}' } else { character });
        }
        if character == ' ' {
            units.push(String::new());
        }
    }
    units.retain(|unit| !unit.is_empty());
    units
}

#[cfg(test)]
mod tests {
    use super::wrap_units;

    #[test]
    fn lines_break_at_spaces_and_between_han_characters() {
        assert_eq!(wrap_units("Hold both "), ["Hold\u{a0}", "both\u{a0}"]);
        assert_eq!(wrap_units("按住 PS，再"), ["按", "住\u{a0}", "PS，", "再"]);
    }
}
