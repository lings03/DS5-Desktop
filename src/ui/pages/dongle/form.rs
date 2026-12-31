//! The settings by group. A [`Form`] holds what every row needs; the rows get
//! their texts from the name of the field.

use std::ops::RangeInclusive;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, App, Entity, InteractiveElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use rust_i18n::t;

use super::warnings::Warning;
use super::{lights, DonglePage};
use crate::i18n::{lookup, Text};
use crate::model::buttons::{button_name, BUTTON_DISABLE};
use crate::model::config::*;
use crate::model::device::needs_usb_reconnect;
use crate::shell::Model;
use crate::ui::kit::*;
use crate::ui::pages::shared::Dismissed;
use crate::ui::state::{AppState, Route};

#[derive(Clone, Copy)]
pub struct Form<'a> {
    pub state: &'a Entity<AppState>,
    pub page: &'a Entity<DonglePage>,
    pub dismissed: &'a Dismissed,
    pub draft: Config,
    pub changed: &'a [ConfigField],
    pub disabled: bool,
    pub cx: &'a App,
}

impl Form<'_> {
    pub fn groups(self) -> [Group; 8] {
        [
            self.usb(),
            self.audio(),
            self.haptics(),
            lights::group(self),
            self.power(),
            self.keyboard(),
            self.touchpad(),
            self.hardware(),
        ]
    }

    /// The same form, greyed out unless `enabled`: for what depends on another setting.
    pub fn only_if(self, enabled: bool) -> Self {
        Self { disabled: self.disabled || !enabled, ..self }
    }

    /// A handler that changes the draft.
    pub fn set<T: 'static>(
        &self,
        change: impl Fn(&mut Config, T) + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let state = self.state.clone();
        move |value, _, cx| {
            state.update(cx, |state, cx| {
                state.session.config.edit(|config| change(config, value));
                cx.notify();
            })
        }
    }

    pub fn row(&self, field: ConfigField) -> SettingRow {
        let text = |part| lookup(&format!("dongle.{}.{part}", field.key()));
        SettingRow::new(field.key(), field.label())
            .changed(self.changed.contains(&field))
            .disabled(self.disabled)
            .when_some(text("description"), SettingRow::description)
            .when_some(text("details"), SettingRow::details)
            .when(needs_usb_reconnect(field), |row| {
                let hint = SharedString::from(t!("usb.tagHint"));
                let tag = icon_tag(Tone::Neutral, "refresh-cw", t!("usb.tag"), self.cx).id(("usb-tag", field as usize));
                row.tag(tag.tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx)))
            })
    }

    pub fn toggle(
        &self,
        field: ConfigField,
        checked: bool,
        change: impl Fn(&mut Config, bool) + 'static,
    ) -> SettingRow {
        self.row(field).control(switch(field.key(), field.label(), checked, self.disabled, self.set(change)))
    }

    /// For a setting this firmware does not have.
    pub fn unsupported(&self, field: ConfigField, text: Text) -> SettingRow {
        self.row(field).control(tag(Tone::Neutral, text, self.cx))
    }

    fn slider(
        &self,
        field: ConfigField,
        value: u8,
        range: RangeInclusive<u8>,
        change: impl Fn(&mut Config, u8) + 'static,
    ) -> RangeField {
        let range = f32::from(*range.start())..=f32::from(*range.end());
        let change = self.set(move |config, value: f32| change(config, value as u8));
        RangeField::new(field.key(), field.label(), value.into(), range, 1., change).disabled(self.disabled)
    }

    fn menu<T: Clone + PartialEq + 'static>(
        &self,
        field: ConfigField,
        value: T,
        choices: Vec<Choice<T>>,
        change: impl Fn(&mut Config, T) + 'static,
    ) -> SettingRow {
        let control = select(field.key(), Some(&value), choices, "", self.disabled, self.set(change));
        self.row(field).control(control)
    }

    fn segments<T: Clone + PartialEq + 'static>(
        &self,
        field: ConfigField,
        value: T,
        choices: Vec<Choice<T>>,
        change: impl Fn(&mut Config, T) + 'static,
    ) -> SettingRow {
        let control = segmented(field.key(), &value, choices, self.disabled, self.cx, self.set(change));
        self.row(field).stacked().control(div().flex().child(control))
    }

    /// Unless there is nothing to warn about, or the user dismissed it.
    fn warning(&self, warning: Warning, text: Text) -> Option<Notice> {
        let setting = warning.setting();
        let reason = warning.reason(&self.draft).filter(|reason| !self.dismissed.contains(setting, reason))?;
        let page = self.page.clone();
        Some(Notice::new(Tone::Warning).child(text).on_dismiss(setting, move |_, _, cx| {
            page.update(cx, |page, cx| {
                page.dismissed.insert(setting, reason);
                cx.notify();
            })
        }))
    }

    fn usb(&self) -> Group {
        let draft = &self.draft;
        let model = if draft.controller_mode == ControllerMode::DualSenseEdge {
            Model::DualSenseEdge
        } else {
            Model::DualSense
        };
        let state = self.state.clone();
        let profiles = button("to-profiles", t!("nav.profiles"))
            .small()
            .icon(icon("arrow-right"))
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.navigate(Route::Profiles, cx)));
        let forced = self
            .warning(Warning::ControllerMode, t!("dongle.controllerMode.forcedWarning", model = model.name()))
            .map(|notice| notice.action(profiles));
        let modes = choices(
            &[ControllerMode::Auto, ControllerMode::DualSense, ControllerMode::DualSenseEdge],
            ControllerMode::label,
        );
        let rates = choices(PollingRate::ALL, PollingRate::label);
        group("usb", "usb")
            .child(
                self.segments(ConfigField::ControllerMode, draft.controller_mode, modes, |c, v| c.controller_mode = v)
                    .children(forced),
            )
            .child(
                self.segments(ConfigField::PollingRateMode, draft.polling_rate_mode, rates, |c, v| {
                    c.polling_rate_mode = v
                }),
            )
            .child(self.toggle(ConfigField::EnableUsbSn, draft.enable_usb_sn, |c, v| c.enable_usb_sn = v))
    }

    fn audio(&self) -> Group {
        let draft = &self.draft;
        let devices = choices(AudioDevice::ALL, AudioDevice::label);
        let scale = match draft.speaker_scale {
            None => self.unsupported(ConfigField::SpeakerScale, t!("dongle.speakerScale.unsupported")),
            Some(scale) => self.row(ConfigField::SpeakerScale).control(
                self.slider(ConfigField::SpeakerScale, scale, SPEAKER_SCALE, |c, v| c.speaker_scale = Some(v))
                    .unit("%"),
            ),
        };
        let gain = self
            .slider(ConfigField::SpeakerGain, draft.speaker_gain, SPEAKER_GAIN, |c, v| c.speaker_gain = v)
            .note((draft.speaker_gain == 0).then(|| t!("common.auto")));
        let buffer = self
            .slider(ConfigField::AudioBufferLength, draft.audio_buffer_length, AUDIO_BUFFER_LENGTH, |c, v| {
                c.audio_buffer_length = v
            })
            .unit(t!("dongle.audioBufferLength.unit"));
        let locks = choices(LockVolume::ALL, LockVolume::label);
        let single = self.set(|config, mode| config.packet_mode = mode);
        let single = button("single-packet", t!("dongle.packetMode.enable"))
            .small()
            .disabled(self.disabled)
            .on_click(move |_, window, cx| single(PacketMode::Single, window, cx));
        group("audio", "volume-2")
            .child(
                self.menu(ConfigField::SpeakerSelect, draft.speaker_select, devices.clone(), |c, v| {
                    c.speaker_select = v
                }),
            )
            .child(self.menu(ConfigField::MicSelect, draft.mic_select, devices, |c, v| c.mic_select = v))
            .child(scale)
            .child(self.row(ConfigField::SpeakerGain).control(gain))
            .child(
                self.menu(ConfigField::LockVolume, draft.lock_volume, locks, |c, v| c.lock_volume = v)
                    .children(self.warning(Warning::LockVolume, t!("dongle.lockVolume.gameWarning"))),
            )
            .child(
                self.row(ConfigField::AudioBufferLength).control(buffer).children(
                    self.warning(Warning::AudioBuffer, t!("dongle.packetMode.suggestion"))
                        .map(|notice| notice.action(single)),
                ),
            )
            .child(self.toggle(ConfigField::PacketMode, draft.packet_mode == PacketMode::Single, |c, single| {
                c.packet_mode = if single { PacketMode::Single } else { PacketMode::Double }
            }))
    }

    fn haptics(&self) -> Group {
        let draft = &self.draft;
        let field = ConfigField::HapticsGain;
        let gain = RangeField::new(
            field.key(),
            field.label(),
            draft.haptics_gain,
            HAPTICS_GAIN,
            0.05,
            self.set(|c, v| c.haptics_gain = v),
        )
        .digits(2)
        .unit("×")
        .note(draft.same(&Config::default(), field).then(|| t!("common.default")))
        .disabled(self.disabled);
        let triggers = self
            .slider(ConfigField::TriggerReduce, draft.trigger_reduce, TRIGGER_REDUCE, |c, v| c.trigger_reduce = v)
            .note((draft.trigger_reduce == 0).then(|| t!("common.auto")));
        group("haptics", "activity")
            .child(self.row(field).control(gain))
            .child(self.row(ConfigField::TriggerReduce).control(triggers))
    }

    fn power(&self) -> Group {
        let draft = &self.draft;
        let idle = self
            .slider(ConfigField::InactiveTime, draft.inactive_time, INACTIVE_TIME, |c, v| c.inactive_time = v)
            .unit(t!("dongle.inactiveTime.unit"))
            .note((draft.inactive_time == 0).then(|| t!("dongle.inactiveTime.never")));
        group("power", "moon")
            .child(self.row(ConfigField::InactiveTime).control(idle))
            .child(
                self.toggle(ConfigField::DisconnectOnDock, draft.disconnect_on_dock, |c, v| c.disconnect_on_dock = v),
            )
            .child(self.toggle(ConfigField::SleepOnDock, draft.sleep_on_dock, |c, v| c.sleep_on_dock = v))
            .child(self.toggle(ConfigField::EnableWake, draft.enable_wake, |c, v| c.enable_wake = v))
    }

    fn keyboard(&self) -> Group {
        let draft = &self.draft;
        let implied = draft.enable_wake && !draft.enable_keyboard;
        group("keyboard", "keyboard").child(
            self.toggle(ConfigField::EnableKeyboard, draft.enable_keyboard, |c, v| c.enable_keyboard = v)
                .children(implied.then(|| Notice::new(Tone::Info).child(t!("dongle.enableKeyboard.implied")))),
        )
    }

    fn touchpad(&self) -> Group {
        let draft = &self.draft;
        let modes = choices(TouchpadMouse::ALL, TouchpadMouse::label);
        let buttons = (0..=BUTTON_DISABLE)
            .filter(|&button| is_mouse_toggle_button(button))
            .map(|button| Choice::new(button, button_name(button)))
            .collect();
        let mouse = self.only_if(draft.touchpad_mouse != TouchpadMouse::Off);
        let default = |standard: bool| standard.then(|| t!("common.default"));
        let speed = mouse
            .slider(ConfigField::TouchpadMouseSpeed, draft.touchpad_mouse_speed, TOUCHPAD_MOUSE_SPEED, |c, v| {
                c.touchpad_mouse_speed = v
            })
            .note(default(draft.touchpad_mouse_speed == TOUCHPAD_MOUSE_SPEED_DEFAULT));
        let accel = mouse
            .slider(ConfigField::TouchpadMouseAccel, draft.touchpad_mouse_accel, TOUCHPAD_MOUSE_ACCEL, |c, v| {
                c.touchpad_mouse_accel = v
            })
            .note(default(draft.touchpad_mouse_accel == TOUCHPAD_MOUSE_ACCEL_DEFAULT));
        let scroll = mouse
            .slider(
                ConfigField::TouchpadMouseScrollSpeed,
                draft.touchpad_mouse_scroll_speed,
                TOUCHPAD_MOUSE_SPEED,
                |c, v| c.touchpad_mouse_scroll_speed = v,
            )
            .note(default(draft.touchpad_mouse_scroll_speed == TOUCHPAD_MOUSE_SPEED_DEFAULT));
        group("touchpad", "mouse-pointer-2")
            .child(self.segments(ConfigField::TouchpadMouse, draft.touchpad_mouse, modes, |c, v| c.touchpad_mouse = v))
            .child(mouse.menu(
                ConfigField::TouchpadMouseToggleButton,
                draft.touchpad_mouse_toggle_button,
                buttons,
                |c, v| c.touchpad_mouse_toggle_button = v,
            ))
            .child(mouse.row(ConfigField::TouchpadMouseSpeed).control(speed))
            .child(mouse.row(ConfigField::TouchpadMouseAccel).control(accel))
            .child(mouse.row(ConfigField::TouchpadMouseScrollSpeed).control(scroll))
            .child(mouse.toggle(ConfigField::TouchpadMouseScrollInvert, draft.touchpad_mouse_scroll_invert, |c, v| {
                c.touchpad_mouse_scroll_invert = v
            }))
            .child(
                mouse.toggle(ConfigField::TouchpadMouseTap, draft.touchpad_mouse_tap, |c, v| c.touchpad_mouse_tap = v),
            )
    }

    fn hardware(&self) -> Group {
        let draft = &self.draft;
        let mut pins = vec![Choice::new(None, t!("dongle.statusGpioPin.off"))];
        pins.extend(status_gpio_pins().map(|pin| Choice::new(Some(pin), format!("GPIO {pin}"))));
        let modes = choices(StatusGpioMode::ALL, StatusGpioMode::label);
        group("hardware", "cpu")
            // Stored as "off", shown as "on".
            .child(self.toggle(ConfigField::DisablePicoLed, !draft.disable_pico_led, |c, on| c.disable_pico_led = !on))
            .child(self.menu(ConfigField::StatusGpioPin, draft.status_gpio_pin, pins, |c, v| c.status_gpio_pin = v))
            .child(self.only_if(draft.status_gpio_pin.is_some()).menu(
                ConfigField::StatusGpioMode,
                draft.status_gpio_mode,
                modes,
                |c, v| c.status_gpio_mode = v,
            ))
    }
}

/// `key` names it in the locale files.
fn group(key: &str, icon: &'static str) -> Group {
    Group::new(t!(format!("dongle.groups.{key}"))).icon(icon).flush()
}

fn choices<T: Copy>(values: &[T], label: fn(T) -> Text) -> Vec<Choice<T>> {
    values.iter().map(|&value| Choice::new(value, label(value))).collect()
}
