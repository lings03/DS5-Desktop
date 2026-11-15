//! Per-game profile document, persisted as JSON in the app config directory
//! (`%APPDATA%\com.ds5dongle.desktop\profiles.json`).
//!
//! The document is validated on load and on save. Loading is lenient: a
//! profile that does not validate is dropped (and logged) so one bad entry
//! cannot take the others down; an unreadable file is moved aside and the app
//! starts with an empty document. Saving from the UI is strict: any problem
//! rejects the whole document with a message naming the entry.
//!
//! Remap and shortcut bytes are opaque here: they have the layout of feature
//! reports 0xFA / 0xFB and are edited by the UI's existing encoders. Only
//! their shape (28 bytes, each <= 27; 9 slots of 7 bytes) is checked.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::device::protocol::{BUTTON_REMAP_COUNT, SHORTCUT_SLOT_COUNT, SHORTCUT_SLOT_SIZE};

pub const FILE_NAME: &str = "profiles.json";
pub const SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_EXIT_GRACE_SECONDS: u32 = 10;
pub const MAX_EXIT_GRACE_SECONDS: u32 = 600;
pub const MAX_PROFILES: usize = 256;
pub const MAX_EXECUTABLES: usize = 64;
pub const MAX_ID_LEN: usize = 64;
pub const MAX_NAME_LEN: usize = 128;
/// Long enough for an extended-length Windows path.
pub const MAX_EXECUTABLE_LEN: usize = 1024;
/// Highest remap target: the firmware's `Disable` (unmapped) value.
pub const REMAP_TARGET_MAX: u8 = 27;

/// Which model the PC should see while the profile's game runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Identity {
    /// Whatever the physical controller is (no override).
    #[default]
    Native,
    Dualsense,
    DualsenseEdge,
}

