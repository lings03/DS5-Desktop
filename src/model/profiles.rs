//! Editing game profiles: the draft of one, checks before it is saved, and
//! what the state of the engine means for it.

use std::hash::{BuildHasher, RandomState};

use rust_i18n::t;

use super::buttons::{ShortcutSlot, Shortcuts};
use super::remap::{changed_mappings, identity_remap};
use crate::device::protocol::BUTTON_REMAP_COUNT;
use crate::i18n::Text;
use crate::profiles::engine::{EngineState, FirmwareSupport};
use crate::profiles::matching::ExePattern;
use crate::profiles::store::{Identity, Profile, ProfileConfig, MAX_EXECUTABLES, MAX_NAME_LEN};
use crate::profiles::watcher::RunningApp;
use crate::shell::Model;

/// The model a profile emulates, `None` for the controller's own.
pub fn emulated_model(identity: Identity) -> Option<Model> {
    identity.wants_edge().map(|edge| if edge { Model::DualSenseEdge } else { Model::DualSense })
}

/// A slot that does not have its seven bytes reads as empty. An invalid one is
/// kept, so that the editor can show its problem.
fn slots_from_bytes(bytes: &[Vec<u8>]) -> Shortcuts {
    std::array::from_fn(|index| {
        let slot = bytes.get(index).and_then(|slot| slot.as_slice().try_into().ok());
        slot.map_or(ShortcutSlot::DISABLED, ShortcutSlot::from_bytes)
    })
}

fn slots_to_bytes(slots: &Shortcuts) -> Vec<Vec<u8>> {
    slots.iter().map(|slot| slot.to_bytes().to_vec()).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftField {
    Name,
    Enabled,
    Executables,
    Identity,
    Remap,
    Shortcuts,
}

/// A profile while it is edited.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileDraft {
    pub id: String,
    /// Not in the saved document yet.
    pub is_new: bool,
    pub name: String,
    pub enabled: bool,
    pub executables: Vec<String>,
    pub identity: Identity,
    /// `None` uses the global table.
    pub remap: Option<Vec<u8>>,
    /// `None` uses the global shortcuts.
    pub shortcuts: Option<Shortcuts>,
    // The own tables while the global ones are selected, so that switching back
    // and forth does not lose them. Never saved.
    unused_remap: Option<Vec<u8>>,
    unused_shortcuts: Option<Shortcuts>,
}

impl ProfileDraft {
    pub fn new(id: String) -> Self {
        Self {
            id,
            is_new: true,
            name: String::new(),
            enabled: true,
            executables: Vec::new(),
            identity: Identity::Native,
            remap: None,
            shortcuts: None,
            unused_remap: None,
            unused_shortcuts: None,
        }
    }

    pub fn from_profile(profile: &Profile) -> Self {
        Self {
            is_new: false,
            name: profile.name.clone(),
            enabled: profile.enabled,
            executables: profile.executables.clone(),
            identity: profile.identity,
            remap: profile.remap.clone(),
            shortcuts: profile.shortcuts.as_deref().map(slots_from_bytes),
            ..Self::new(profile.id.clone())
        }
    }

    /// Continues with what was stored, and still knows the unused tables.
    pub fn saved_as(&mut self, profile: &Profile) {
        *self = Self {
            unused_remap: self.unused_remap.take(),
            unused_shortcuts: self.unused_shortcuts.take(),
            ..Self::from_profile(profile)
        };
    }

    pub fn to_profile(&self) -> Profile {
        Profile {
            id: self.id.clone(),
            name: self.name.trim().into(),
            enabled: self.enabled,
            executables: self.programs().map(Into::into).collect(),
            identity: self.identity,
            remap: self.remap.clone(),
            shortcuts: self.shortcuts.as_ref().map(slots_to_bytes),
        }
    }

    fn programs(&self) -> impl Iterator<Item = &str> {
        self.executables.iter().map(|entry| entry.trim()).filter(|entry| !entry.is_empty())
    }

    /// What differs from the saved profile: everything for a new one.
    pub fn changes(&self, saved: Option<&Profile>) -> Vec<DraftField> {
        use DraftField::*;
        let fields = [Name, Enabled, Executables, Identity, Remap, Shortcuts];
        let Some(saved) = saved.filter(|_| !self.is_new) else { return fields.into() };
        let next = self.to_profile();
        let changed = |field: &DraftField| match field {
            Name => next.name != saved.name,
            Enabled => next.enabled != saved.enabled,
            Executables => next.executables != saved.executables,
            Identity => next.identity != saved.identity,
            Remap => next.remap != saved.remap,
            // An empty slot that was written differently is no edit.
            Shortcuts => self.shortcuts != saved.shortcuts.as_deref().map(slots_from_bytes),
        };
        fields.into_iter().filter(changed).collect()
    }

