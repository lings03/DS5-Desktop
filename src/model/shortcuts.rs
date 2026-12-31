//! Editing the shortcut slots: gestures, actions, and how a slot reads.

use std::borrow::Cow;

use rust_i18n::t;

use super::buttons::{
    button_name, can_chord, is_shortcut_trigger, ShortcutAction, ShortcutSlot, BUTTON_HOME, FLAG_DOUBLE_TAP, FLAG_HOLD,
    FLAG_MODIFIER_HOLD, TRIGGER_DOUBLE_TAP, TRIGGER_TAP,
};
use super::config::Config;
use crate::i18n::Text;

/// Bits of the first payload byte.
pub const MODIFIERS: [(u8, &str); 8] = [
    (0x01, "Ctrl"),
    (0x02, "Shift"),
    (0x04, "Alt"),
    (0x08, "Win / Cmd"),
    (0x10, "Right Ctrl"),
    (0x20, "Right Shift"),
    (0x40, "Right Alt"),
    (0x80, "Right Win / Cmd"),
];

/// Runs of consecutive usages on the keyboard page.
#[rustfmt::skip]
const KEYS: [(u8, &[&str]); 5] = [
    (0x00, &["—"]),
    (0x04, &[
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V",
        "W", "X", "Y", "Z", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Enter", "Esc", "Backspace", "Tab",
        "Space", "-", "=", "[", "]", "\\",
    ]),
    (0x33, &[
        ";", "'", "`", ",", ".", "/", "Caps Lock", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11",
        "F12", "Print Screen", "Scroll Lock", "Pause", "Insert", "Home", "Page Up", "Delete", "End", "Page Down",
        "Right", "Left", "Down", "Up", "Num Lock",
    ]),
    (0x65, &["Menu"]),
    (0x68, &["F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24"]),
];

/// Usages on the consumer page.
pub const MEDIA_KEYS: [(u16, &str); 9] = [
    (0x00E2, "Mute"),
    (VOLUME_UP, "Volume Up"),
    (0x00EA, "Volume Down"),
    (0x00CD, "Play / Pause"),
    (0x00B5, "Next Track"),
    (0x00B6, "Previous Track"),
    (0x00B7, "Stop"),
    (0x006F, "Brightness Up"),
    (0x0070, "Brightness Down"),
];
const VOLUME_UP: u16 = 0x00E9;
const WIN_G: [u8; 3] = [0x08, 0x0A, 0];

/// Keyboard usages and their names, "—" for none.
pub fn keys() -> impl Iterator<Item = (u8, &'static str)> {
    KEYS.iter().flat_map(|&(first, names)| (first..).zip(names.iter().copied()))
}

pub fn key_label(usage: u8) -> Text {
    keys().find(|key| key.0 == usage).map_or_else(|| format!("0x{usage:X}").into(), |(_, name)| name.into())
}

pub fn media_key_label(usage: u16) -> Text {
    let known = MEDIA_KEYS.iter().find(|key| key.0 == usage);
    known.map_or_else(|| format!("Consumer 0x{usage:X}").into(), |&(_, name)| name.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Tap,
    DoubleTap,
    Chord,
    DoubleChord,
    Hold,
    HoldChord,
    /// The first button holds the modifiers, the second one presses the key.
    /// The editor offers it as a switch on top of `HoldChord`.
    ModifierHold,
}

impl Gesture {
    pub const EDITOR: [Self; 6] =
        [Self::Tap, Self::DoubleTap, Self::Chord, Self::DoubleChord, Self::Hold, Self::HoldChord];

    /// Under `shortcuts.gestures` (without `ModifierHold`) and `shortcuts.gestureHints`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Tap => "tap",
            Self::DoubleTap => "doubleTap",
            Self::Chord => "chord",
            Self::DoubleChord => "doubleChord",
            Self::Hold => "hold",
            Self::HoldChord => "holdChord",
            Self::ModifierHold => "modifierHold",
        }
    }

    /// Only keyboard actions can be held.
    pub fn is_hold(self) -> bool {
        matches!(self, Self::Hold | Self::HoldChord | Self::ModifierHold)
    }

    pub fn is_chord(self) -> bool {
        matches!(self, Self::Chord | Self::DoubleChord | Self::HoldChord | Self::ModifierHold)
    }
}

/// Why a slot cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotProblem {
    ModifierHoldBoth,
    ModifierHoldModifier,
    ModifierHoldKey,
    Incomplete,
}

