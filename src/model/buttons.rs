//! Button ids and the two button tables of the dongle: the remap table
//! (report 0xFA) and the shortcut slots (report 0xFB).

use super::client::ClientError;
use crate::device::protocol::{
    remap_report, BUTTON_REMAP_COUNT, REMAP_REPORT_SIZE, SHORTCUT_SLOT_COUNT, SHORTCUT_SLOT_SIZE, STICK_MARKER,
    TOUCHPAD_MARKER, TOUCHPAD_REMAP_SIZE,
};
use crate::i18n::Text;

/// Locale keys by button id. 0-26 are the buttons of the DualSense Edge (the
/// d-pad reports one of eight directions), 27 is "sends nothing". The stick
/// directions follow as triggers for shortcuts only: once pushed past
/// `STICK_TRIGGER_PRESS` they count as buttons, but no remap sees them.
const BUTTON_KEYS: [&str; 36] = [
    "buttons.dPadNorth",
    "buttons.dPadNorthEast",
    "buttons.dPadEast",
    "buttons.dPadSouthEast",
    "buttons.dPadSouth",
    "buttons.dPadSouthWest",
    "buttons.dPadWest",
    "buttons.dPadNorthWest",
    "buttons.square",
    "buttons.cross",
    "buttons.circle",
    "buttons.triangle",
    "buttons.l1",
    "buttons.r1",
    "buttons.l2",
    "buttons.r2",
    "buttons.create",
    "buttons.options",
    "buttons.l3",
    "buttons.r3",
    "buttons.home",
    "buttons.pad",
    "buttons.mute",
    "buttons.leftFunction",
    "buttons.rightFunction",
    "buttons.leftPaddle",
    "buttons.rightPaddle",
    "buttons.disable",
    "buttons.leftStickUp",
    "buttons.leftStickDown",
    "buttons.leftStickLeft",
    "buttons.leftStickRight",
    "buttons.rightStickUp",
    "buttons.rightStickDown",
    "buttons.rightStickLeft",
    "buttons.rightStickRight",
];

pub const DPAD_LAST: u8 = 7;
pub const BUTTON_CROSS: u8 = 9;
pub const BUTTON_HOME: u8 = 20;
pub const BUTTON_PAD: u8 = 21;
/// Buttons of the plain DualSense; the Edge adds function keys and paddles.
pub const DUALSENSE_BUTTON_COUNT: u8 = 23;
/// A target that sends nothing, and the number of real buttons.
pub const BUTTON_DISABLE: u8 = 27;
pub const STICK_TRIGGER_FIRST: u8 = 28;
pub const STICK_TRIGGER_LAST: u8 = 35;

pub fn button_name(button: u8) -> Text {
    super::text(*BUTTON_KEYS.get(usize::from(button)).unwrap_or(&BUTTON_KEYS[0]))
}

pub fn is_stick_trigger(trigger: u8) -> bool {
    (STICK_TRIGGER_FIRST..=STICK_TRIGGER_LAST).contains(&trigger)
}

/// Every id a shortcut can use as a trigger: buttons, then stick directions.
pub fn shortcut_triggers() -> impl Iterator<Item = u8> {
    (0..BUTTON_DISABLE).chain(STICK_TRIGGER_FIRST..=STICK_TRIGGER_LAST)
}

pub fn is_shortcut_trigger(trigger: u8) -> bool {
    trigger < BUTTON_DISABLE || is_stick_trigger(trigger)
}

/// Whether two triggers can be held together: different ids, not two d-pad
/// directions (the pad reports one at a time) and not opposite directions of
/// the same stick.
pub fn can_chord(first: u8, second: u8) -> bool {
    is_shortcut_trigger(first)
        && is_shortcut_trigger(second)
        && first != second
        && !(first <= DPAD_LAST && second <= DPAD_LAST)
        && !(is_stick_trigger(first)
            && is_stick_trigger(second)
            && (first - STICK_TRIGGER_FIRST) ^ (second - STICK_TRIGGER_FIRST) == 1)
}

// The remap table. Its sections: 28 targets by button id; eight touchpad zones
// and a marker; eight stick directions, their thresholds in percent, a mask of
// the directions that hold their button, and a marker. The markers tell real
// mappings (including d-pad up = 0) from padding of older firmware.
pub const STICK_THRESHOLD_OFFSET: usize = 45;
pub const STICK_HOLD_MASK: usize = 53;
pub const STICK_THRESHOLD_DEFAULT: u8 = 95;