    pub fn dirty(&self, config: &ProfileConfig) -> bool {
        !self.changes(config.profiles.iter().find(|profile| profile.id == self.id)).is_empty()
    }

    /// Switches between an own table and the global one. An own table starts
    /// from the global one, while a dongle is connected.
    pub fn use_own_remap(&mut self, own: bool, global: Option<&[u8]>) {
        if own && self.remap.is_none() {
            let start = || match global {
                Some(table) if table.len() >= BUTTON_REMAP_COUNT => table.to_vec(),
                _ => identity_remap(BUTTON_REMAP_COUNT),
            };
            self.remap = Some(self.unused_remap.take().unwrap_or_else(start));
        } else if !own && self.remap.is_some() {
            self.unused_remap = self.remap.take();
        }
    }

    pub fn use_own_shortcuts(&mut self, own: bool, global: Option<&Shortcuts>) {
        if own && self.shortcuts.is_none() {
            self.shortcuts = self.unused_shortcuts.take().or(global.copied()).or(Some(Shortcuts::default()));
        } else if !own && self.shortcuts.is_some() {
            self.unused_shortcuts = self.shortcuts.take();
        }
    }

    pub fn issues(&self) -> Vec<DraftIssue> {
        let mut issues = Vec::new();
        match self.name.trim().chars().count() {
            0 => issues.push(DraftIssue::NameEmpty),
            1..=MAX_NAME_LEN => {}
            _ => issues.push(DraftIssue::NameTooLong),
        }
        issues.extend(self.programs().filter(|entry| !is_exe(entry)).map(|entry| DraftIssue::NoExe(entry.into())));
        match self.programs().count() {
            0 => issues.push(DraftIssue::NoExecutables),
            1..=MAX_EXECUTABLES => {}
            _ => issues.push(DraftIssue::TooManyExecutables),
        }
        if self.shortcuts.iter().flatten().any(|slot| slot.problem().is_some()) {
            issues.push(DraftIssue::ShortcutsIncomplete);
        }
        if self.identity == Identity::Native && self.remap.is_none() && self.shortcuts.is_none() {
            issues.push(DraftIssue::DoesNothing);
        }
        issues
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftIssue {
    NameEmpty,
    NameTooLong,
    /// An entry that does not end in `.exe`.
    NoExe(String),
    NoExecutables,
    TooManyExecutables,
    ShortcutsIncomplete,
    DoesNothing,
}

impl DraftIssue {
    /// `None` for the profile as a whole.
    pub fn field(&self) -> Option<DraftField> {
        match self {
            Self::NameEmpty | Self::NameTooLong => Some(DraftField::Name),
            Self::NoExe(_) | Self::NoExecutables | Self::TooManyExecutables => Some(DraftField::Executables),
            Self::ShortcutsIncomplete => Some(DraftField::Shortcuts),
            Self::DoesNothing => None,
        }
    }

    /// The rest are only hints.
    pub fn blocks_saving(&self) -> bool {
        !matches!(self, Self::NoExecutables | Self::DoesNothing)
    }

    pub fn message(&self) -> Text {
        match self {
            Self::NameEmpty => t!("profiles.issues.nameEmpty"),
            Self::NameTooLong => t!("profiles.issues.nameTooLong", max = MAX_NAME_LEN),
            Self::NoExe(entry) => t!("profiles.issues.exeExtension", entry = entry),
            Self::NoExecutables => t!("profiles.issues.noExecutables"),
            Self::TooManyExecutables => t!("profiles.issues.tooManyExecutables", max = MAX_EXECUTABLES),
            Self::ShortcutsIncomplete => t!("profiles.issues.shortcutsIncomplete"),
            Self::DoesNothing => t!("profiles.issues.doesNothing"),
        }
    }
}

// Programs. `crate::profiles::matching` decides what is a name and what a path.

fn is_exe(entry: &str) -> bool {
    entry.len() >= 4 && entry.as_bytes()[entry.len() - 4..].eq_ignore_ascii_case(b".exe")
}

pub fn executable_file_name(entry: &str) -> &str {
    let entry = entry.trim();
    entry.rsplit(['\\', '/']).next().filter(|name| !name.is_empty()).unwrap_or(entry)
}

/// Adds a program, without quotes around a pasted path. False if it is empty
/// or already listed.
pub fn add_executable(list: &mut Vec<String>, entry: &str) -> bool {
    let entry = entry.trim();
    let entry = entry.strip_prefix('"').and_then(|entry| entry.strip_suffix('"')).unwrap_or(entry).trim();
    let pattern = ExePattern::parse(entry);
    if entry.is_empty() || list.iter().any(|listed| ExePattern::parse(listed) == pattern) {
        return false;
    }
    list.push(entry.into());
    true
}

/// A profile name from a window title. "Document - App" names the app last, so
/// that part is used; without a title, the file name without ".exe".
pub fn name_from_title(title: &str, exe_name: &str) -> String {
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, separator) in title.match_indices(['-', '–', '—', '|']) {
        let end = at + separator.len();
        if title[..at].ends_with(char::is_whitespace) && title[end..].starts_with(char::is_whitespace) {
            parts.push(title[start..at].trim());
            start = end;
        }
    }
    parts.push(title[start..].trim());
    let name = parts.into_iter().rfind(|part| !part.is_empty()).unwrap_or_else(|| {
        let name = executable_file_name(exe_name);
        if is_exe(name) { &name[..name.len() - 4] } else { name }
    });
    name.chars().take(MAX_NAME_LEN).collect()
}

pub fn filter_apps<'a>(apps: &'a [RunningApp], query: &str) -> Vec<&'a RunningApp> {
    let query = query.trim().to_lowercase();
    let matches = |text: &str| text.to_lowercase().contains(&query);
    apps.iter()
        .filter(|app| matches(&app.exe_name) || matches(&app.title) || app.path.as_deref().is_some_and(matches))
        .collect()
}

