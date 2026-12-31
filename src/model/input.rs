//! Which buttons are down in an input report, and "press it on the
//! controller" capture.

use std::time::Duration;

use super::buttons::{can_chord, is_stick_trigger, DPAD_LAST, STICK_TRIGGER_FIRST};
use crate::device::protocol::{
    BUTTON_REMAP_COUNT, INPUT_REPORT_STATE, STATE_BUTTON_BYTES, STATE_FORWARD_LEN, STICK_TRIGGER_PRESS,
};

/// The firmware's shortcut learning window: it pauses shortcut output for this
/// long, so a capture must not outlive it.
pub const CAPTURE_WINDOW: Duration = Duration::from_secs(5);

/// The buttons held down, as the dongle sends them (after its remap). `None`
/// when the report does not carry the controller state.
pub fn decode_pressed_buttons(report_id: u8, data: &[u8]) -> Option<Vec<u8>> {
    if report_id != INPUT_REPORT_STATE || data.len() < STATE_FORWARD_LEN {
        return None;
    }
    // Bits in `USBGetStateData` order. Bit 3 of the last byte is unknown.
    const SHOULDER: [Option<u8>; 8] =
        [Some(12), Some(13), Some(14), Some(15), Some(16), Some(17), Some(18), Some(19)];
    const SYSTEM: [Option<u8>; 8] = [Some(20), Some(21), Some(22), None, Some(23), Some(24), Some(25), Some(26)];
    let [dpad_face, shoulder, system] = *data[STATE_BUTTON_BYTES].first_chunk()?;

    // One of eight directions rather than four bits, and 8 when released.
    let dpad = dpad_face & 0x0F;
    let mut pressed: Vec<u8> = (dpad <= DPAD_LAST).then_some(dpad).into_iter().collect();
    pressed.extend((0..4).filter(|bit| dpad_face & (0x10 << bit) != 0).map(|bit| 8 + bit));
    for (bits, buttons) in [(shoulder, SHOULDER), (system, SYSTEM)] {
        pressed.extend(buttons.iter().enumerate().filter(|(bit, _)| bits & (1 << bit) != 0).filter_map(|(_, id)| *id));
    }

    // Left x, left y, right x, right y: 0 is left or up, 255 right or down.
    let press = i16::from(STICK_TRIGGER_PRESS);
    for (axes, first) in [(&data[..2], STICK_TRIGGER_FIRST), (&data[2..4], STICK_TRIGGER_FIRST + 4)] {
        let (x, y) = (i16::from(axes[0]) - 128, i16::from(axes[1]) - 128);
        pressed.extend((first..).zip([-y, y, -x, x]).filter(|(_, deflection)| *deflection >= press).map(|(id, _)| id));
    }
    Some(pressed)
}

/// The physical control behind a button seen in a report. The dongle remaps
/// before it sends, while shortcut triggers match the untouched state, so the
/// remap has to be undone before a captured button can be a trigger. `remap` is
/// the table the dongle applies right now: a profile's while there is one.
pub fn resolve_physical_button(reported: u8, remap: &[u8]) -> u8 {
    // Stick directions are never remapped.
    let Some(buttons) = remap.get(..BUTTON_REMAP_COUNT) else { return reported };
    if buttons.get(usize::from(reported)).is_none_or(|&target| target == reported) {
        return reported;
    }
    // It sends something else itself, so the press came from a source that
    // targets it. Several can; the first one wins.
    (0..).zip(buttons).find(|(_, &target)| target == reported).map_or(reported, |(source, _)| source)
}

/// One "press it on the controller". It ends after [`CAPTURE_WINDOW`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    trigger: bool,
    captured: Vec<u8>,
}

impl Capture {
    /// One button, done when it is pressed. Ignores the stick directions,
    /// which the remap table does not have.
    pub fn button() -> Self {
        Self { trigger: false, captured: Vec::new() }
    }

    /// The trigger of a shortcut: one or two buttons or stick directions, done
    /// when all of them are up again, so that a second one can still join.
    pub fn trigger() -> Self {
        Self { trigger: true, captured: Vec::new() }
    }

    pub fn captured(&self) -> &[u8] {
        &self.captured
    }

