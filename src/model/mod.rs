//! What the pages show and edit, without the interface: the settings, button
//! and shortcut tables of the dongle, drafts of them, and game profiles.

pub mod buttons;
pub mod client;
pub mod config;
pub mod device;
pub mod input;
pub mod names;
pub mod profiles;
pub mod release_notes;
pub mod remap;
pub mod shortcuts;
pub mod staged;

use crate::i18n::{lookup, Text};

/// The text for a key built at run time, or the key itself.
fn text(key: impl Into<Text>) -> Text {
    let key = key.into();
    lookup(&key).unwrap_or(key)
}
