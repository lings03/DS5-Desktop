//! The controller at a glance, at the bottom of the sidebar.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _,
};
use rust_i18n::t;

use super::shared::{battery_bar, battery_text_color};
use crate::profiles::engine::FirmwareSupport;
use crate::ui::kit::*;
use crate::ui::state::{AppState, Phase, Route};
use crate::ui::theme::*;

pub fn card(state: &Entity<AppState>, cx: &App) -> AnyElement {
    let p = cx.palette();
    let app = state.read(cx);
    let session = &app.session;
    let title = |text: SharedString| div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(text);
    let sub = |text: SharedString| div().text_size(TEXT_XS).line_height(px(16.)).text_color(p.text_secondary).child(text);
    let frame = v_flex().w_full().gap(px(6.)).p_3().rounded(RADIUS_MD).border_1().border_color(p.border).text_size(TEXT_SM);
    let open = {
        let state = state.clone();
        move |frame: gpui_kit::Div, quiet: bool| {
            frame
                .id("status")
                .when(!quiet, |frame| frame.bg(p.bg_card))
                .hover(|style| style.bg(if quiet { p.bg_hover } else { p.bg_subtle }))
                .on_click(move |_, _, cx| state.update(cx, |state, cx| state.navigate(Route::Overview, cx)))
        }
    };

    let absent = session.status.as_ref().and_then(|s| s.link).is_some_and(|link| !link.controller_connected);
    if session.phase == Phase::Idle || (session.phase == Phase::Ready && absent) {
        let dot = div().size(px(8.)).flex_none().rounded_full().bg(p.text_tertiary);
        let row = h_flex().items_center().gap_2().child(dot).child(title(t!("status.waiting").into()));
        return open(frame, true).child(row).child(sub(t!("status.waitingHint").into())).into_any_element();
    }
    let Some(identity) = session.identity().filter(|_| session.phase != Phase::Reconnecting) else {
        let text = if session.phase == Phase::Reconnecting { t!("status.reconnecting") } else { t!("status.connecting") };
        return frame
            .child(h_flex().items_center().gap_2().child(Spinner::new().xsmall()).child(title(text.into())))
            .into_any_element();
    };

    let name = app.controller_name().unwrap_or_else(|| identity.real.name().into());
    let battery = session.status.as_ref().and_then(|status| status.battery.as_ref());
    let percent = battery.filter(|b| !b.error).map_or_else(|| "—".into(), |b| format!("{}%", b.percent));
    let charge = match battery {
        Some(b) if b.full => t!("battery.full"),
        Some(b) if b.charging => t!("battery.charging"),
        Some(b) if b.error => t!("battery.error"),
        Some(_) => t!("battery.onBattery"),
        None => t!("status.connected"),
    };
    let engine = &app.engine;
    let profile = (engine.enabled && !engine.paused && engine.firmware != FirmwareSupport::Unsupported)
        .then(|| engine.identity_profile_name.clone().or_else(|| engine.mapping_profile_name.clone()))
        .flatten();
    open(frame, false)
        .child(
            h_flex()
                .items_center()
                .gap_2()
                .child(title(name).flex_1())
                .when(identity.emulated, |row| row.child(tag(Tone::Info, t!("identity.emulatedShort"), cx))),
        )
        .children(battery.map(|battery| {
            h_flex().items_center().gap_2().child(battery_bar(Some(battery), cx)).child(
                div()
                    .min_w(px(38.))
                    .text_right()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when_some(battery_text_color(Some(battery), &p), |text, color| text.text_color(color))
                    .child(percent),
            )
        }))
        .child(sub(charge.into()))
        .children(profile.map(|name| {
            h_flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_XS)
                .text_color(p.accent_text)
                .child(icon_sized("layers", 12.))
                .child(div().min_w_0().truncate().child(name))
        }))
        .into_any_element()
}
