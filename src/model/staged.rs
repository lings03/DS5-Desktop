//! Staged editing: the user edits a draft; the dongle keeps its values until
//! the draft is applied.

use super::buttons::{ShortcutSlot, Shortcuts, STICK_HOLD_MASK, STICK_THRESHOLD_OFFSET};
use super::config::{Config, ConfigField};
use crate::device::protocol::{SHORTCUT_SLOT_COUNT, TOUCHPAD_REMAP_SIZE};

/// A value that is edited as a draft.
pub trait Stage: Clone {
    /// Names one edit: a setting, a remap source or the index of a slot.
    type Key;

    fn changes(&self, draft: &Self) -> Vec<Self::Key>;

    /// The changes from `self` to `draft`, applied onto another value.
    fn rebase(&self, onto: &Self, draft: &Self) -> Self;
}

/// - `base` is what the dongle holds right now, `None` while it is gone.
/// - `anchor` is the last base the draft was taken from. It survives a
///   disconnect, so edits are not lost when the controller drops for a moment.
/// - When a new base arrives the draft is rebased: what the user changed keeps
///   the user's value, everything else follows the dongle.
#[derive(Debug, Clone, Default)]
pub struct Staged<T> {
    base: Option<T>,
    anchor: Option<T>,
    draft: Option<T>,
}

impl<T: Stage> Staged<T> {
    pub fn new(base: Option<T>) -> Self {
        Self { anchor: base.clone(), draft: base.clone(), base }
    }

    pub fn base(&self) -> Option<&T> {
        self.base.as_ref()
    }

    pub fn draft(&self) -> Option<&T> {
        self.draft.as_ref()
    }

    /// Takes over what the dongle holds, or that it is gone.
    pub fn sync(&mut self, base: Option<T>) {
        let Some(base) = base else {
            self.base = None;
            return;
        };
        *self = match (&self.anchor, &self.draft) {
            (Some(anchor), Some(draft)) => {
                Self { draft: Some(anchor.rebase(&base, draft)), anchor: Some(base.clone()), base: Some(base) }
            }
            _ => Self::new(Some(base)),
        };
    }

    /// Does nothing before the dongle was ever read.
    pub fn edit(&mut self, change: impl FnOnce(&mut T)) {
        if let Some(draft) = &mut self.draft {
            change(draft);
        }
    }

    pub fn discard(&mut self) {
        self.draft.clone_from(&self.anchor);
    }

    pub fn changed(&self) -> Vec<T::Key> {
        match (&self.anchor, &self.draft) {
            (Some(anchor), Some(draft)) => anchor.changes(draft),
            _ => Vec::new(),
        }
    }

    pub fn dirty(&self) -> bool {
        !self.changed().is_empty()
    }

    /// The dongle is there, so the draft can be edited and applied.
    pub fn editable(&self) -> bool {
        self.base.is_some()
    }
}

impl Stage for Config {
    type Key = ConfigField;

    fn changes(&self, draft: &Self) -> Vec<ConfigField> {
        Config::changes(self, draft)
    }

    fn rebase(&self, onto: &Self, draft: &Self) -> Self {
        let mut next = *onto;
        for field in Config::changes(self, draft) {
            next.copy_field(draft, field);
        }
        // An unsaved edit must not turn into a capability of older firmware.
        next.speaker_scale = onto.speaker_scale.and(next.speaker_scale);
        next.lightbar_battery = onto.lightbar_battery.and(next.lightbar_battery);
        next
    }
}

/// The remap table. A stick direction with its target, threshold and hold bit
/// is one edit, named by its source.
impl Stage for Vec<u8> {
    type Key = u8;

    fn changes(&self, draft: &Self) -> Vec<u8> {
        let mut sources = Vec::new();
        for index in (0..self.len().max(draft.len())).filter(|&index| self.get(index) != draft.get(index)) {
            let changed = match index {
                STICK_HOLD_MASK => {
                    let bit = |table: &Self, bit: usize| table.get(index).is_some_and(|mask| mask & (1 << bit) != 0);
                    let directions = (0..8).filter(|&at| bit(self, at) != bit(draft, at));
                    directions.map(|at| TOUCHPAD_REMAP_SIZE + at).collect()
                }
                STICK_THRESHOLD_OFFSET..STICK_HOLD_MASK => vec![TOUCHPAD_REMAP_SIZE + index - STICK_THRESHOLD_OFFSET],
                _ => vec![index],
            };
            for source in changed {
                if !sources.contains(&(source as u8)) {
                    sources.push(source as u8);
                }
            }
        }
        sources
    }

    fn rebase(&self, onto: &Self, draft: &Self) -> Self {
        let mut next = onto.clone();
        for ((next, from), draft) in next.iter_mut().zip(self).zip(draft) {
            if from != draft {
                *next = *draft;
            }
        }
        if let (Some(from), Some(onto), Some(draft)) =
            (self.get(STICK_HOLD_MASK), onto.get(STICK_HOLD_MASK), draft.get(STICK_HOLD_MASK))
        {
            let edited = from ^ draft;
            next[STICK_HOLD_MASK] = (onto & !edited) | (draft & edited);
        }
        next
    }
}

impl Stage for Shortcuts {
    type Key = usize;

    fn changes(&self, draft: &Self) -> Vec<usize> {
        (0..SHORTCUT_SLOT_COUNT).filter(|&slot| self[slot] != draft[slot]).collect()
    }