/// From a report without its id: 28, 37 or 55 entries, as far as the firmware
/// knows the sections.
pub fn decode_remap(payload: &[u8]) -> Result<Vec<u8>, ClientError> {
    let size = if payload.get(TOUCHPAD_REMAP_SIZE - 1) != Some(&TOUCHPAD_MARKER) {
        BUTTON_REMAP_COUNT
    } else if payload.get(REMAP_REPORT_SIZE - 1) == Some(&STICK_MARKER) {
        REMAP_REPORT_SIZE
    } else {
        TOUCHPAD_REMAP_SIZE
    };
    let table =
        payload.get(..size).ok_or(ClientError::TooShort { count: payload.len(), expected: BUTTON_REMAP_COUNT })?;
    remap_report(table).map_err(ClientError::Remap)?;
    Ok(table.to_vec())
}

const SHORTCUT_DISABLED: u8 = 0xFF;
/// In place of the second trigger: the first one alone, pressed once or twice.
pub const TRIGGER_TAP: u8 = 0xFD;
pub const TRIGGER_DOUBLE_TAP: u8 = 0xFE;
pub const FLAG_DOUBLE_TAP: u8 = 0x01;
pub const FLAG_HOLD: u8 = 0x02;
pub const FLAG_MODIFIER_HOLD: u8 = 0x04;
const FLAG_MASK: u8 = FLAG_DOUBLE_TAP | FLAG_HOLD | FLAG_MODIFIER_HOLD;
const KEY_USAGE_MIN: u8 = 0x04;
const KEY_USAGE_MAX: u8 = 0x73;
const CONSUMER_USAGE_MAX: u16 = 0x02FF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    Keyboard,
    /// Disconnects the controller.
    Disconnect,
    /// A media key.
    Consumer,
    /// Not valid. Kept as read, so that a profile with it can be repaired.
    Unknown(u8),
}

impl ShortcutAction {
    fn from_byte(byte: u8) -> Self {
        match byte {
            0 => Self::Keyboard,
            1 => Self::Disconnect,
            2 => Self::Consumer,
            other => Self::Unknown(other),
        }
    }

