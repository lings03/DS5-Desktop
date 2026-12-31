//! Versions, credits and links.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, img, px, App, Context, Entity, FontWeight, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Window,
};
use rust_i18n::t;

use super::shared::follow;
use crate::ui::kit::*;
use crate::ui::state::AppState;
use crate::ui::theme::*;

pub struct AboutPage {
    state: Entity<AppState>,
}

impl AboutPage {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        follow(&state, cx);
        Self { state }
    }
}

impl Render for AboutPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let firmware = match &self.state.read(cx).session.info {
            Some(info) if !info.firmware_version.is_empty() => info.firmware_version.clone().into(),
            Some(_) => t!("common.unknown"),
            None => t!("about.firmwareNotConnected"),
        };
        let version = |label: SharedString, value: SharedString| {
            h_flex()
                .gap_3()
                .text_size(TEXT_SM)
                .child(div().w(px(160.)).flex_none().text_color(p.text_secondary).child(label))
                .child(div().font_family(FONT_MONO).child(value))
        };
        let hero = card(cx).flex().items_start().gap_5().p_5().child(img("ds5/logo.svg").size(px(56.))).child(
            v_flex()
                .gap_1()
                .child(div().text_size(TEXT_XL).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(t!("app.name")))
                .child(div().mb_2().text_color(p.text_secondary).child(t!("about.tagline")))
                .child(version(t!("about.appVersion").into(), env!("CARGO_PKG_VERSION").into()))
                .child(version(t!("about.supportedFirmware").into(), env!("SUPPORTED_FIRMWARE").into()))
                .child(version(t!("about.firmwareVersion").into(), firmware.into())),
        );
        let text = |text: SharedString| div().text_color(p.text_secondary).child(text);
        Page::new(t!("about.title"))
            .description(t!("about.description"))
            .child(hero)
            .child(
                Group::new(t!("about.thisProject"))
                    .icon("git-fork")
                    .child(text(t!("about.thisProjectBody").into()))
                    .child(links(
                        &[
                            ("about.firmware", "https://github.com/lings03/DS5-Dongle", None),
                            ("about.client", "https://github.com/lings03/DS5-Desktop", None),
                        ],
                        cx,
                    )),
            )
            .child(
                Group::new(t!("about.original"))
                    .icon("heart")
                    .child(text(t!("about.originalBody").into()))
                    .child(links(
                        &[
                            ("about.firmware", "https://github.com/awalol/DS5Dongle", None),
                            ("about.client", "https://github.com/awalol/ds5dongle-config-web", None),
                        ],
                        cx,
                    )),
            )
            .child(Group::new(t!("about.acknowledgements")).child(links(
                &[("about.artwork", "https://github.com/daidr/dualsense-tester", Some("about.artworkNote"))],
                cx,
            )))
            .child(Group::new(t!("about.community")).icon("message-circle").child(links(
                &[
                    ("about.discord", "https://discord.gg/hM4ntchGCa", Some("about.discordNote")),
                    ("about.issues", "https://github.com/lings03/DS5-Desktop/issues", Some("about.issuesNote")),
                ],
                cx,
            )))
    }
}

fn links(entries: &[(&'static str, &'static str, Option<&'static str>)], cx: &App) -> impl IntoElement {
    let p = cx.palette();
    v_flex().children(entries.iter().enumerate().map(|(index, &(label, url, note))| {
        h_flex()
            .items_start()
            .gap_4()
            .py_2()
            .when(index > 0, |row| row.border_t_1().border_color(p.border))
            .child(div().w(px(160.)).flex_none().text_color(p.text_secondary).child(t!(label)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().flex().child(external_link(url, url.trim_start_matches("https://"), url, cx)))
                    .children(note.map(|note| div().text_size(TEXT_SM).text_color(p.text_tertiary).child(t!(note)))),
            )
    }))
}