/// One problem from the message `Profiles::set_config` rejects a document with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendIssue {
    /// Index in the document that was sent, `None` for the document itself.
    pub profile: Option<usize>,
    pub field: Option<DraftField>,
    /// The program the problem is about, when it names one.
    pub entry: Option<String>,
    /// Technical, in English.
    pub message: String,
}

/// Splits `profiles[2] ("Elden Ring"): remap[5] = 30 exceeds 27; ...`.
pub fn parse_backend_issues(message: &str) -> Vec<BackendIssue> {
    let mut issues = Vec::new();
    let mut start = 0;
    let ends = message.match_indices("; ").map(|(at, _)| at).filter(|at| starts_issue(&message[at + 2..]));
    for end in ends.chain([message.len()]) {
        let part = message[start..end].trim();
        if !part.is_empty() {
            issues.push(parse_issue(part));
        }
        start = end + 2;
    }
    issues
}

fn starts_issue(text: &str) -> bool {
    text.starts_with("exitGraceSeconds ")
        || text.starts_with("version ")
        || number(text).is_some_and(|(_, rest)| rest.starts_with(" profiles "))
        || profile_index(text).is_some()
}

fn parse_issue(text: &str) -> BackendIssue {
    let problem = profile_index(text).and_then(|(index, rest)| {
        let rest = match rest.strip_prefix(" (") {
            Some(name) => quoted(name)?.1.strip_prefix(')')?,
            None => rest,
        };
        Some((index, rest.strip_prefix(": ")?))
    });
    let Some((index, problem)) = problem else {
        return BackendIssue { profile: None, field: None, entry: None, message: text.into() };
    };
    let executable = problem
        .strip_prefix("executable ")
        .and_then(quoted)
        .and_then(|(entry, rest)| Some((entry, rest.strip_prefix(": ")?)));
    if let Some((entry, message)) = executable {
        let field = Some(DraftField::Executables);
        return BackendIssue { profile: Some(index), field, entry: Some(entry), message: message.into() };
    }
    let field = match problem.split(|c: char| !c.is_ascii_alphanumeric()).next() {
        Some("name") => Some(DraftField::Name),
        Some("remap") => Some(DraftField::Remap),
        Some("shortcuts") => Some(DraftField::Shortcuts),
        _ if number(problem).is_some_and(|(_, rest)| rest.starts_with(" executables ")) => {
            Some(DraftField::Executables)
        }
        _ => None,
    };
    BackendIssue { profile: Some(index), field, entry: None, message: problem.into() }
}

