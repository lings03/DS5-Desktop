//! The colour of the light bar: a swatch that opens a panel, a hex field, and
//! a way back to the default.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, rgb, Anchor, App, AppContext as _, Context, Div, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window,
};
use rust_i18n::t;

use crate::ui::kit::*;
use crate::ui::theme::*;

/// What the RGB light bar shows well.
const PRESETS: [u32; 12] = [
    0xFFD700, 0xFF0000, 0xFF8000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0x8000FF, 0xFF00FF, 0xFF0080, 0xFFFFFF,
    0x000000,
];
const CHANNELS: [(&str, u32); 3] = [("R", 16), ("G", 8), ("B", 0)];

/// Colours are 0xRRGGBB.
#[derive(IntoElement)]
pub struct ColorField {
    label: SharedString,
    value: u32,
    default: u32,
    disabled: bool,
    on_change: OnChange<u32>,
}

/// The text while it is being typed.
struct HexState {
    input: Entity<InputState>,
    value: u32,
    on_change: OnChange<u32>,
    _subscription: Subscription,
}

impl ColorField {
    pub fn new(
        label: impl Into<SharedString>,
        value: u32,
        default: u32,
        disabled: bool,
        on_change: impl Fn(u32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self { label: label.into(), value, default, disabled, on_change: Rc::new(on_change) }
    }

    fn hex_input(&self, window: &mut Window, cx: &mut App) -> Input {
        let value = self.value;
        let on_change = self.on_change.clone();
        let state = window.use_keyed_state("light-bar-hex", cx, |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(hex(value)));
            let subscription = cx.subscribe_in(&input, window, HexState::commit);
            HexState { input, value, on_change, _subscription: subscription }
        });
        state.update(cx, |state, cx| {
            state.on_change = self.on_change.clone();
            if state.value != value {
                state.value = value;
                state.input.update(cx, |input, cx| input.set_value(hex(value), window, cx));
            }
        });
        Input::new(&state.read(cx).input).aria_label(self.label.clone()).disabled(self.disabled)
    }
}

impl HexState {
    /// Anything but a colour goes back to the current one.
    fn commit(&mut self, _: &Entity<InputState>, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
            return;
        }
        let next = parse_hex(&self.input.read(cx).value()).unwrap_or(self.value);
        self.input.update(cx, |input, cx| input.set_value(hex(next), window, cx));
        if next != self.value {
            self.on_change.clone()(next, window, cx);
        }
    }
}

impl RenderOnce for ColorField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let input = self.hex_input(window, cx);
        let Self { label, value, default, disabled, on_change } = self;
        let fill = div().w(px(40.)).h(px(18.)).rounded(px(4.)).border_1().border_color(p.border_strong).bg(rgb(value));
        let swatch = Button::new("light-bar-swatch")
            .outline()
            .px(px(5.))
            .accessibility_label(label)
            .disabled(disabled)
            .child(fill);
        let reset = on_change.clone();
        h_flex()
            .items_center()
            .gap_2()
            // A disabled trigger would still open its panel.
            .map(|row| {
                if disabled {
                    return row.child(swatch.opacity(0.55));
                }
                let panel = move |_: &mut _, _: &mut Window, cx: &mut Context<_>| panel(value, &on_change, cx);
                row.child(Popover::new("light-bar-panel").anchor(Anchor::TopRight).trigger(swatch).content(panel))
            })
            .child(div().w(px(92.)).font_family(FONT_MONO).child(input))
            .child(
                Button::new("light-bar-default")
                    .ghost()
                    .small()
                    .icon(icon("rotate-ccw"))
                    .label(t!("common.default"))
                    .disabled(disabled || value == default)
                    .on_click(move |_, window, cx| reset(default, window, cx)),
            )
    }
}

/// Presets, and a slider for each channel.
fn panel(value: u32, on_change: &OnChange<u32>, cx: &App) -> Div {
    let p = cx.palette();
    let presets = PRESETS.into_iter().map(|preset| {
        let on_change = on_change.clone();
        div()
            .id(ElementId::NamedInteger("light-bar-preset".into(), preset.into()))
            .role(Role::Button)
            .aria_label(hex(preset))
            .aria_selected(preset == value)
            .tab_index(0)
            .size(px(22.))
            .rounded(RADIUS_SM)
            .border_2()
            .border_color(if preset == value { p.accent } else { p.border_strong })
            .bg(rgb(preset))
            .cursor_pointer()
            .hover(|style| style.border_color(p.text_secondary))
            .focus_visible(|style| style.border_color(p.focus))
            .on_click(move |_, window, cx| on_change(preset, window, cx))
    });
    let channels = CHANNELS.into_iter().map(|(name, shift)| {
        let on_change = on_change.clone();
        let current = (value >> shift & 0xFF) as f32;
        let set = move |next: f32, window: &mut Window, cx: &mut App| {
            on_change(value & !(0xFF << shift) | (next as u32) << shift, window, cx);
        };
        h_flex()
            .items_center()
            .gap_3()
            .child(div().w(px(12.)).text_color(p.text_secondary).child(name))
            .child(RangeField::new(name, name, current, 0.0..=255.0, 1., set))
    });
    v_flex().gap_3().child(h_flex().justify_between().children(presets)).child(v_flex().gap_2().children(channels))
}

fn hex(color: u32) -> String {
    format!("#{color:06X}")
}

fn parse_hex(text: &str) -> Option<u32> {
    let digits = text.trim().trim_start_matches('#');
    let valid = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    valid.then(|| u32::from_str_radix(digits, 16).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_colours_are_six_hex_digits() {
        for color in [0, 0xFFD700, 0xFFFFFF, 0x00000A] {
            assert_eq!(parse_hex(&hex(color)), Some(color));
        }
        assert_eq!(parse_hex(" ff8000 "), Some(0xFF8000));
        for text in ["", "#FFF", "#FFD70G", "+FD700", "#FFD70000", "红色红色"] {
            assert_eq!(parse_hex(text), None, "{text}");
        }
    }
}