impl SlotProblem {
    pub fn message(self) -> Text {
        match self {
            Self::ModifierHoldBoth => t!("shortcuts.problem.modifierHoldBoth"),
            Self::ModifierHoldModifier => t!("shortcuts.problem.modifierHoldModifier"),
            Self::ModifierHoldKey => t!("shortcuts.problem.modifierHoldKey"),
            Self::Incomplete => t!("shortcuts.problem.incomplete"),
        }
    }
}

/// `current` if it can be held together with `trigger`, else one that can.
fn valid_second_trigger(trigger: u8, current: u8) -> u8 {
    [current, 17, 16, 20, 8].into_iter().find(|&button| can_chord(trigger, button)).unwrap_or(8)
}

impl ShortcutSlot {
    /// Win + G on a PS press: a harmless, visible starting point.
    pub const STARTER: Self = Self {
        trigger_a: BUTTON_HOME,
        trigger_b: TRIGGER_TAP,
        action: ShortcutAction::Keyboard,
        payload: WIN_G,
        flags: 0,
    };

    pub fn gesture(&self) -> Gesture {
        let has = |flag| self.flags & flag != 0;
        match self.trigger_b {
            _ if self.is_disabled() => Gesture::Tap,
            _ if has(FLAG_MODIFIER_HOLD) => Gesture::ModifierHold,
            TRIGGER_TAP if has(FLAG_HOLD) => Gesture::Hold,
            _ if has(FLAG_HOLD) => Gesture::HoldChord,
            TRIGGER_TAP => Gesture::Tap,
            TRIGGER_DOUBLE_TAP => Gesture::DoubleTap,
            _ if has(FLAG_DOUBLE_TAP) => Gesture::DoubleChord,
            _ => Gesture::Chord,
        }
    }

    /// Keeps the action, and the triggers as far as they fit.
    pub fn with_gesture(self, gesture: Gesture) -> Self {
        let trigger_a = if is_shortcut_trigger(self.trigger_a) { self.trigger_a } else { BUTTON_HOME };
        Self {
            trigger_a,
            trigger_b: match gesture {
                Gesture::DoubleTap => TRIGGER_DOUBLE_TAP,
                _ if gesture.is_chord() => valid_second_trigger(trigger_a, self.trigger_b),
                _ => TRIGGER_TAP,
            },
            flags: match gesture {
                Gesture::ModifierHold => FLAG_MODIFIER_HOLD,
                Gesture::Hold | Gesture::HoldChord => FLAG_HOLD,
                Gesture::DoubleChord => FLAG_DOUBLE_TAP,
                _ => 0,
            },
            ..self
        }
    }

    /// Changes the first button, and the second one if the two cannot be held together.
    pub fn with_first_trigger(self, trigger: u8) -> Self {
        let chord = self.gesture().is_chord();
        Self {
            trigger_a: trigger,
            trigger_b: if chord { valid_second_trigger(trigger, self.trigger_b) } else { self.trigger_b },
            ..self
        }
    }

    /// Takes a captured trigger over: pressing once, twice or holding stays, one
    /// or two buttons decide about the chord. `None` when the capture does not
    /// fit, as modifier hold needs exactly two buttons in their order.
    pub fn with_captured(self, buttons: &[u8]) -> Option<Self> {
        let &first = buttons.first()?;
        let second = buttons.get(1).copied();
        let gesture = match (self.gesture(), second) {
            (Gesture::ModifierHold, Some(second))
                if buttons.len() == 2 && is_shortcut_trigger(first) && can_chord(first, second) =>
            {
                Gesture::ModifierHold
            }
            (Gesture::ModifierHold, _) => return None,
            (Gesture::Hold | Gesture::HoldChord, Some(_)) => Gesture::HoldChord,
            (Gesture::Hold | Gesture::HoldChord, None) => Gesture::Hold,
            (Gesture::DoubleTap | Gesture::DoubleChord, Some(_)) => Gesture::DoubleChord,
            (Gesture::DoubleTap | Gesture::DoubleChord, None) => Gesture::DoubleTap,
            (_, Some(_)) => Gesture::Chord,
            (_, None) => Gesture::Tap,
        };
        Some(Self { trigger_a: first, trigger_b: second.unwrap_or(TRIGGER_TAP), ..self }.with_gesture(gesture))
    }