impl Identity {
    /// The requested model as "is it an Edge"; `None` for native.
    pub fn wants_edge(self) -> Option<bool> {
        match self {
            Identity::Native => None,
            Identity::Dualsense => Some(false),
            Identity::DualsenseEdge => Some(true),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Executable file names (`game.exe`, matched case-insensitively) or full
    /// paths (anything containing a slash or backslash, matched as a path).
    #[serde(default)]
    pub executables: Vec<String>,
    #[serde(default)]
    pub identity: Identity,
    /// 28 remap targets (report 0xFA layout), or `null` for the stored table.
    #[serde(default)]
    pub remap: Option<Vec<u8>>,
    /// 9 slots of 7 bytes (report 0xFB layout), or `null` for the stored slots.
    #[serde(default)]
    pub shortcuts: Option<Vec<Vec<u8>>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileConfig {
    #[serde(default = "current_version")]
    pub version: u32,
    /// Master switch for per-game switching.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// How long an identity override outlives the game's last process.
    #[serde(default = "default_exit_grace")]
    pub exit_grace_seconds: u32,
    /// In priority order: the first matching profile wins.
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            enabled: true,
            exit_grace_seconds: DEFAULT_EXIT_GRACE_SECONDS,
            profiles: Vec::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn current_version() -> u32 {
    SCHEMA_VERSION
}

fn default_exit_grace() -> u32 {
    DEFAULT_EXIT_GRACE_SECONDS
}

/// Strict validation for a document coming from the UI. Returns the
/// normalised document (trimmed names, de-duplicated executables, current
/// schema version) or every problem found.
pub fn normalize(config: ProfileConfig) -> Result<ProfileConfig, String> {
    let mut errors = Vec::new();
    if config.version > SCHEMA_VERSION {
        errors.push(format!(
            "version {} is newer than this app understands ({SCHEMA_VERSION})",
            config.version
        ));
    }
    if config.exit_grace_seconds > MAX_EXIT_GRACE_SECONDS {
        errors.push(format!(
            "exitGraceSeconds {} exceeds {MAX_EXIT_GRACE_SECONDS}",
            config.exit_grace_seconds
        ));
    }
    if config.profiles.len() > MAX_PROFILES {
        errors.push(format!("{} profiles exceed the limit of {MAX_PROFILES}", config.profiles.len()));
    }
    let mut profiles = Vec::with_capacity(config.profiles.len());
    for (index, profile) in config.profiles.into_iter().enumerate() {
        let label = profile_label(index, &profile);
        match normalize_profile(profile) {
            Ok(profile) => {
                if profiles.iter().any(|p: &Profile| p.id == profile.id) {
                    errors.push(format!("{label}: duplicate id"));
                } else {
                    profiles.push(profile);
                }
            }
            Err(problem) => errors.push(format!("{label}: {problem}")),
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(ProfileConfig {
        version: SCHEMA_VERSION,
        enabled: config.enabled,
        exit_grace_seconds: config.exit_grace_seconds,
        profiles,
    })
}

fn profile_label(index: usize, profile: &Profile) -> String {
    let name: String = profile.name.trim().chars().take(40).collect();
    if name.is_empty() {
        format!("profiles[{index}]")
    } else {
        format!("profiles[{index}] ({name:?})")
    }
}

fn normalize_profile(profile: Profile) -> Result<Profile, String> {
    let id = profile.id.trim().to_owned();
    if id.is_empty() {
        return Err("id is empty".into());
    }
    if id.chars().count() > MAX_ID_LEN {
        return Err(format!("id is longer than {MAX_ID_LEN} characters"));
    }
    let name = profile.name.trim().to_owned();
    if name.is_empty() {
        return Err("name is empty".into());
    }
    if name.chars().count() > MAX_NAME_LEN {
        return Err(format!("name is longer than {MAX_NAME_LEN} characters"));
    }

    let mut executables: Vec<String> = Vec::new();
    for raw in &profile.executables {
        let entry = raw.trim();
        if entry.is_empty() {
            continue;
        }
        check_executable(entry).map_err(|problem| format!("executable {entry:?}: {problem}"))?;
        let pattern = crate::profiles::matching::ExePattern::parse(entry);
        if !executables.iter().any(|e| crate::profiles::matching::ExePattern::parse(e) == pattern) {
            executables.push(entry.to_owned());
        }
    }
    if executables.len() > MAX_EXECUTABLES {
        return Err(format!("{} executables exceed the limit of {MAX_EXECUTABLES}", executables.len()));
    }

    if let Some(remap) = &profile.remap {
        if remap.len() != BUTTON_REMAP_COUNT {
            return Err(format!("remap has {} entries, expected {BUTTON_REMAP_COUNT}", remap.len()));
        }
        if let Some((index, value)) = remap.iter().enumerate().find(|(_, &v)| v > REMAP_TARGET_MAX) {
            return Err(format!("remap[{index}] = {value} exceeds {REMAP_TARGET_MAX}"));
        }
    }
    if let Some(shortcuts) = &profile.shortcuts {
        if shortcuts.len() != SHORTCUT_SLOT_COUNT {
            return Err(format!("shortcuts has {} slots, expected {SHORTCUT_SLOT_COUNT}", shortcuts.len()));
        }
        if let Some((index, slot)) = shortcuts.iter().enumerate().find(|(_, s)| s.len() != SHORTCUT_SLOT_SIZE) {
            return Err(format!("shortcuts[{index}] has {} bytes, expected {SHORTCUT_SLOT_SIZE}", slot.len()));
        }
    }

    Ok(Profile { id, name, executables, ..profile })
}

fn check_executable(entry: &str) -> Result<(), &'static str> {
    if entry.chars().count() > MAX_EXECUTABLE_LEN {
        return Err("too long");
    }
    if entry.chars().any(|c| c.is_control()) {
        return Err("contains control characters");
    }
    if crate::profiles::matching::is_path_pattern(entry) {
        if entry.ends_with(['\\', '/']) {
            return Err("is a directory, not a program");
        }
        if entry.contains(['<', '>', '"', '|', '?', '*']) {
            return Err("contains characters that are not valid in a path");
        }
    } else if entry.contains(['<', '>', ':', '"', '|', '?', '*']) {
        return Err("contains characters that are not valid in a file name");
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Not JSON, or not an object with a `profiles` array.
    Corrupt(String),
    /// Written by a newer version of the app.
    NewerVersion(u32),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Corrupt(message) => write!(f, "profile file is not readable: {message}"),
            LoadError::NewerVersion(v) => {
                write!(f, "profile file has schema version {v}, newer than this app ({SCHEMA_VERSION})")
            }
        }
    }
}

/// Lenient parse of the stored document. Returns the valid part and a
/// warning for every entry that was dropped.
pub fn parse_stored(text: &str) -> Result<(ProfileConfig, Vec<String>), LoadError> {
    let value: Value = serde_json::from_str(text).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    let Value::Object(map) = value else {
        return Err(LoadError::Corrupt("top level is not an object".into()));
    };
    let mut warnings = Vec::new();

    let version = match map.get("version") {
        None => SCHEMA_VERSION,
        Some(v) => v
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| LoadError::Corrupt("version is not a number".into()))?,
    };
    if version > SCHEMA_VERSION {
        return Err(LoadError::NewerVersion(version));
    }
    let enabled = match map.get("enabled") {
        None => true,
        Some(v) => v.as_bool().unwrap_or_else(|| {
            warnings.push("enabled is not a boolean; using true".into());
            true
        }),
    };
    let exit_grace_seconds = match map.get("exitGraceSeconds") {
        None => DEFAULT_EXIT_GRACE_SECONDS,
        Some(v) => match v.as_u64() {
            Some(s) if s <= MAX_EXIT_GRACE_SECONDS as u64 => s as u32,
            _ => {
                warnings.push(format!("exitGraceSeconds {v} is invalid; using {DEFAULT_EXIT_GRACE_SECONDS}"));
                DEFAULT_EXIT_GRACE_SECONDS
            }
        },
    };
    let entries = match map.get("profiles") {
        None => Vec::new(),
        Some(Value::Array(entries)) => entries.clone(),
        Some(_) => return Err(LoadError::Corrupt("profiles is not an array".into())),
    };

    let mut profiles: Vec<Profile> = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        if profiles.len() >= MAX_PROFILES {
            warnings.push(format!("profiles[{index}] and later dropped: more than {MAX_PROFILES}"));
            break;
        }
        let profile = match serde_json::from_value::<Profile>(entry) {
            Ok(profile) => profile,
            Err(error) => {
                warnings.push(format!("profiles[{index}] dropped: {error}"));
                continue;
            }
        };
        let label = profile_label(index, &profile);
        match normalize_profile(profile) {
            Ok(profile) if profiles.iter().any(|p| p.id == profile.id) => {
                warnings.push(format!("{label} dropped: duplicate id"));
            }
            Ok(profile) => profiles.push(profile),
            Err(problem) => warnings.push(format!("{label} dropped: {problem}")),
        }
    }

    Ok((ProfileConfig { version: SCHEMA_VERSION, enabled, exit_grace_seconds, profiles }, warnings))
}

/// Writes `text` next to `path` and renames it over `path`, so a crash
/// leaves either the old or the new document, never half of one.
pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&temp, path)
}

