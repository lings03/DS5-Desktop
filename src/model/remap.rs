//! Editing the remap table: which target every source sends. Sources are the
//! button ids 0-26, the touchpad zones 28-35 (touch, then click) and the stick
//! directions 37-44, see [`super::buttons`].

use super::buttons::{
    BUTTON_DISABLE, DUALSENSE_BUTTON_COUNT, STICK_HOLD_MASK, STICK_THRESHOLD_DEFAULT, STICK_THRESHOLD_OFFSET,
};
use crate::device::protocol::{
    BUTTON_REMAP_COUNT, REMAP_REPORT_SIZE, STICK_MARKER, TOUCHPAD_MARKER, TOUCHPAD_REMAP_SIZE,
};
use crate::shell::Model;

/// The table of 28, 37 or 55 entries that leaves every button alone.
pub fn identity_remap(size: usize) -> Vec<u8> {
    let mut table: Vec<u8> = (0..BUTTON_REMAP_COUNT as u8).collect();
    if size >= TOUCHPAD_REMAP_SIZE {
        table.extend([BUTTON_DISABLE; 8]);
        table.push(TOUCHPAD_MARKER);
    }
    if size >= REMAP_REPORT_SIZE {
        table.extend([BUTTON_DISABLE; 8]);
        table.extend([STICK_THRESHOLD_DEFAULT; 8]);
        table.extend([0, STICK_MARKER]);
    }
    table
}

pub fn is_touch_source(source: u8) -> bool {
    (BUTTON_REMAP_COUNT..TOUCHPAD_REMAP_SIZE - 1).contains(&source.into())
}

pub fn is_stick_source(source: u8) -> bool {
    (TOUCHPAD_REMAP_SIZE..STICK_THRESHOLD_OFFSET).contains(&source.into())
}

/// What `source` sends when it is not remapped.
pub fn default_target(source: u8) -> u8 {
    if source < BUTTON_DISABLE { source } else { BUTTON_DISABLE }
}

/// How many buttons the model has.
pub fn source_count(model: Model) -> u8 {
    match model {
        Model::DualSense => DUALSENSE_BUTTON_COUNT,
        Model::DualSenseEdge => BUTTON_DISABLE,
    }
}

pub fn is_edge_only(button: u8) -> bool {
    (DUALSENSE_BUTTON_COUNT..BUTTON_DISABLE).contains(&button)
}