    fn rebase(&self, onto: &Self, draft: &Self) -> Self {
        std::array::from_fn::<ShortcutSlot, SHORTCUT_SLOT_COUNT, _>(|slot| {
            if self[slot] == draft[slot] { onto[slot] } else { draft[slot] }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::config::{PacketMode, PollingRate};
    use crate::model::remap::identity_remap;

    fn edited(change: impl FnOnce(&mut Config)) -> Staged<Config> {
        let mut staged = Staged::new(Some(Config::default()));
        staged.edit(change);
        staged
    }

    #[test]
    fn reconnecting_to_older_firmware_drops_only_the_unsupported_edits() {
        let mut staged = edited(|config| {
            config.lightbar_battery = Some(false);
            config.player_light_battery = true;
        });
        staged.sync(Some(Config { lightbar_battery: None, ..Config::default() }));
        assert_eq!(staged.draft().unwrap().lightbar_battery, None);
        assert_eq!(staged.changed(), [ConfigField::PlayerLightBattery]);

        let mut staged = edited(|config| {
            config.speaker_scale = Some(30);
            config.speaker_gain = 1;
        });
        staged.sync(Some(Config { speaker_scale: None, ..Config::default() }));
        assert_eq!(staged.draft().unwrap().speaker_scale, None);
        assert_eq!(staged.changed(), [ConfigField::SpeakerGain]);
    }

    #[test]
    fn edits_change_the_draft_only_and_can_be_discarded() {
        let mut staged = edited(|config| {
            config.packet_mode = PacketMode::Single;
            config.enable_keyboard = true;
        });
        assert_eq!(staged.base(), Some(&Config::default()));
        assert_eq!(staged.changed(), [ConfigField::EnableKeyboard, ConfigField::PacketMode]);
        assert!(staged.dirty() && staged.editable());
        staged.discard();
        assert!(!staged.dirty());
        assert_eq!(staged.draft(), Some(&Config::default()));
    }

    #[test]
    fn a_new_device_value_is_rebased_under_the_edits() {
        let mut staged = edited(|config| config.inactive_time = 5);
        staged.sync(Some(Config { haptics_gain: 1.5, ..Config::default() }));
        assert_eq!(staged.draft(), Some(&Config { haptics_gain: 1.5, inactive_time: 5, ..Config::default() }));
        assert_eq!(staged.changed(), [ConfigField::InactiveTime]);
    }

    #[test]
    fn a_save_clears_what_the_firmware_kept() {
        let change = |config: &mut Config| {
            config.sleep_on_dock = true;
            config.polling_rate_mode = PollingRate::Hz1000;
        };
        let mut staged = edited(change);
        staged.sync(staged.draft().copied());
        assert!(!staged.dirty());

        // Older firmware stored the polling rate but dropped sleep_on_dock.
        let mut staged = edited(change);
        staged.sync(Some(Config { polling_rate_mode: PollingRate::Hz1000, ..Config::default() }));
        assert_eq!(staged.changed(), [ConfigField::SleepOnDock]);
    }

    #[test]
    fn edits_survive_a_disconnect_and_are_rebased_on_reconnect() {
        let mut staged = edited(|config| config.trigger_reduce = 4);
        staged.sync(None);
        assert_eq!((staged.base(), staged.editable()), (None, false));
        assert_eq!(staged.changed(), [ConfigField::TriggerReduce]);
        staged.sync(Some(Config { speaker_gain: 5, ..Config::default() }));
        assert_eq!(staged.draft(), Some(&Config { speaker_gain: 5, trigger_reduce: 4, ..Config::default() }));
    }

    #[test]
    fn nothing_can_be_edited_before_the_dongle_was_read() {
        let mut staged = Staged::<Config>::default();
        staged.edit(|config| config.speaker_gain = 1);
        assert_eq!((staged.draft(), staged.dirty()), (None, false));
        staged.sync(Some(Config::default()));
        assert_eq!(staged.draft(), Some(&Config::default()));
    }

    #[test]
    fn haptics_gain_compares_with_float_tolerance() {
        let mut staged = Staged::new(Some(Config { haptics_gain: 1.25, ..Config::default() }));
        staged.edit(|config| config.haptics_gain = 1.250_000_1);
        assert!(!staged.dirty());
    }

    #[test]
    fn stick_edits_count_once_per_direction_and_keep_other_hold_bits() {
        let base = identity_remap(55);
        let mut staged = Staged::new(Some(base.clone()));
        staged.edit(|table| {
            table[37] = 12;
            table[45] = 50;
            table[53] = 1;
        });
        assert_eq!(staged.changed(), [37]);
        let mut current = base;
        current[53] = 0x80;
        staged.sync(Some(current));
        assert_eq!(staged.draft().unwrap()[53], 0x81);
        assert_eq!(staged.changed(), [37]);
    }

    #[test]
    fn remap_changes_count_per_source_and_rebase_per_entry() {
        let mut staged = Staged::new(Some(identity_remap(28)));
        staged.edit(|table| {
            table[12] = 13;
            table[25] = 27;
        });
        assert_eq!(staged.changed(), [12, 25]);
        let mut current = identity_remap(55);
        current[8] = 9;
        staged.sync(Some(current));
        let draft = staged.draft().unwrap();
        assert_eq!((draft.len(), draft[8], draft[12]), (55, 9, 13), "newer firmware brings its sections");
        assert_eq!(staged.changed(), [12, 25]);
    }

    #[test]
    fn shortcuts_change_per_slot() {
        let mut staged = Staged::new(Some(Shortcuts::default()));
        staged.edit(|slots| slots[3] = ShortcutSlot::STARTER);
        assert_eq!(staged.changed(), [3]);
        let mut current = Shortcuts::default();
        current[0] = ShortcutSlot::STARTER.with_key(0x04);
        staged.sync(Some(current));
        assert_eq!(staged.draft().unwrap()[0], current[0]);
        assert_eq!(staged.changed(), [3]);
    }
}
