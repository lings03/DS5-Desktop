//! The lights of the controller. While the light bar shows the battery, the
//! settings of a fixed colour have no effect.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{div, px, rgb, App, IntoElement, ParentElement as _, SharedString, Styled as _};
use rust_i18n::t;

use super::color::ColorField;
use super::form::Form;
use crate::model::config::{Config, ConfigField, LIGHTBAR_COLOR_DEFAULT};
use crate::ui::kit::*;
use crate::ui::theme::*;

/// The colours of the firmware's battery display, with the charge they stand for.
const BATTERY_COLORS: [(&str, u32, &str); 4] = [
    ("red", 0xEF4444, "0–20%"),
    ("yellow", 0xFACC15, "21–50%"),
    ("blue", 0x3B82F6, "51–80%"),
    ("green", 0x22C55E, "81–100%"),
];
/// Which of the five player lights are lit, from empty to full.
const PLAYER_LIGHTS: [u8; 5] = [0x04, 0x0A, 0x0E, 0x1B, 0x1F];

fn shows_battery(config: &Config) -> bool {
    config.lightbar_battery == Some(true)
}

pub fn group(form: Form) -> Group {
    let draft = &form.draft;
    let battery = match draft.lightbar_battery {
        None => form.unsupported(ConfigField::LightbarBattery, t!("dongle.lightbarBattery.unsupported")),
        Some(on) => form
            .toggle(ConfigField::LightbarBattery, on, |config, value| config.lightbar_battery = Some(value))
            .children(on.then(|| battery_guide(form.cx))),
    };
    let fixed = form.only_if(!shows_battery(draft));
    let color = ColorField::new(
        ConfigField::LightbarColor.label(),
        draft.lightbar_color,
        LIGHTBAR_COLOR_DEFAULT,
        fixed.disabled,
        form.set(|config, value| config.lightbar_color = value),
    );
    Group::new(t!("dongle.groups.lights"))
        .icon("palette")
        .flush()
        .child(battery)
        .child(fixed.row(ConfigField::LightbarColor).control(color))
        .child(fixed.toggle(ConfigField::ResetLightOnExit, draft.reset_light_on_exit, |c, v| c.reset_light_on_exit = v))
        .child(fixed.toggle(ConfigField::LockLight, draft.lock_light, |c, v| c.lock_light = v))
        .child(
            form.toggle(ConfigField::PlayerLightBattery, draft.player_light_battery, |c, v| c.player_light_battery = v)
                .details(player_light_guide(form.cx)),
        )
}

fn battery_guide(cx: &App) -> impl IntoElement {
    let entry = |(name, color, range): (&str, u32, &str)| {
        h_flex()
            .items_center()
            .gap_2()
            .child(div().w(px(20.)).h(px(8.)).rounded(px(4.)).bg(rgb(color)))
            .child(SharedString::from(format!("{} {range}", t!(format!("dongle.lightbarBattery.{name}")))))
    };
    h_flex()
        .flex_wrap()
        .gap_x_5()
        .gap_y_2()
        .text_size(TEXT_SM)
        .text_color(cx.palette().text_secondary)
        .children(BATTERY_COLORS.map(entry))
}

fn player_light_guide(cx: &App) -> impl IntoElement {
    let p = cx.palette();
    let light = move |lit: bool| {
        let (fill, border) = if lit { (p.accent, p.accent) } else { (p.bg_subtle, p.border_strong) };
        div().size(px(9.)).rounded_full().border_1().border_color(border).bg(fill)
    };
    let entry = |(index, lights): (usize, u8)| {
        v_flex()
            .items_center()
            .gap(px(6.))
            .child(h_flex().gap(px(5.)).children((0..5).map(|bit| light(lights >> bit & 1 == 1))))
            .child(player_light_range(index))
    };
    h_flex().flex_wrap().gap_x_6().gap_y_4().children(PLAYER_LIGHTS.into_iter().enumerate().map(entry))
}

fn player_light_range(index: usize) -> SharedString {
    let from = if index == 0 { 0 } else { index * 20 + 1 };
    format!("{from}–{}%", (index + 1) * 20).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_battery_display_takes_the_fixed_colour_away() {
        let config = Config::default();
        assert!(shows_battery(&config));
        assert!(!shows_battery(&Config { lightbar_battery: Some(false), ..config }));
        // Restoring defaults on older firmware does not turn it on.
        let legacy = Config { lightbar_battery: None, lock_light: true, ..config };
        assert!(!shows_battery(&legacy) && !shows_battery(&legacy.defaults()));
        assert_eq!(legacy.defaults().lightbar_battery, None);
    }

    #[test]
    fn each_player_light_stands_for_a_fifth() {
        let ranges: Vec<_> = (0..PLAYER_LIGHTS.len()).map(player_light_range).collect();
        assert_eq!(ranges, ["0–20%", "21–40%", "41–60%", "61–80%", "81–100%"]);
        assert_eq!(PLAYER_LIGHTS.map(u8::count_ones), [1, 2, 3, 4, 5]);
    }
}