/// The number `text` starts with, and the rest.
fn number(text: &str) -> Option<(usize, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

fn profile_index(text: &str) -> Option<(usize, &str)> {
    let (index, rest) = number(text.strip_prefix("profiles[")?)?;
    Some((index, rest.strip_prefix(']')?))
}

/// The string literal `text` starts with, and the rest.
fn quoted(text: &str) -> Option<(String, &str)> {
    let text = text.strip_prefix('"')?;
    let mut value = String::new();
    let mut chars = text.char_indices();
    while let Some((at, char)) = chars.next() {
        match char {
            '"' => return Some((value, &text[at + 1..])),
            '\\' => match chars.next()?.1 {
                escaped @ ('"' | '\\') => value.push(escaped),
                other => value.extend(['\\', other]),
            },
            char => value.push(char),
        }
    }
    None
}

// The list, in priority order.

/// Moves a profile by `delta` places, unless that is out of range.
pub fn move_profile(profiles: &mut [Profile], index: usize, delta: isize) {
    let Some(target) = index.checked_add_signed(delta).filter(|&target| target < profiles.len()) else { return };
    if index < target {
        profiles[index..=target].rotate_left(1);
    } else if index < profiles.len() {
        profiles[target..=index].rotate_right(1);
    }
}

/// Puts a copy right below the original.
pub fn duplicate_profile(profiles: &mut Vec<Profile>, index: usize) {
    let Some(original) = profiles.get(index) else { return };
    let name = t!("profiles.list.copyName", name = original.name);
    let copy = Profile {
        id: new_profile_id(profiles),
        name: name.chars().take(MAX_NAME_LEN).collect(),
        ..original.clone()
    };
    profiles.insert(index + 1, copy);
}

/// Replaces the profile with the same id, or appends a new one. Returns its index.
pub fn upsert_profile(profiles: &mut Vec<Profile>, profile: Profile) -> usize {
    match profiles.iter().position(|existing| existing.id == profile.id) {
        Some(index) => {
            profiles[index] = profile;
            index
        }
        None => {
            profiles.push(profile);
            profiles.len() - 1
        }
    }
}

pub fn new_profile_id(existing: &[Profile]) -> String {
    loop {
        // The standard library has no other source of random numbers.
        let id = format!("p-{:016x}", RandomState::new().hash_one(0));
        if !existing.iter().any(|profile| profile.id == id) {
            return id;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileSummary {
    pub identity: Option<Model>,
    /// Sources that send something else, `None` for the global table.
    pub remap_changes: Option<usize>,
    /// Slots in use, `None` for the global shortcuts.
    pub shortcut_slots: Option<usize>,
}

pub fn summarize(profile: &Profile) -> ProfileSummary {
    let used = |slots: &[Vec<u8>]| slots_from_bytes(slots).iter().filter(|slot| !slot.is_disabled()).count();
    ProfileSummary {
        identity: emulated_model(profile.identity),
        remap_changes: profile.remap.as_deref().map(|table| changed_mappings(table).len()),
        shortcut_slots: profile.shortcuts.as_deref().map(used),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveBadge {
    /// Its game runs and the PC sees this model.
    Emulating(Model),
    /// Its game runs; the controller is that model anyway, or not known yet.
    Running,
    /// The game ended; the identity is held for the exit grace.
    Lingering,
    /// Its buttons or shortcuts are in use, as its game is in front.
    Mapping,
}

pub fn live_badges(state: &EngineState, id: &str) -> Vec<LiveBadge> {
    // Firmware without runtime profiles applies nothing, so nothing is live.
    if !state.enabled || state.paused || state.firmware == FirmwareSupport::Unsupported {
        return Vec::new();
    }
    let mut badges = Vec::new();
    if state.identity_profile_id.as_deref() == Some(id) {
        badges.push(match state.desired.identity.and_then(emulated_model) {
            _ if state.identity_lingering => LiveBadge::Lingering,
            Some(model) => LiveBadge::Emulating(model),
            None => LiveBadge::Running,
        });
    }
    if state.mapping_profile_id.as_deref() == Some(id) && (state.desired.remap || state.desired.shortcuts) {
        badges.push(LiveBadge::Mapping);
    }
    badges
}

/// The controller's own model changes nothing.
pub fn identity_is_no_op(identity: Identity, controller: Option<Model>) -> bool {
    controller.is_some() && emulated_model(identity) == controller
}

/// The table the dongle applies to input reports because of a profile, or
/// `None` when the stored one applies. Also when the engine is about to clear
/// it and its content is not known.
pub fn active_overlay_remap<'a>(state: &EngineState, config: &'a ProfileConfig) -> Option<&'a Vec<u8>> {
    let id = state.mapping_profile_id.as_ref().filter(|_| state.applied.remap && state.desired.remap)?;
    let profile = config.profiles.iter().find(|profile| profile.id == *id)?;
    profile.remap.as_ref().filter(|table| table.len() >= BUTTON_REMAP_COUNT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingPart {
    Remap,
    Shortcuts,
}

/// Id and name of the profile whose table replaces the global one right now.
pub fn overriding_profile(state: &EngineState, part: MappingPart) -> Option<(&str, &str)> {
    let applied = match part {
        MappingPart::Remap => state.applied.remap,
        MappingPart::Shortcuts => state.applied.shortcuts,
    };
    let id = state.mapping_profile_id.as_deref().filter(|_| applied)?;
    Some((id, state.mapping_profile_name.as_deref().unwrap_or(id)))
}

/// The choices for the exit grace in seconds, with an unusual stored one.
pub fn exit_grace_options(current: u32) -> Vec<u32> {
    let mut options = vec![0, 5, 10, 15, 30, 60, 120, 300, 600];
    if let Err(at) = options.binary_search(&current) {
        options.insert(at, current);
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::input::resolve_physical_button;
    use crate::profiles::engine::OverlayParts;
    use crate::profiles::store::{normalize, MAX_ID_LEN};

    const PS: ShortcutSlot = ShortcutSlot::STARTER;
    const PS_BYTES: [u8; 7] = [20, 0xFD, 0, 0x08, 0x0A, 0, 0];
    const EMPTY: [u8; 7] = [0xFF, 0xFF, 0, 0, 0, 0, 0];

    fn profile(id: &str) -> Profile {
        Profile {
            id: id.into(),
            name: format!("Game {id}"),
            enabled: true,
            executables: vec![format!("{id}.exe")],
            identity: Identity::Native,
            remap: None,
            shortcuts: None,
        }
    }

    fn swapped() -> Vec<u8> {
        let mut table = identity_remap(28);
        table.swap(12, 14);
        table
    }

    fn slot_bytes(index: usize) -> Vec<Vec<u8>> {
        let mut slots = vec![EMPTY.to_vec(); 9];
        slots[index] = PS_BYTES.to_vec();
        slots
    }

    fn engine() -> EngineState {
        EngineState {
            enabled: true,
            paused: false,
            suspended: None,
            firmware: FirmwareSupport::Supported,
            device_present: true,
            controller: Some(Identity::DualsenseEdge),
            identity_profile_id: None,
            identity_profile_name: None,
            identity_lingering: false,
            mapping_profile_id: None,
            mapping_profile_name: None,
            foreground: None,
            desired: OverlayParts::default(),
            applied: OverlayParts::default(),
        }
    }

    #[test]
    fn a_draft_keeps_every_field() {
        let original = Profile {
            identity: Identity::Dualsense,
            remap: Some(swapped()),
            shortcuts: Some(slot_bytes(2)),
            enabled: false,
            ..profile("a")
        };
        let draft = ProfileDraft::from_profile(&original);
        assert_eq!((draft.is_new, draft.shortcuts.unwrap()[2]), (false, PS));
        assert_eq!(draft.to_profile(), original);
        assert_eq!(draft.changes(Some(&original)), []);
        // An empty slot written differently elsewhere is not an edit.
        let mut loose = original;
        loose.shortcuts.as_mut().unwrap()[0] = vec![0xFF, 0, 0, 0, 0, 0, 0];
        assert_eq!(ProfileDraft::from_profile(&loose).changes(Some(&loose)), []);
    }

    #[test]
    fn slots_without_seven_bytes_are_empty_and_invalid_ones_are_kept() {
        let bytes = [vec![0xFF, 1, 2, 3, 4, 5, 6], vec![1, 2], vec![20, 0xFD, 9, 1, 2, 3, 4]];
        let slots = slots_from_bytes(&bytes);
        assert_eq!(slots[..2], [ShortcutSlot::DISABLED; 2]);
        let written = slots_to_bytes(&slots);
        assert_eq!((written.len(), &written[2], &written[0]), (9, &bytes[2], &EMPTY.to_vec()));
    }

    #[test]
    fn changes_are_reported_per_field() {
        let saved = profile("a");
        let mut draft = ProfileDraft::from_profile(&saved);
        draft.name = "  Game a  ".into();
        assert_eq!(draft.changes(Some(&saved)), []);
        draft.identity = Identity::Dualsense;
        draft.executables = vec!["b.exe".into()];
        assert_eq!(draft.changes(Some(&saved)), [DraftField::Executables, DraftField::Identity]);
        assert_eq!(ProfileDraft::new("n".into()).changes(None).len(), 6, "a new profile is always an edit");
        let config = ProfileConfig { profiles: vec![saved.clone()], ..Default::default() };
        assert!(draft.dirty(&config) && !ProfileDraft::from_profile(&saved).dirty(&config));
    }

    #[test]
    fn switching_to_the_global_table_keeps_the_own_one_aside() {
        let mut global = identity_remap(28);
        global[9] = 10;
        let mut draft = ProfileDraft::new("x".into());
        draft.use_own_remap(true, Some(&global));
        assert_eq!(draft.remap.as_ref(), Some(&global));
        draft.remap = Some(swapped());
        draft.use_own_remap(false, None);
        assert_eq!((&draft.remap, draft.to_profile().remap), (&None, None));
        let stored = draft.to_profile();
        draft.saved_as(&stored);
        assert!(!draft.is_new);
        draft.use_own_remap(true, Some(&global));
        assert_eq!(draft.remap, Some(swapped()), "also after a save");
        draft.use_own_remap(true, Some(&global));
        assert_eq!(draft.remap, Some(swapped()));

        let mut slots = Shortcuts::default();
        slots[0] = PS;
        draft.use_own_shortcuts(true, Some(&slots));
        assert_eq!(draft.shortcuts, Some(slots));
        draft.use_own_shortcuts(false, None);
        draft.use_own_shortcuts(true, None);
        assert_eq!(draft.shortcuts, Some(slots));
    }

    #[test]
    fn own_tables_start_empty_without_a_dongle() {
        let mut draft = ProfileDraft::new("x".into());
        draft.use_own_remap(true, None);
        draft.use_own_shortcuts(true, None);
        assert_eq!((draft.remap, draft.shortcuts), (Some(identity_remap(28)), Some(Shortcuts::default())));
    }

    #[test]
    fn name_extension_and_shortcut_slots_block_saving() {
        let mut draft = ProfileDraft::new("x".into());
        draft.executables = vec!["game".into(), " ok.EXE ".into(), "  ".into()];
        draft.shortcuts = Some([ShortcutSlot { payload: [0; 3], ..PS }; 9]);
        let expected = [DraftIssue::NameEmpty, DraftIssue::NoExe("game".into()), DraftIssue::ShortcutsIncomplete];
        assert_eq!(draft.issues(), expected);
        assert!(draft.issues().iter().all(DraftIssue::blocks_saving));
        assert_eq!(expected[1].field(), Some(DraftField::Executables));
        assert_eq!(expected[1].message(), "“game” does not end in .exe. Add the extension, as in game.exe.");

        draft.name = "é".repeat(MAX_NAME_LEN);
        draft.shortcuts = None;
        draft.identity = Identity::Dualsense;
        draft.executables = vec!["a.exe".into(); MAX_EXECUTABLES + 1];
        assert_eq!(draft.issues(), [DraftIssue::TooManyExecutables]);
        draft.name.push('x');
        assert_eq!(draft.issues()[0].message(), "The name can have at most 128 characters.");
    }

    #[test]
    fn no_program_and_no_effect_are_hints() {
        let draft = ProfileDraft { name: "Game".into(), ..ProfileDraft::new("x".into()) };
        assert_eq!(draft.issues(), [DraftIssue::NoExecutables, DraftIssue::DoesNothing]);
        assert!(!draft.issues().iter().any(DraftIssue::blocks_saving));
    }

    #[test]
    fn adding_a_program_trims_strips_quotes_and_refuses_duplicates() {
        let mut list = Vec::new();
        assert!(add_executable(&mut list, r#"  "C:\Games\a.exe" "#));
        assert!(add_executable(&mut list, "EldenRing.exe"));
        for entry in ["eldenring.EXE", "c:/games/A.exe", "   ", "\"\""] {
            assert!(!add_executable(&mut list, entry), "{entry}");
        }
        assert_eq!(list, [r"C:\Games\a.exe", "EldenRing.exe"]);
        assert_eq!(executable_file_name(r"C:\Games\Elden Ring\eldenring.exe"), "eldenring.exe");
        assert_eq!(executable_file_name("D:/Games/x.exe"), "x.exe");
        assert_eq!(executable_file_name(r"C:\Games\"), r"C:\Games\");
    }

    #[test]
    fn a_name_from_a_window_title() {
        for (title, exe, name) in [
            ("ELDEN RING™", "eldenring.exe", "ELDEN RING™"),
            ("Untitled-1 @ 66.7% (RGB/8) - Adobe Photoshop", "Photoshop.exe", "Adobe Photoshop"),
            ("Chapter 1 — Notes | Game – Title", "x.exe", "Title"),
            ("Loading - ", "x.exe", "Loading"),
            ("", r"C:\x\Hollow Knight.exe", "Hollow Knight"),
            ("  ", "tool.bin", "tool.bin"),
        ] {
            assert_eq!(name_from_title(title, exe), name, "{title}");
        }
        assert_eq!(name_from_title(&"é".repeat(200), "x.exe").chars().count(), MAX_NAME_LEN);
    }

    #[test]
    fn running_apps_filter_on_title_file_name_and_path() {
        let app = |exe_name: &str, title: &str, path: Option<&str>| RunningApp {
            exe_name: exe_name.into(),
            title: title.into(),
            path: path.map(Into::into),
        };
        let apps = [
            app("eldenring.exe", "ELDEN RING™", Some(r"C:\Steam\eldenring.exe")),
            app("chrome.exe", "Patch notes", None),
        ];
        let found = |query| filter_apps(&apps, query).iter().map(|app| app.exe_name.as_str()).collect::<Vec<_>>();
        assert_eq!(found(" ").len(), 2);
        assert_eq!((found("ring"), found("STEAM")), (vec!["eldenring.exe"], vec!["eldenring.exe"]));
        assert_eq!(found("patch"), ["chrome.exe"]);
    }

    fn issue(profile: Option<usize>, field: Option<DraftField>, entry: Option<&str>, message: &str) -> BackendIssue {
        BackendIssue { profile, field, entry: entry.map(Into::into), message: message.into() }
    }

    #[test]
    fn splits_a_rejection_into_its_entries() {
        let message = "profiles[2] (\"Elden Ring\"): remap[5] = 30 exceeds 27; profiles[0]: name is empty; \
                       profiles[1] (\"Odd; name\"): executable \"ga*me.exe\": contains characters that are not valid \
                       in a file name; exitGraceSeconds 9999 exceeds 600";
        let expected = [
            issue(Some(2), Some(DraftField::Remap), None, "remap[5] = 30 exceeds 27"),
            issue(Some(0), Some(DraftField::Name), None, "name is empty"),
            issue(
                Some(1),
                Some(DraftField::Executables),
                Some("ga*me.exe"),
                "contains characters that are not valid in a file name",
            ),
            issue(None, None, None, "exitGraceSeconds 9999 exceeds 600"),
        ];
        assert_eq!(parse_backend_issues(message), expected);
    }

    #[test]
    fn understands_what_the_store_says() {
        let rejected = |change: &dyn Fn(&mut Profile)| {
            let mut bad = Profile { name: r#"A "quoted" game"#.into(), ..profile("b") };
            change(&mut bad);
            let config = ProfileConfig { profiles: vec![profile("a"), bad], ..Default::default() };
            let issues = parse_backend_issues(&normalize(config).unwrap_err());
            assert_eq!((issues.len(), issues[0].profile), (1, Some(1)));
            issues[0].clone()
        };
        let directory = rejected(&|p| p.executables = vec![r"C:\x\".into()]);
        assert_eq!(directory.entry.as_deref(), Some(r"C:\x\"));
        assert_eq!(directory.message, "is a directory, not a program");
        assert_eq!(rejected(&|p| p.id = "a".into()).field, None);
        assert_eq!(rejected(&|p| p.name = "x".repeat(200)).field, Some(DraftField::Name));
        assert_eq!(rejected(&|p| p.remap = Some(vec![0; 3])).field, Some(DraftField::Remap));
        assert_eq!(rejected(&|p| p.shortcuts = Some(vec![])).field, Some(DraftField::Shortcuts));
        let many = |p: &mut Profile| p.executables = (0..=MAX_EXECUTABLES).map(|i| format!("{i}.exe")).collect();
        assert_eq!(rejected(&many).field, Some(DraftField::Executables));
    }

    fn ids(profiles: &[Profile]) -> Vec<&str> {
        profiles.iter().map(|profile| profile.id.as_str()).collect()
    }

    #[test]
    fn moving_keeps_the_rest_in_order_and_ignores_what_is_out_of_range() {
        let moved = |index, delta| {
            let mut list = ["a", "b", "c"].map(profile);
            move_profile(&mut list, index, delta);
            ids(&list).concat()
        };
        assert_eq!([moved(2, -1), moved(0, 1), moved(0, 2)], ["acb", "bac", "bca"]);
        assert_eq!([moved(0, -1), moved(2, 1), moved(1, 0), moved(5, -4)], ["abc"; 4]);
    }

    #[test]
    fn a_copy_lands_right_below_with_a_new_id() {
        let mut list = vec![Profile { remap: Some(swapped()), ..profile("a") }, profile("b")];
        duplicate_profile(&mut list, 0);
        duplicate_profile(&mut list, 9);
        assert_eq!((list.len(), list[2].id.as_str()), (3, "b"));
        assert_eq!((list[1].name.as_str(), &list[1].remap), ("Game a (copy)", &list[0].remap));
        assert!(list[1].id != "a" && list[1].id.len() <= MAX_ID_LEN);
        assert!(new_profile_id(&list) != new_profile_id(&list));
    }

    #[test]
    fn a_saved_profile_replaces_its_old_version_or_goes_last() {
        let mut list = ["a", "b", "c"].map(profile).to_vec();
        assert_eq!(upsert_profile(&mut list, Profile { name: "B".into(), ..profile("b") }), 1);
        assert_eq!(upsert_profile(&mut list, profile("d")), 3);
        assert_eq!((ids(&list), list[1].name.as_str()), (vec!["a", "b", "c", "d"], "B"));
    }

    #[test]
    fn exit_grace_options_include_an_unusual_stored_value() {
        assert_eq!(exit_grace_options(10).len(), 9);
        assert_eq!(exit_grace_options(25), [0, 5, 10, 15, 25, 30, 60, 120, 300, 600]);
    }

    #[test]
    fn the_summary_counts_changed_buttons_and_used_slots() {
        let custom = Profile {
            identity: Identity::Dualsense,
            remap: Some(swapped()),
            shortcuts: Some(slot_bytes(4)),
            ..profile("a")
        };
        let expected =
            ProfileSummary { identity: Some(Model::DualSense), remap_changes: Some(2), shortcut_slots: Some(1) };
        assert_eq!(summarize(&custom), expected);
        let global = ProfileSummary { identity: None, remap_changes: None, shortcut_slots: None };
        assert_eq!(summarize(&profile("b")), global);
    }

    #[test]
    fn badges_tell_what_a_profile_does_right_now() {
        let desired = OverlayParts { identity: Some(Identity::Dualsense), ..Default::default() };
        let running = EngineState { identity_profile_id: Some("a".into()), ..engine() };
        let emulating = EngineState { desired, ..running.clone() };
        assert_eq!(live_badges(&emulating, "a"), [LiveBadge::Emulating(Model::DualSense)]);
        assert_eq!(live_badges(&emulating, "b"), []);
        assert_eq!(live_badges(&running, "a"), [LiveBadge::Running]);
        let lingering = EngineState { identity_lingering: true, ..emulating.clone() };
        assert_eq!(live_badges(&lingering, "a"), [LiveBadge::Lingering]);
        let mapping = EngineState {
            mapping_profile_id: Some("m".into()),
            desired: OverlayParts { remap: true, ..Default::default() },
            ..engine()
        };
        assert_eq!(live_badges(&mapping, "m"), [LiveBadge::Mapping]);
        for off in [
            EngineState { paused: true, ..emulating.clone() },
            EngineState { enabled: false, ..emulating.clone() },
            EngineState { firmware: FirmwareSupport::Unsupported, ..emulating },
        ] {
            assert_eq!(live_badges(&off, "a"), []);
        }
    }

    #[test]
    fn the_controllers_own_model_is_no_override() {
        assert!(identity_is_no_op(Identity::DualsenseEdge, Some(Model::DualSenseEdge)));
        assert!(!identity_is_no_op(Identity::Dualsense, Some(Model::DualSenseEdge)));
        assert!(!identity_is_no_op(Identity::Native, Some(Model::DualSense)));
        assert!(!identity_is_no_op(Identity::Dualsense, None) && !identity_is_no_op(Identity::Native, None));
    }

    #[test]
    fn a_profile_overrides_only_while_its_part_is_applied() {
        let state = EngineState {
            mapping_profile_id: Some("m".into()),
            mapping_profile_name: Some("Photoshop".into()),
            applied: OverlayParts { remap: true, ..Default::default() },
            ..engine()
        };
        assert_eq!(overriding_profile(&state, MappingPart::Remap), Some(("m", "Photoshop")));
        assert_eq!(overriding_profile(&state, MappingPart::Shortcuts), None);
        assert_eq!(overriding_profile(&engine(), MappingPart::Remap), None);
    }

    #[test]
    fn captures_undo_the_table_of_the_active_profile() {
        let parts = OverlayParts { remap: true, ..Default::default() };
        let active = EngineState {
            mapping_profile_id: Some("m".into()),
            desired: parts.clone(),
            applied: parts,
            ..engine()
        };
        let config =
            ProfileConfig { profiles: vec![Profile { remap: Some(swapped()), ..profile("m") }], ..Default::default() };
        let table = active_overlay_remap(&active, &config).unwrap();
        assert_eq!(*table, swapped());
        let reported = table[12]; // what the dongle sends for a physical L1
        assert_eq!(resolve_physical_button(reported, table), 12);
        assert_eq!(resolve_physical_button(reported, &identity_remap(28)), 14, "with the stored table");

        let cleared = EngineState { applied: OverlayParts::default(), ..active.clone() };
        let ending = EngineState { desired: OverlayParts::default(), ..active.clone() };
        assert_eq!(active_overlay_remap(&cleared, &config), None);
        assert_eq!(active_overlay_remap(&ending, &config), None);
        assert_eq!(active_overlay_remap(&active, &ProfileConfig::default()), None);
    }
}