    /// Keeps what still makes sense of the output and fills in the rest.
    pub fn with_action(self, action: ShortcutAction) -> Self {
        let slot = Self { action, ..self };
        match action {
            _ if action == self.action => slot,
            ShortcutAction::Consumer => slot.with_media_key(VOLUME_UP),
            ShortcutAction::Keyboard => Self { payload: WIN_G, ..slot },
            _ => Self { payload: [0; 3], ..slot },
        }
    }

    pub fn toggle_modifier(self, modifier: u8) -> Self {
        Self { payload: [self.payload[0] ^ modifier, self.payload[1], 0], ..self }
    }

    pub fn with_key(self, usage: u8) -> Self {
        Self { payload: [self.payload[0], usage, 0], ..self }
    }

    pub fn with_media_key(self, usage: u16) -> Self {
        let [low, high] = usage.to_le_bytes();
        Self { payload: [low, high, 0], ..self }
    }

    pub fn problem(&self) -> Option<SlotProblem> {
        if self.is_disabled() || self.is_valid() {
            return None;
        }
        let [modifiers, key, _] = self.payload;
        Some(match (modifiers == 0, key < 0x04) {
            _ if self.flags & FLAG_MODIFIER_HOLD == 0 => SlotProblem::Incomplete,
            (true, true) => SlotProblem::ModifierHoldBoth,
            (true, false) => SlotProblem::ModifierHoldModifier,
            (false, true) => SlotProblem::ModifierHoldKey,
            (false, false) => SlotProblem::Incomplete,
        })
    }

    /// "PS", "PS ×2", "L1 + R1", "L1 + R1 · Hold" …
    pub fn trigger_summary(&self) -> Text {
        if self.is_disabled() {
            return t!("shortcuts.emptySlot");
        }
        let first = button_name(self.trigger_a);
        if self.gesture() == Gesture::ModifierHold {
            return t!("shortcuts.modifierHoldSummary", first = first, second = button_name(self.trigger_b));
        }
        let mut summary = first.into_owned();
        match self.trigger_b {
            TRIGGER_TAP => {}
            TRIGGER_DOUBLE_TAP => return format!("{summary} ×2").into(),
            second => {
                summary += " + ";
                summary += &button_name(second);
                if self.flags & FLAG_DOUBLE_TAP != 0 {
                    summary += " ×2";
                }
            }
        }
        if self.flags & FLAG_HOLD != 0 {
            summary += " · ";
            summary += &t!("shortcuts.gestures.hold");
        }
        summary.into()
    }

    /// "Win + G", "Volume Up", "Disconnect Bluetooth" …
    pub fn action_summary(&self) -> Text {
        if self.is_disabled() {
            return t!("shortcuts.emptySlotHint");
        }
        match self.action {
            ShortcutAction::Disconnect => t!("shortcuts.actions.disconnect"),
            ShortcutAction::Consumer => media_key_label(self.consumer_usage()),
            ShortcutAction::Keyboard | ShortcutAction::Unknown(_) => {
                let [modifiers, key, _] = self.payload;
                let held = MODIFIERS.iter().filter(|(bit, _)| modifiers & bit != 0);
                let mut parts: Vec<Text> = held.map(|&(_, name)| Cow::Borrowed(name)).collect();
                if key != 0 {
                    parts.push(key_label(key));
                }
                if parts.is_empty() { t!("shortcuts.problem.incompleteShort") } else { parts.join(" + ").into() }
            }
        }
    }
}