    /// Takes the physical buttons of one report. Returns what was captured
    /// once it is complete.
    pub fn update(&mut self, pressed: &[u8]) -> Option<Vec<u8>> {
        for &button in pressed.iter().filter(|&&button| self.trigger || !is_stick_trigger(button)) {
            // The firmware rejects chords that cannot be held together.
            let joins = match self.captured[..] {
                [] => true,
                [first] => self.trigger && can_chord(first, button),
                _ => false,
            };
            if joins {
                self.captured.push(button);
            }
        }
        let done = !self.captured.is_empty() && (!self.trigger || pressed.is_empty());
        done.then(|| std::mem::take(&mut self.captured))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::remap::identity_remap;

    const HOME: u8 = 20;
    const LEFT_UP: u8 = 28;

    fn pressed(sticks: [u8; 4], buttons: [u8; 3]) -> Vec<u8> {
        let mut data = [0; STATE_FORWARD_LEN];
        data[..4].copy_from_slice(&sticks);
        data[7..].copy_from_slice(&buttons);
        decode_pressed_buttons(INPUT_REPORT_STATE, &data).unwrap()
    }

    #[test]
    fn decodes_buttons_in_state_order() {
        let centred = [128; 4];
        assert!(pressed(centred, [8, 0, 0]).is_empty());
        assert_eq!(pressed(centred, [0, 0, 0]), [0], "d-pad up");
        assert_eq!(pressed(centred, [0xF7, 0, 0]), [7, 8, 9, 10, 11]);
        assert_eq!(pressed(centred, [8, 0xFF, 0]), (12..20).collect::<Vec<_>>());
        assert_eq!(pressed(centred, [8, 0, 0xFF]), [20, 21, 22, 23, 24, 25, 26], "bit 3 is no button");
        assert_eq!(decode_pressed_buttons(INPUT_REPORT_STATE, &[128; STATE_FORWARD_LEN - 1]), None);
        assert_eq!(decode_pressed_buttons(2, &[128; STATE_FORWARD_LEN]), None);
    }

    #[test]
    fn stick_directions_count_past_the_press_threshold() {
        let idle = [8, 0, 0];
        assert!(pressed([128, 128 - 79, 128, 128], idle).is_empty());
        assert_eq!(pressed([128, 128 - 80, 128, 128], idle), [LEFT_UP]);
        assert_eq!(pressed([128, 0, 128, 128], idle), [LEFT_UP]);
        assert_eq!(pressed([128, 255, 128, 128], idle), [29]);
        assert_eq!(pressed([128, 128, 0, 128], idle), [34]);
        assert_eq!(pressed([255, 128, 128, 255], idle), [31, 33]);
        assert_eq!(pressed([128, 0, 128, 128], [8, 0, 1]), [HOME, LEFT_UP]);
    }

    #[test]
    fn undoes_the_remap_of_physical_buttons_only() {
        let mut table = identity_remap(55);
        table[28] = 12;
        table[12] = 13;
        assert_eq!(resolve_physical_button(12, &table), 12, "a zone is not a physical button");
        table[13] = 12;
        assert_eq!(resolve_physical_button(12, &table), 13);
        assert_eq!(resolve_physical_button(HOME, &table), HOME);
        table[20] = 9;
        assert_eq!(resolve_physical_button(LEFT_UP, &table), LEFT_UP);
        assert_eq!(resolve_physical_button(12, &[]), 12, "no table");
    }

    #[test]
    fn a_button_is_captured_when_pressed() {
        let mut capture = Capture::button();
        assert_eq!(capture.update(&[]), None);
        assert_eq!(capture.update(&[LEFT_UP]), None, "stick directions exist for shortcuts only");
        assert_eq!(capture.update(&[25, 9]), Some(vec![25]));
    }

    #[test]
    fn a_chord_is_captured_when_released() {
        let mut capture = Capture::trigger();
        assert_eq!(capture.update(&[]), None);
        assert_eq!(capture.update(&[12]), None);
        assert_eq!(capture.update(&[12, 13]), None);
        assert_eq!(capture.update(&[12, 13, 9]), None);
        assert_eq!(capture.captured(), [12, 13]);
        assert_eq!(capture.update(&[13]), None);
        assert_eq!(capture.update(&[]), Some(vec![12, 13]));
        assert!(capture.captured().is_empty());
    }

    #[test]
    fn chords_the_firmware_rejects_never_enter_a_capture() {
        for (first, second) in [(12, 12), (0, 2), (LEFT_UP, LEFT_UP + 1)] {
            let mut capture = Capture::trigger();
            assert_eq!(capture.update(&[first]), None);
            assert_eq!(capture.update(&[second]), None);
            assert_eq!(capture.update(&[]), Some(vec![first]));
        }
        let mut capture = Capture::trigger();
        assert_eq!(capture.update(&[HOME, LEFT_UP]), None);
        assert_eq!(capture.update(&[]), Some(vec![HOME, LEFT_UP]));
    }
}