    fn byte(self) -> u8 {
        match self {
            Self::Keyboard => 0,
            Self::Disconnect => 1,
            Self::Consumer => 2,
            Self::Unknown(byte) => byte,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutSlot {
    pub trigger_a: u8,
    pub trigger_b: u8,
    pub action: ShortcutAction,
    /// Modifiers and key of a keyboard action, little-endian usage of a media key.
    pub payload: [u8; 3],
    pub flags: u8,
}

pub type Shortcuts = [ShortcutSlot; SHORTCUT_SLOT_COUNT];

impl Default for ShortcutSlot {
    fn default() -> Self {
        Self::DISABLED
    }
}

impl ShortcutSlot {
    pub const DISABLED: Self = Self {
        trigger_a: SHORTCUT_DISABLED,
        trigger_b: SHORTCUT_DISABLED,
        action: ShortcutAction::Keyboard,
        payload: [0; 3],
        flags: 0,
    };

    /// Any slot that is off reads as [`Self::DISABLED`].
    pub fn from_bytes([trigger_a, trigger_b, action, p0, p1, p2, flags]: [u8; SHORTCUT_SLOT_SIZE]) -> Self {
        if trigger_a == SHORTCUT_DISABLED {
            return Self::DISABLED;
        }
        Self { trigger_a, trigger_b, action: ShortcutAction::from_byte(action), payload: [p0, p1, p2], flags }
    }

    pub fn to_bytes(self) -> [u8; SHORTCUT_SLOT_SIZE] {
        let slot = if self.is_disabled() { Self::DISABLED } else { self };
        let [p0, p1, p2] = slot.payload;
        [slot.trigger_a, slot.trigger_b, slot.action.byte(), p0, p1, p2, slot.flags]
    }

    pub fn is_disabled(&self) -> bool {
        self.trigger_a == SHORTCUT_DISABLED
    }

    pub fn consumer_usage(&self) -> u16 {
        u16::from_le_bytes([self.payload[0], self.payload[1]])
    }

    /// Whether the firmware would run it.
    pub fn is_valid(&self) -> bool {
        let [modifiers, key, _] = self.payload;
        let has = |flag| self.flags & flag != 0;
        let keyboard = self.action == ShortcutAction::Keyboard;
        if !is_shortcut_trigger(self.trigger_a) || self.flags & !FLAG_MASK != 0 {
            return false;
        }
        if has(FLAG_MODIFIER_HOLD)
            && !(self.flags == FLAG_MODIFIER_HOLD
                && keyboard
                && is_shortcut_trigger(self.trigger_b)
                && modifiers != 0
                && key >= KEY_USAGE_MIN)
        {
            return false;
        }
        if has(FLAG_HOLD) && (!keyboard || has(FLAG_DOUBLE_TAP) || self.trigger_b == TRIGGER_DOUBLE_TAP) {
            return false;
        }
        let triggers = match self.trigger_b {
            TRIGGER_TAP | TRIGGER_DOUBLE_TAP => !has(FLAG_DOUBLE_TAP),
            second => can_chord(self.trigger_a, second),
        };
        triggers
            && match self.action {
                ShortcutAction::Keyboard => key <= KEY_USAGE_MAX && (modifiers != 0 || key != 0),
                ShortcutAction::Consumer => (1..=CONSUMER_USAGE_MAX).contains(&self.consumer_usage()),
                ShortcutAction::Disconnect => true,
                ShortcutAction::Unknown(_) => false,
            }
    }
}

fn check_shortcuts(slots: &Shortcuts) -> Result<(), ClientError> {
    match slots.iter().position(|slot| !slot.is_disabled() && !slot.is_valid()) {
        Some(index) => Err(ClientError::InvalidShortcut(index + 1)),
        None => Ok(()),
    }
}

/// From a report without its id.
pub fn decode_shortcuts(payload: &[u8]) -> Result<Shortcuts, ClientError> {
    let (bytes, _) = payload.as_chunks::<SHORTCUT_SLOT_SIZE>();
    let slots = bytes
        .first_chunk::<SHORTCUT_SLOT_COUNT>()
        .ok_or(ClientError::TooShort { count: payload.len(), expected: SHORTCUT_SLOT_COUNT * SHORTCUT_SLOT_SIZE })?
        .map(ShortcutSlot::from_bytes);
    check_shortcuts(&slots)?;
    Ok(slots)
}

pub fn encode_shortcuts(slots: &Shortcuts) -> Result<Vec<u8>, ClientError> {
    check_shortcuts(slots)?;
    Ok(slots.map(ShortcutSlot::to_bytes).as_flattened().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::protocol::{RemapError, FEATURE_PAYLOAD_LEN};
    use crate::i18n::lookup;
    use crate::model::remap::identity_remap;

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
    const VOLUME_UP: ShortcutSlot = ShortcutSlot {
        trigger_a: BUTTON_HOME,
        trigger_b: 28,
        action: ShortcutAction::Consumer,
        payload: [0xE9, 0, 0],
        flags: 0,
    };

    fn slots(first: ShortcutSlot, second: ShortcutSlot) -> Shortcuts {
        let mut slots = Shortcuts::default();
        slots[..2].copy_from_slice(&[first, second]);
        slots
    }

    fn assert_rejected(slot: ShortcutSlot, why: &str) {
        assert!(!slot.is_valid(), "{why}");
        let table = slots(ShortcutSlot::DISABLED, slot);
        assert_eq!(encode_shortcuts(&table), Err(ClientError::InvalidShortcut(2)), "{why}");
        let report = table.map(ShortcutSlot::to_bytes);
        assert_eq!(decode_shortcuts(report.as_flattened()), Err(ClientError::InvalidShortcut(2)), "{why}");
    }

    #[test]
    fn markers_separate_28_37_and_55_byte_tables_from_zero_padding() {
        let mut table = identity_remap(REMAP_REPORT_SIZE);
        for (index, value) in [(28, 12), (35, 7), (44, 10), (52, 75), (53, 0x80)] {
            table[index] = value;
        }
        let mut report = table.clone();
        report.resize(FEATURE_PAYLOAD_LEN, 0);
        assert_eq!(decode_remap(&report).unwrap(), table);
        report[37..].fill(0);
        assert_eq!(decode_remap(&report).unwrap(), table[..37]);
        report[28..].fill(0);
        assert_eq!(decode_remap(&report).unwrap(), identity_remap(BUTTON_REMAP_COUNT));
        report[3] = 28;
        assert_eq!(decode_remap(&report), Err(ClientError::Remap(RemapError::Value { index: 3, value: 28 })));
        assert_eq!(decode_remap(&report[..27]), Err(ClientError::TooShort { count: 27, expected: 28 }));
    }

    #[test]
    fn hold_slots_match_the_firmware_layout() {
        let table = slots(HOLD, ShortcutSlot { trigger_a: 12, trigger_b: 13, ..HOLD });
        let bytes = encode_shortcuts(&table).unwrap();
        assert_eq!(bytes[..14], [9, 253, 0, 1, 6, 0, 2, 12, 13, 0, 1, 6, 0, 2]);
        assert_eq!(bytes[14..21], [0xFF, 0xFF, 0, 0, 0, 0, 0]);
        assert_eq!(decode_shortcuts(&bytes).unwrap(), table);
        assert_eq!(decode_shortcuts(&bytes[..62]), Err(ClientError::TooShort { count: 62, expected: 63 }));
        for (why, slot) in [
            ("double tap sentinel", ShortcutSlot { trigger_b: TRIGGER_DOUBLE_TAP, ..HOLD }),
            ("double flag", ShortcutSlot { flags: FLAG_HOLD | FLAG_DOUBLE_TAP, ..HOLD }),
            ("media", ShortcutSlot { action: ShortcutAction::Consumer, ..HOLD }),
            ("disconnect", ShortcutSlot { action: ShortcutAction::Disconnect, ..HOLD }),
            ("same button", ShortcutSlot { trigger_b: 9, ..HOLD }),
            ("two d-pad directions", ShortcutSlot { trigger_a: 0, trigger_b: 1, ..HOLD }),
            ("unknown flag", ShortcutSlot { flags: 8, ..HOLD }),
        ] {
            assert_rejected(slot, why);
        }
    }

    #[test]
    fn modifier_hold_keeps_the_order_of_its_triggers() {
        let table = slots(ALT_TAB, ShortcutSlot { trigger_a: 13, trigger_b: 12, ..ALT_TAB });
        let bytes = encode_shortcuts(&table).unwrap();
        assert_eq!(bytes[..14], [12, 13, 0, 4, 43, 0, 4, 13, 12, 0, 4, 43, 0, 4]);
        assert_eq!(decode_shortcuts(&bytes).unwrap(), table);
        for (why, slot) in [
            ("single trigger", ShortcutSlot { trigger_b: TRIGGER_TAP, ..ALT_TAB }),
            ("double trigger", ShortcutSlot { trigger_b: TRIGGER_DOUBLE_TAP, ..ALT_TAB }),
            ("same buttons", ShortcutSlot { trigger_b: 12, ..ALT_TAB }),
            ("two d-pad directions", ShortcutSlot { trigger_a: 0, trigger_b: 1, ..ALT_TAB }),
            ("missing modifiers", ShortcutSlot { payload: [0, 43, 0], ..ALT_TAB }),
            ("missing key", ShortcutSlot { payload: [4, 0, 0], ..ALT_TAB }),
            ("reserved key", ShortcutSlot { payload: [4, 1, 0], ..ALT_TAB }),
            ("key out of range", ShortcutSlot { payload: [4, 116, 0], ..ALT_TAB }),
            ("media", ShortcutSlot { action: ShortcutAction::Consumer, ..ALT_TAB }),
            ("disconnect", ShortcutSlot { action: ShortcutAction::Disconnect, ..ALT_TAB }),
            ("double flag", ShortcutSlot { flags: 5, ..ALT_TAB }),
            ("hold flag", ShortcutSlot { flags: 6, ..ALT_TAB }),
            ("all flags", ShortcutSlot { flags: 7, ..ALT_TAB }),
            ("unknown flag", ShortcutSlot { flags: 8, ..ALT_TAB }),
        ] {
            assert_rejected(slot, why);
        }
    }

    #[test]
    fn stick_directions_are_triggers() {
        let (left_up, left_down, left_left, right_up, right_left) = (28, 29, 30, 32, 34);
        assert!(shortcut_triggers().all(is_shortcut_trigger));
        let ids: Vec<u8> = shortcut_triggers().collect();
        assert_eq!((ids.len(), ids.contains(&BUTTON_DISABLE), ids.last()), (35, false, Some(&35)));

        let table = slots(VOLUME_UP, ShortcutSlot { trigger_a: right_left, trigger_b: TRIGGER_TAP, ..VOLUME_UP });
        let bytes = encode_shortcuts(&table).unwrap();
        assert_eq!(bytes[..2], [BUTTON_HOME, left_up]);
        assert_eq!(decode_shortcuts(&bytes).unwrap(), table);

        assert!(!can_chord(left_up, left_down));
        assert!(can_chord(left_up, left_left) && can_chord(left_up, right_up));
        assert_rejected(ShortcutSlot { trigger_a: left_up, trigger_b: left_down, ..VOLUME_UP }, "opposite directions");
        assert_rejected(ShortcutSlot { trigger_b: BUTTON_DISABLE, ..VOLUME_UP }, "disable is no trigger");
        assert_rejected(ShortcutSlot { trigger_b: 36, ..VOLUME_UP }, "unknown id");
    }

    #[test]
    fn media_usages_have_a_range() {
        let usage = |payload| ShortcutSlot { payload, ..VOLUME_UP }.is_valid();
        assert!(usage([0xFF, 0x02, 0]) && !usage([0, 0x03, 0]) && !usage([0; 3]));
        assert_rejected(ShortcutSlot { action: ShortcutAction::Unknown(3), ..VOLUME_UP }, "unknown action");
    }

    #[test]
    fn every_button_has_a_name() {
        assert!(BUTTON_KEYS.iter().all(|key| lookup(key).is_some()));
        assert_eq!(button_name(BUTTON_HOME), "PS");
        assert_eq!(button_name(BUTTON_DISABLE), "Disabled");
        assert_eq!(button_name(STICK_TRIGGER_LAST), "Right stick right");
    }
}