/// Whether some slot's action has no USB interface to go out on. Waking the PC
/// adds the keyboard but not the media one.
pub fn needs_keyboard_interface(slots: &[ShortcutSlot], config: &Config) -> bool {
    slots.iter().filter(|slot| !slot.is_disabled()).any(|slot| match slot.action {
        ShortcutAction::Keyboard => !config.enable_keyboard && !config.enable_wake,
        ShortcutAction::Consumer => !config.enable_keyboard,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::lookup;
    use crate::model::buttons::BUTTON_DISABLE;

    const HOLD: ShortcutSlot = ShortcutSlot {
        trigger_a: 9,
        trigger_b: TRIGGER_TAP,
        action: ShortcutAction::Keyboard,
        payload: [1, 6, 0],
        flags: FLAG_HOLD,
    };
    const ALT_TAB: ShortcutSlot = ShortcutSlot {
        trigger_a: 12,
        trigger_b: 13,
        action: ShortcutAction::Keyboard,
        payload: [4, 43, 0],
        flags: FLAG_MODIFIER_HOLD,
    };

    #[test]
    fn key_names_follow_the_usage_tables() {
        for (usage, name) in [
            (0x00, "—"),
            (0x04, "A"),
            (0x1D, "Z"),
            (0x1E, "1"),
            (0x27, "0"),
            (0x28, "Enter"),
            (0x31, "\\"),
            (0x33, ";"),
            (0x39, "Caps Lock"),
            (0x3A, "F1"),
            (0x45, "F12"),
            (0x46, "Print Screen"),
            (0x4F, "Right"),
            (0x53, "Num Lock"),
            (0x65, "Menu"),
            (0x68, "F13"),
            (0x73, "F24"),
            (0x32, "0x32"),
        ] {
            assert_eq!(key_label(usage), name);
        }
        assert_eq!(keys().count(), 1 + 26 + 10 + 10 + 7 + 12 + 14 + 1 + 12);
        assert_eq!((media_key_label(0xE9), media_key_label(0x1AB)), ("Volume Up".into(), "Consumer 0x1AB".into()));
    }

    #[test]
    fn every_gesture_can_become_every_other_and_keeps_the_output() {
        let gestures: Vec<_> = Gesture::EDITOR.into_iter().chain([Gesture::ModifierHold]).collect();
        for slot in [HOLD, ALT_TAB] {
            for &from in &gestures {
                for &to in &gestures {
                    let converted = slot.with_gesture(from).with_gesture(to);
                    assert_eq!(converted.gesture(), to);
                    assert!(converted.is_valid(), "{from:?} to {to:?}");
                    assert_eq!(converted.payload, slot.payload);
                }
            }
        }
        // Do not invent a modifier.
        let incomplete = ShortcutSlot { flags: FLAG_HOLD, payload: [0, 43, 0], ..ALT_TAB };
        let incomplete = incomplete.with_gesture(Gesture::ModifierHold);
        assert_eq!((incomplete.payload, incomplete.is_valid()), ([0, 43, 0], false));
        for gesture in gestures {
            assert!(lookup(&format!("shortcuts.gestureHints.{}", gesture.key())).is_some());
        }
        assert!(Gesture::EDITOR.iter().all(|g| lookup(&format!("shortcuts.gestures.{}", g.key())).is_some()));
    }

    #[test]
    fn a_new_first_button_avoids_impossible_chords() {
        let slot = ShortcutSlot { trigger_a: 0, trigger_b: 1, ..HOLD }.with_gesture(Gesture::HoldChord);
        assert_eq!(slot.trigger_b, 17);
        assert!(slot.is_valid());
        assert_eq!(slot.with_first_trigger(17).trigger_b, 16);
        assert_eq!(slot.with_first_trigger(12), ShortcutSlot { trigger_a: 12, ..slot });
        assert_eq!(HOLD.with_first_trigger(12), ShortcutSlot { trigger_a: 12, ..HOLD });
        assert_eq!(ShortcutSlot::DISABLED.with_gesture(Gesture::Tap).trigger_a, BUTTON_HOME);
    }

    #[test]
    fn capture_keeps_holding_and_double_presses() {
        let chord = HOLD.with_captured(&[12, 13]).unwrap();
        assert_eq!((chord.gesture(), chord.flags), (Gesture::HoldChord, FLAG_HOLD));
        let single = chord.with_captured(&[8]).unwrap();
        assert_eq!(single, ShortcutSlot { trigger_a: 8, ..HOLD });
        assert_eq!(single.with_captured(&[]), None);
        let gesture = |from, buttons: &[u8]| HOLD.with_gesture(from).with_captured(buttons).unwrap().gesture();
        assert_eq!(gesture(Gesture::DoubleTap, &[12, 13]), Gesture::DoubleChord);
        assert_eq!(gesture(Gesture::DoubleChord, &[12]), Gesture::DoubleTap);
        assert_eq!(gesture(Gesture::Tap, &[12, 13]), Gesture::Chord);
        assert_eq!(gesture(Gesture::Chord, &[12]), Gesture::Tap);

        let volume = ShortcutSlot { payload: [0xE9, 0, 0], action: ShortcutAction::Consumer, ..ShortcutSlot::STARTER };
        let captured = volume.with_captured(&[BUTTON_HOME, 28]).unwrap();
        assert_eq!((captured.trigger_a, captured.trigger_b), (BUTTON_HOME, 28));
        assert!(captured.is_valid());
    }

    #[test]
    fn modifier_hold_captures_two_buttons_in_their_order_or_nothing() {
        assert_eq!(ALT_TAB.with_captured(&[13, 12]), Some(ShortcutSlot { trigger_a: 13, trigger_b: 12, ..ALT_TAB }));
        for buttons in [&[][..], &[9], &[9, 9], &[0, 1], &[12, 253], &[BUTTON_DISABLE, 12], &[12, 13, 9]] {
            assert_eq!(ALT_TAB.with_captured(buttons), None, "{buttons:?}");
        }
    }

    #[test]
    fn switching_actions_keeps_a_sensible_payload() {
        let media = ShortcutSlot::STARTER.with_action(ShortcutAction::Consumer);
        assert_eq!(media.payload, [0xE9, 0, 0]);
        let stop = media.with_media_key(0xB7);
        assert_eq!(stop.with_action(ShortcutAction::Consumer), stop);
        assert_eq!(media.with_action(ShortcutAction::Keyboard), ShortcutSlot::STARTER);
        assert_eq!(media.with_action(ShortcutAction::Disconnect).payload, [0; 3]);
        let keys = ShortcutSlot::STARTER.toggle_modifier(0x01).toggle_modifier(0x08).with_key(0x2B);
        assert_eq!(keys.payload, [0x01, 0x2B, 0]);
    }

    #[test]
    fn problems_name_what_is_missing() {
        let problem = |payload| ShortcutSlot { payload, ..ALT_TAB }.problem();
        assert_eq!(problem([0, 0, 0]), Some(SlotProblem::ModifierHoldBoth));
        assert_eq!(problem([0, 43, 0]), Some(SlotProblem::ModifierHoldModifier));
        assert_eq!(problem([4, 0, 0]), Some(SlotProblem::ModifierHoldKey));
        assert_eq!(problem([4, 116, 0]), Some(SlotProblem::Incomplete));
        assert_eq!(ShortcutSlot { payload: [0; 3], ..HOLD }.problem(), Some(SlotProblem::Incomplete));
        assert_eq!((ShortcutSlot::STARTER.problem(), ShortcutSlot::DISABLED.problem()), (None, None));
        assert_eq!(SlotProblem::ModifierHoldModifier.message(), "Choose at least one modifier for A to hold.");
    }

    #[test]
    fn media_actions_need_the_keyboard_setting_and_keyboard_actions_also_work_with_wake() {
        let needs = |action, enable_keyboard, enable_wake| {
            let slots = [ShortcutSlot::DISABLED, ShortcutSlot { action, ..ShortcutSlot::STARTER }];
            needs_keyboard_interface(&slots, &Config { enable_keyboard, enable_wake, ..Config::default() })
        };
        assert!(!needs(ShortcutAction::Keyboard, false, true) && needs(ShortcutAction::Keyboard, false, false));
        assert!(needs(ShortcutAction::Consumer, false, true) && !needs(ShortcutAction::Consumer, true, false));
        assert!(!needs(ShortcutAction::Disconnect, false, false));
        assert!(!needs_keyboard_interface(&[ShortcutSlot::DISABLED], &Config::default()));
    }

    #[test]
    fn summaries() {
        let summary = |slot: ShortcutSlot| (slot.trigger_summary().into_owned(), slot.action_summary().into_owned());
        let texts = |trigger: &str, action: &str| (trigger.to_owned(), action.to_owned());
        assert_eq!(summary(ShortcutSlot::STARTER), texts("PS", "Win / Cmd + G"));
        assert_eq!(summary(HOLD), texts("Cross · Hold", "Ctrl + C"));
        assert_eq!(summary(ShortcutSlot { trigger_b: 13, ..HOLD }), texts("Cross + R1 · Hold", "Ctrl + C"));
        assert_eq!(summary(ALT_TAB), texts("L1 (modifiers) · R1 (key)", "Alt + Tab"));
        assert_eq!(ALT_TAB.with_gesture(Gesture::DoubleChord).trigger_summary(), "L1 + R1 ×2");
        assert_eq!(HOLD.with_gesture(Gesture::DoubleTap).trigger_summary(), "Cross ×2");
        assert_eq!(HOLD.with_action(ShortcutAction::Consumer).action_summary(), "Volume Up");
        assert_eq!(HOLD.with_action(ShortcutAction::Disconnect).action_summary(), "Disconnect Bluetooth");
        assert_eq!(ShortcutSlot { payload: [0; 3], ..HOLD }.action_summary(), "Incomplete");
        assert_eq!(summary(ShortcutSlot::DISABLED), texts("Empty", "Not used"));
    }
}
