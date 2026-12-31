//! Up to 1.2.2 the interface ran in WebView2, which kept the language, the
//! theme and the controller names in its own storage. Imports them once.

use std::collections::HashMap;
use std::path::Path;

use rusty_leveldb::{LdbIterator, Options, DB};

use crate::backend::App;
use crate::i18n::Language;
use crate::settings;

pub const NAMES_FILE: &str = "controller-names.json";
const STORAGE: &str = r"EBWebView\Default\Local Storage\leveldb";
/// `_<origin>\0<encoding><key>`: the page was served from this origin.
const PREFIX: &[u8] = b"_http://tauri.localhost\0\x01";

/// Runs before the interface starts. The names file doubles as the marker that
/// this was done.
pub fn import(app: &App) {
    let (Some(config), Some(cache)) = (app.config_dir(), app.cache_dir()) else { return };
    let names = config.join(NAMES_FILE);
    if names.exists() {
        return;
    }
    let Some(values) = local_storage(cache) else { return };
    let language = values.get("i18nextLng").and_then(|tag| Language::from_tag(tag));
    let theme = values.get("ds5bridge-theme").and_then(|name| serde_json::from_value(name.as_str().into()).ok());
    if let Err(error) = settings::update(app, |settings| {
        settings.language = language;
        settings.theme = theme.unwrap_or_default();
    }) {
        log::warn!("cannot keep the previous language and theme: {error}");
    }
    let directory = values
        .get("ds5bridge-controller-names-v1")
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    if let Err(error) = settings::write_json(&names, &directory) {
        log::warn!("cannot keep the controller names: {error}");
    }
}

/// The page's `localStorage`, or `None` when there is none (or it is in use).
pub fn local_storage(cache_dir: &Path) -> Option<HashMap<String, String>> {
    let source = cache_dir.join(STORAGE);
    if !source.join("CURRENT").is_file() {
        return None;
    }
    // Opening a database writes to it, so work on a copy.
    let copy = tempfile::tempdir().ok()?;
    for entry in std::fs::read_dir(&source).ok()?.flatten() {
        if entry.file_name() != "LOCK" {
            std::fs::copy(entry.path(), copy.path().join(entry.file_name())).ok()?;
        }
    }
    let options = Options { create_if_missing: false, ..Options::default() };
    let mut database = match DB::open(copy.path(), options) {
        Ok(database) => database,
        Err(error) => {
            log::warn!("cannot read the settings of the previous version: {error}");
            return None;
        }
    };
    let mut values = HashMap::new();
    let mut entries = database.new_iter().ok()?;
    while let Some((key, value)) = entries.next() {
        if let (Some(key), Some(value)) = (key.strip_prefix(PREFIX), decode(&value)) {
            values.insert(String::from_utf8_lossy(key).into_owned(), value);
        }
    }
    Some(values)
}

/// Chromium marks a string as UTF-16 (0) or Latin-1 (1).
fn decode(value: &[u8]) -> Option<String> {
    match value.split_first()? {
        (0, text) => {
            String::from_utf16(&text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).ok()
        }
        (1, text) => Some(text.iter().map(|&byte| char::from(byte)).collect()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_utf16_or_latin1() {
        assert_eq!(decode(b"\x01dark").as_deref(), Some("dark"));
        assert_eq!(decode(&[0, 0x4B, 0x62, b'A', 0]).as_deref(), Some("手A"));
        assert_eq!(decode(&[1, 0xE9]).as_deref(), Some("é"));
        assert_eq!((decode(b""), decode(b"\x02x")), (None, None));
    }

    /// Lists this PC's keys, never the values: `cargo test live_storage -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_storage() {
        let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("com.ds5dongle.desktop");
        let values = local_storage(&dir).unwrap();
        println!("{:?}", values.iter().map(|(key, value)| (key, value.len())).collect::<Vec<_>>());
        assert!(!values.is_empty());
    }
}