/// Lets `source` send `target`. Ids that are out of range change nothing.
pub fn set_mapping(table: &mut [u8], source: u8, target: u8) {
    let index = usize::from(source);
    let known = source < BUTTON_DISABLE || is_touch_source(source) || is_stick_source(source);
    if index >= table.len() || !known || target > BUTTON_DISABLE {
        return;
    }
    table[index] = target;
    if is_stick_source(source) && target == BUTTON_DISABLE {
        let direction = index - TOUCHPAD_REMAP_SIZE;
        table[STICK_THRESHOLD_OFFSET + direction] = STICK_THRESHOLD_DEFAULT;
        table[STICK_HOLD_MASK] &= !(1 << direction);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mapping {
    pub source: u8,
    pub target: u8,
}

/// The sources that do not send their default, in source order.
pub fn changed_mappings(table: &[u8]) -> Vec<Mapping> {
    (0..STICK_THRESHOLD_OFFSET as u8)
        .zip(table)
        .filter(|&(source, _)| source < BUTTON_DISABLE || is_touch_source(source) || is_stick_source(source))
        .filter(|&(source, &target)| target != default_target(source))
        .map(|(source, &target)| Mapping { source, target })
        .collect()
}

pub struct TargetGroup {
    /// Locale key.
    pub label: &'static str,
    pub targets: &'static [u8],
}

/// What a source can send, grouped like the controller's layout.
pub fn target_groups(model: Model) -> impl Iterator<Item = &'static TargetGroup> {
    const GROUPS: &[TargetGroup] = &[
        TargetGroup { label: "remap.groups.dpad", targets: &[0, 1, 2, 3, 4, 5, 6, 7] },
        TargetGroup { label: "remap.groups.face", targets: &[11, 10, 9, 8] },
        TargetGroup { label: "remap.groups.shoulders", targets: &[12, 13, 14, 15] },
        TargetGroup { label: "remap.groups.sticks", targets: &[18, 19] },
        TargetGroup { label: "remap.groups.system", targets: &[16, 17, 20, 21, 22] },
        TargetGroup { label: "remap.groups.edge", targets: &[23, 24, 25, 26] },
        TargetGroup { label: "remap.groups.none", targets: &[BUTTON_DISABLE] },
    ];
    GROUPS.iter().filter(move |group| model == Model::DualSenseEdge || !is_edge_only(group.targets[0]))
}

/// A profile saved before the table had all its sections inherits them from
/// the global one. Store them only once they are edited.
pub fn inherit_remap(table: &[u8], global: &[u8]) -> Vec<u8> {
    [table, global.get(table.len()..).unwrap_or_default()].concat()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HotspotShape {
    Round,
    Compact,
    Wide,
    Ps,
    Touchpad,
    Mute,
    Paddle,
    /// One of the sources 0-7: up, then clockwise in steps of 45°. All eight
    /// cover the same square of `span` % of the artwork, centred on the pad.
    /// Each one is clipped to the arm or corner it owns, so they tile the pad
    /// and a click never lands on a neighbour. `arm` is the edge of the arm
    /// strip in % of that square.
    Dpad { span: f32, arm: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hotspot {
    pub source: u8,
    /// Centre, in % of the artwork.
    pub x: f32,
    pub y: f32,
    pub shape: HotspotShape,
}

/// Where the buttons are on the artwork of `model`.
pub fn hotspots(model: Model) -> Vec<Hotspot> {
    use HotspotShape::*;
    type Spot = (u8, f32, f32, HotspotShape);
    const DUALSENSE: &[Spot] = &[
        (8, 77.4, 40.1, Round),
        (9, 83.6, 48.0, Round),
        (10, 89.9, 40.1, Round),
        (11, 83.6, 32.3, Round),
        (12, 17.7, 17.6, Wide),
        (13, 82.4, 17.6, Wide),
        (14, 17.7, 7.2, Wide),
        (15, 82.4, 7.2, Wide),
        (16, 24.2, 25.5, Compact),
        (17, 75.8, 25.5, Compact),
        (18, 31.5, 59.2, Wide),
        (19, 68.3, 59.2, Wide),
        (20, 50.0, 58.0, Ps),
        (21, 50.0, 30.0, Touchpad),
        (22, 50.0, 66.2, Mute),
    ];
    const DUALSENSE_EDGE: &[Spot] = &[
        (8, 71.5, 40.5, Round),
        (9, 78.1, 48.9, Round),
        (10, 84.8, 40.5, Round),
        (11, 78.1, 32.0, Round),
        (12, 21.8, 20.8, Wide),
        (13, 78.3, 20.8, Wide),
        (14, 22.0, 10.5, Wide),
        (15, 78.1, 10.5, Wide),
        (16, 28.6, 27.8, Compact),
        (17, 71.0, 27.8, Compact),
        (18, 35.6, 56.1, Wide),
        (19, 64.4, 56.1, Wide),
        (20, 50.0, 55.5, Ps),
        (21, 50.0, 32.5, Touchpad),
        (22, 50.0, 62.2, Mute),
        (23, 35.6, 70.6, Wide),
        (24, 64.4, 70.6, Wide),
        (25, 32.5, 89.0, Paddle),
        (26, 67.5, 89.0, Paddle),
    ];
    let ((x, y, dpad), spots) = match model {
        Model::DualSense => ((16.0, 40.1, Dpad { span: 20.8, arm: 35.0 }), DUALSENSE),
        Model::DualSenseEdge => ((21.9, 40.4, Dpad { span: 16.6, arm: 34.3 }), DUALSENSE_EDGE),
    };
    (0..8)
        .map(|source| (source, x, y, dpad))
        .chain(spots.iter().copied())
        .map(|(source, x, y, shape)| Hotspot { source, x, y, shape })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::lookup;

    #[test]
    fn set_mapping_ignores_what_is_out_of_range() {
        let identity = identity_remap(28);
        let mut table = identity.clone();
        set_mapping(&mut table, 12, 13);
        assert_eq!(table[12], 13);
        for (source, target) in [(99, 1), (1, 99), (27, 1), (28, 1), (36, 1)] {
            let before = table.clone();
            set_mapping(&mut table, source, target);
            assert_eq!(table, before);
        }
        set_mapping(&mut table, 12, default_target(12));
        assert_eq!(table, identity);
    }

    #[test]
    fn extended_sections_have_their_own_defaults() {
        let mut table = identity_remap(55);
        assert!(crate::device::protocol::remap_report(&table).is_ok() && changed_mappings(&table).is_empty());
        for (index, value) in [(28, 12), (35, 7), (44, 10), (52, 75), (53, 0x81)] {
            table[index] = value;
        }
        assert_eq!(changed_mappings(&table).iter().map(|m| m.source).collect::<Vec<_>>(), [28, 35, 44]);
        let extended = table[28..].to_vec();
        set_mapping(&mut table, 12, 13);
        assert_eq!(table[28..], extended);
        set_mapping(&mut table, 36, 5);
        set_mapping(&mut table, 45, 5);
        assert_eq!(table[28..], extended, "markers and thresholds are no sources");
        set_mapping(&mut table, 44, default_target(44));
        assert_eq!(table[52..], [95, 1, 0xA2], "threshold and hold bit go with the direction");
        set_mapping(&mut table, 28, default_target(28));
        assert_eq!(table[28], BUTTON_DISABLE);
    }

    #[test]
    fn changed_mappings_and_model_specific_sources() {
        let mut table = identity_remap(28);
        set_mapping(&mut table, 25, 9);
        set_mapping(&mut table, 8, BUTTON_DISABLE);
        let expected = [Mapping { source: 8, target: BUTTON_DISABLE }, Mapping { source: 25, target: 9 }];
        assert_eq!(changed_mappings(&table), expected);
        assert_eq!((source_count(Model::DualSense), source_count(Model::DualSenseEdge)), (23, 27));
        assert!(is_edge_only(23) && is_edge_only(26) && !is_edge_only(22) && !is_edge_only(27));
        let targets = |model| {
            let mut all: Vec<u8> = target_groups(model).flat_map(|group| group.targets).copied().collect();
            all.sort_unstable();
            all
        };
        assert_eq!(targets(Model::DualSense), (0..23).chain([27]).collect::<Vec<_>>());
        assert_eq!(targets(Model::DualSenseEdge), (0..28).collect::<Vec<_>>());
        assert!(target_groups(Model::DualSenseEdge).all(|group| lookup(group.label).is_some()));
    }

    #[test]
    fn old_profiles_inherit_new_sections() {
        let mut global = identity_remap(55);
        global[37] = 12;
        let old = identity_remap(28);
        let table = inherit_remap(&old, &global);
        assert_eq!((&table[..28], &table[28..]), (&old[..], &global[28..]));
        assert_eq!(inherit_remap(&global, &old), global);
    }

    #[test]
    fn every_button_has_one_hotspot() {
        for model in [Model::DualSense, Model::DualSenseEdge] {
            let sources: Vec<u8> = hotspots(model).iter().map(|spot| spot.source).collect();
            assert_eq!(sources, (0..source_count(model)).collect::<Vec<_>>());
        }
    }
}