pub struct ProfileStore {
    path: Option<PathBuf>,
    config: Mutex<ProfileConfig>,
}

impl ProfileStore {
    /// Loads `dir/profiles.json`. A missing file is an empty document; an
    /// unreadable one is renamed to `profiles.invalid-<unix time>.json` so
    /// the next save cannot destroy it.
    pub fn load(dir: Option<PathBuf>) -> Self {
        let path = dir.map(|dir| dir.join(FILE_NAME));
        let config = path.as_deref().map(load_file).unwrap_or_default();
        Self { path, config: Mutex::new(config) }
    }

    pub fn get(&self) -> ProfileConfig {
        self.config.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// Validates, writes and adopts `config`; returns the normalised document.
    pub fn set(&self, config: ProfileConfig) -> Result<ProfileConfig, String> {
        let config = normalize(config)?;
        let Some(path) = &self.path else {
            return Err("no config directory".into());
        };
        let text = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
        write_atomic(path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        if let Ok(mut guard) = self.config.lock() {
            *guard = config.clone();
        }
        Ok(config)
    }
}

fn load_file(path: &Path) -> ProfileConfig {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return ProfileConfig::default(),
        Err(error) => {
            log::warn!("cannot read {}: {error}", path.display());
            set_aside(path);
            return ProfileConfig::default();
        }
    };
    match parse_stored(&text) {
        Ok((config, warnings)) => {
            for warning in warnings {
                log::warn!("{}: {warning}", path.display());
            }
            config
        }
        Err(error) => {
            log::warn!("{}: {error}", path.display());
            set_aside(path);
            ProfileConfig::default()
        }
    }
}

fn set_aside(path: &Path) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let aside = path.with_file_name(format!("profiles.invalid-{stamp}.json"));
    match fs::rename(path, &aside) {
        Ok(()) => log::warn!("kept the unreadable profile file as {}", aside.display()),
        Err(error) => log::warn!("cannot move {} aside: {error}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str) -> Profile {
        Profile {
            id: id.into(),
            name: format!("Game {id}"),
            enabled: true,
            executables: vec!["game.exe".into()],
            identity: Identity::Dualsense,
            remap: None,
            shortcuts: None,
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ds5-profiles-test-{tag}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn serializes_in_camel_case() {
        let mut config = ProfileConfig::default();
        let mut edge = profile("a");
        edge.identity = Identity::DualsenseEdge;
        config.profiles.push(edge);
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["exitGraceSeconds"], 10);
        assert_eq!(json["profiles"][0]["identity"], "dualsenseEdge");
        assert_eq!(json["profiles"][0]["remap"], Value::Null);
        let native: Identity = serde_json::from_str("\"native\"").unwrap();
        assert_eq!(native, Identity::Native);
        assert_eq!(serde_json::from_str::<Identity>("\"dualsense\"").unwrap(), Identity::Dualsense);
    }

    #[test]
    fn round_trip_through_the_file() {
        let dir = temp_dir("roundtrip");
        let store = ProfileStore::load(Some(dir.clone()));
        assert_eq!(store.get(), ProfileConfig::default(), "missing file is an empty document");

        let mut config = ProfileConfig { exit_grace_seconds: 25, ..Default::default() };
        let mut mapped = profile("m");
        mapped.identity = Identity::Native;
        mapped.remap = Some((0..28).map(|i| (i % 28) as u8).collect());
        mapped.shortcuts = Some(vec![vec![0xFF, 0, 0, 0, 0, 0, 0]; 9]);
        mapped.executables = vec!["C:\\Games\\Mapped\\mapped.exe".into()];
        config.profiles = vec![profile("a"), mapped];
        let saved = store.set(config.clone()).unwrap();
        assert_eq!(saved, config);

        let reloaded = ProfileStore::load(Some(dir.clone()));
        assert_eq!(reloaded.get(), config);
        assert!(!dir.join("profiles.json.tmp").exists(), "temp file renamed away");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn normalises_names_and_executables() {
        let mut p = profile("  x  ");
        p.name = "  Elden Ring ".into();
        p.executables = vec![" eldenring.exe ".into(), "".into(), "EldenRing.EXE".into(), "start_protected_game.exe".into()];
        let config = normalize(ProfileConfig { version: 0, profiles: vec![p], ..Default::default() }).unwrap();
        let p = &config.profiles[0];
        assert_eq!(config.version, SCHEMA_VERSION);
        assert_eq!(p.id, "x");
        assert_eq!(p.name, "Elden Ring");
        assert_eq!(p.executables, vec!["eldenring.exe", "start_protected_game.exe"]);
    }

    #[test]
    fn save_rejects_invalid_documents_with_a_clear_error() {
        let check = |mutate: &dyn Fn(&mut ProfileConfig), expected: &str| {
            let mut config = ProfileConfig { profiles: vec![profile("a"), profile("b")], ..Default::default() };
            mutate(&mut config);
            let error = normalize(config).unwrap_err();
            assert!(error.contains(expected), "{error:?} should mention {expected:?}");
        };
        check(&|c| c.profiles[1].id = "a".into(), "profiles[1] (\"Game b\"): duplicate id");
        check(&|c| c.profiles[0].id = " ".into(), "id is empty");
        check(&|c| c.profiles[0].name = "".into(), "profiles[0]: name is empty");
        check(&|c| c.profiles[0].remap = Some(vec![0; 27]), "remap has 27 entries");
        check(&|c| c.profiles[0].remap = Some(vec![28; 28]), "remap[0] = 28 exceeds 27");
        check(&|c| c.profiles[0].shortcuts = Some(vec![vec![0; 7]; 8]), "shortcuts has 8 slots");
        check(&|c| c.profiles[0].shortcuts = Some(vec![vec![0; 6]; 9]), "shortcuts[0] has 6 bytes");
        check(&|c| c.profiles[0].executables = vec!["ga*me.exe".into()], "not valid in a file name");
        check(&|c| c.profiles[0].executables = vec!["C:\\Games\\".into()], "is a directory");
        check(&|c| c.exit_grace_seconds = 100_000, "exitGraceSeconds");
        check(&|c| c.version = 7, "newer than this app");
    }

    #[test]
    fn load_drops_bad_entries_and_keeps_the_rest() {
        let text = r#"{
            "version": 1,
            "enabled": false,
            "exitGraceSeconds": "soon",
            "profiles": [
                { "id": "ok", "name": "Good", "executables": ["good.exe"], "identity": "dualsense" },
                { "id": "bad-remap", "name": "Bad", "remap": [1, 2, 3] },
                { "id": "bad-identity", "name": "Bad", "identity": "xbox" },
                "not an object",
                { "id": "ok", "name": "Duplicate" },
                { "id": "defaults", "name": "Defaults only", "futureField": 42 }
            ]
        }"#;
        let (config, warnings) = parse_stored(text).unwrap();
        assert!(!config.enabled);
        assert_eq!(config.exit_grace_seconds, DEFAULT_EXIT_GRACE_SECONDS);
        let ids: Vec<_> = config.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["ok", "defaults"]);
        let defaults = &config.profiles[1];
        assert!(defaults.enabled);
        assert_eq!(defaults.identity, Identity::Native);
        assert!(defaults.executables.is_empty());
        assert_eq!(warnings.len(), 5, "{warnings:#?}");
    }

    #[test]
    fn load_refuses_corrupt_and_newer_files() {
        assert!(matches!(parse_stored("{ not json"), Err(LoadError::Corrupt(_))));
        assert!(matches!(parse_stored("[]"), Err(LoadError::Corrupt(_))));
        assert!(matches!(parse_stored(r#"{"profiles": 3}"#), Err(LoadError::Corrupt(_))));
        assert_eq!(parse_stored(r#"{"version": 2, "profiles": []}"#), Err(LoadError::NewerVersion(2)));
        let (empty, warnings) = parse_stored("{}").unwrap();
        assert_eq!(empty, ProfileConfig::default());
        assert!(warnings.is_empty());
    }

    #[test]
    fn corrupt_file_is_set_aside_not_overwritten() {
        let dir = temp_dir("corrupt");
        fs::write(dir.join(FILE_NAME), "{ definitely not json").unwrap();
        let store = ProfileStore::load(Some(dir.clone()));
        assert_eq!(store.get(), ProfileConfig::default());
        assert!(!dir.join(FILE_NAME).exists());
        let kept: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("profiles.invalid-"))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(fs::read_to_string(dir.join(&kept[0])).unwrap(), "{ definitely not json");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_save_keeps_the_previous_document() {
        let dir = temp_dir("failed-save");
        let store = ProfileStore::load(Some(dir.clone()));
        let good = ProfileConfig { profiles: vec![profile("a")], ..Default::default() };
        store.set(good.clone()).unwrap();
        let mut bad = good.clone();
        bad.profiles[0].remap = Some(vec![99; 28]);
        assert!(store.set(bad).is_err());
        assert_eq!(store.get(), good);
        assert_eq!(ProfileStore::load(Some(dir.clone())).get(), good);
        let _ = fs::remove_dir_all(dir);
    }
}
