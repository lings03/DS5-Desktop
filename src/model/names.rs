//! What this PC calls the controllers. Each one is remembered by its Bluetooth
//! address with the model and factory finish it had when it was connected, and
//! the name and colour the user gave it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rust_i18n::t;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::device::ControllerIdentity;
use crate::device::protocol::{Address, Pairings};
use crate::i18n::Text;
use crate::legacy::NAMES_FILE;
use crate::settings::write_json;
use crate::shell::Model;

pub fn mac(address: &Address) -> String {
    address.map(|byte| format!("{byte:02X}")).join(":")
}

/// The shell colour to show, for a shell that was changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorChoice {
    /// The factory finish.
    #[default]
    Auto,
    None,
    White,
    Black,
    Green,
    Blue,
    Red,
    Pink,
    Purple,
    Silver,
    Camo,
    Teal,
    Indigo,
    Pearl,
    Gold,
    Yellow,
    Orange,
    Grey,
}

impl ColorChoice {
    pub const COLORS: [Self; 16] = [
        Self::White,
        Self::Black,
        Self::Green,
        Self::Blue,
        Self::Red,
        Self::Pink,
        Self::Purple,
        Self::Silver,
        Self::Camo,
        Self::Teal,
        Self::Indigo,
        Self::Pearl,
        Self::Gold,
        Self::Yellow,
        Self::Orange,
        Self::Grey,
    ];

    /// The name of the colour, `None` for the two choices that are not one.
    pub fn name(self) -> Option<Text> {
        Some(match self {
            Self::Auto | Self::None => return None,
            Self::White => t!("pairings.colors.white"),
            Self::Black => t!("pairings.colors.black"),
            Self::Green => t!("pairings.colors.green"),
            Self::Blue => t!("pairings.colors.blue"),
            Self::Red => t!("pairings.colors.red"),
            Self::Pink => t!("pairings.colors.pink"),
            Self::Purple => t!("pairings.colors.purple"),
            Self::Silver => t!("pairings.colors.silver"),
            Self::Camo => t!("pairings.colors.camo"),
            Self::Teal => t!("pairings.colors.teal"),
            Self::Indigo => t!("pairings.colors.indigo"),
            Self::Pearl => t!("pairings.colors.pearl"),
            Self::Gold => t!("pairings.colors.gold"),
            Self::Yellow => t!("pairings.colors.yellow"),
            Self::Orange => t!("pairings.colors.orange"),
            Self::Grey => t!("pairings.colors.grey"),
        })
    }
}

/// The finish behind a factory code, which is independent of the light bar.
/// From github.com/dualshock-tools/dualshock-tools.github.io (ds5-controller.js)
/// and github.com/daidr/dualsense-tester (ds.type.ts).
fn finish(code: &str) -> Option<Text> {
    Some(match code {
        "00" => t!("pairings.colors.white"),
        "01" => t!("pairings.colors.black"),
        "02" => t!("pairings.colors.red"),
        "03" => t!("pairings.colors.pink"),
        "04" => t!("pairings.colors.purple"),
        "05" => t!("pairings.colors.blue"),
        "06" => t!("pairings.colors.camo"),
        "07" => t!("pairings.colors.volcanicRed"),
        "08" => t!("pairings.colors.silver"),
        "09" => t!("pairings.colors.cobaltBlue"),
        "10" => t!("pairings.colors.teal"),
        "11" => t!("pairings.colors.indigo"),
        "12" => t!("pairings.colors.pearl"),
        "13" => t!("pairings.colors.technoRed"),
        "14" => t!("pairings.colors.green"),
        "15" => t!("pairings.colors.rhythmBlue"),
        "30" => t!("pairings.colors.anniversary"),
        edition => match edition {
            "Z1" => "God of War Ragnarök",
            "Z2" => "Spider-Man 2",
            "Z3" => "Astro Bot",
            "Z4" => "Fortnite",
            "Z5" => "Monster Hunter Wilds",
            "Z6" => "The Last of Us",
            "Z7" => "Ghost of Yōtei Gold",
            "Z8" => "Ghost of Yōtei Black",
            "ZA" => "God of War 20th Anniversary",
            "ZB" => "Icon Blue",
            "ZC" => "Astro Bot Joyful",
            "ZD" => "Marathon",
            "ZE" => "Genshin Impact",
            "ZF" => "007 First Light",
            "ZH" => "GTA VI Black",
            "ZI" => "GTA VI White",
            "ZJ" => "Wolverine Battle Yellow",
            "ZK" => "Wolverine Adamantium",
            "ZM" => "Gran Turismo",
            _ => return None,
        }
        .into(),
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<Model>,
    /// Factory code of the finish.
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nickname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<ColorChoice>,
}

/// By address as [`mac`] writes it.
type Directory = BTreeMap<String, Record>;

/// Entries that do not read are dropped, so one cannot take the others down.
fn parse(json: &str) -> Option<Directory> {
    let entries: serde_json::Map<String, Value> = serde_json::from_str(json).ok()?;
    Some(entries.into_iter().filter_map(|(id, record)| Some((id, serde_json::from_value(record).ok()?))).collect())
}

pub struct ControllerName {
    pub nickname: String,
    pub color: ColorChoice,
    /// The factory finish, when it is known.
    pub finish: Option<Text>,
    model: Text,
}

impl ControllerName {
    /// The nickname, or the model and colour.
    pub fn title(&self) -> String {
        if self.nickname.is_empty() { self.default_name(self.color) } else { self.nickname.clone() }
    }

    /// What it is called without a nickname.
    pub fn default_name(&self, color: ColorChoice) -> String {
        let suffix = if color == ColorChoice::Auto { self.finish.clone() } else { color.name() };
        suffix.map_or_else(|| self.model.clone().into_owned(), |suffix| format!("{} {suffix}", self.model))
    }
}

pub struct ControllerNames {
    path: Option<PathBuf>,
    directory: Directory,
}

/// Address and model of the connected controller, once the model is certain.
fn active(pairings: &Pairings, identity: Option<&ControllerIdentity>) -> Option<(String, Model)> {
    let model = identity.filter(|identity| identity.confirmed)?.real;
    Some((mac(pairings.active.as_ref()?), model))
}

impl ControllerNames {
    pub fn load(config_dir: Option<&PathBuf>) -> Self {
        let path = config_dir.map(|dir| dir.join(NAMES_FILE));
        let stored = path.as_ref().and_then(|path| std::fs::read_to_string(path).ok());
        Self { path, directory: stored.as_deref().and_then(parse).unwrap_or_default() }
    }

    /// Learns the model and finish of the connected controller. For every
    /// status, so that the list of pairings knows them later on.
    pub fn learn(&mut self, pairings: &Pairings, identity: Option<&ControllerIdentity>) {
        let Some((address, model)) = active(pairings, identity) else { return };
        let old = self.directory.get(&address).cloned().unwrap_or_default();
        let code = pairings.color_code.clone().or_else(|| old.code.clone());
        let record = Record { model: Some(model), code, ..old.clone() };
        if record != old {
            self.directory.insert(address, record);
            if let Err(error) = self.write(&self.directory) {
                log::warn!("cannot save the controller names: {error}");
            }
        }
    }

    pub fn get(&self, address: &str) -> ControllerName {
        let record = self.directory.get(address).cloned().unwrap_or_default();
        ControllerName {
            nickname: record.nickname.unwrap_or_default(),
            color: record.color.unwrap_or_default(),
            finish: record.code.as_deref().and_then(finish),
            model: match record.model {
                Some(Model::DualSense) => "DualSense 5".into(),
                Some(model) => model.name(),
                None => t!("pairings.controller"),
            },
        }
    }

    /// The title of the connected controller, once its model is certain.
    pub fn active_name(&self, pairings: Option<&Pairings>, identity: Option<&ControllerIdentity>) -> Option<String> {
        let (address, _) = active(pairings?, identity)?;
        Some(self.get(&address).title())
    }

    /// Changes nothing if it cannot be written.
    pub fn save(&mut self, address: &str, nickname: &str, color: ColorChoice) -> Result<(), String> {
        let mut directory = self.directory.clone();
        let record = directory.entry(address.into()).or_default();
        record.nickname = Some(nickname.trim().into());
        record.color = Some(color);
        self.write(&directory)?;
        self.directory = directory;
        Ok(())
    }

    fn write(&self, directory: &Directory) -> Result<(), String> {
        write_json(self.path.as_ref().ok_or("no config directory")?, directory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::protocol::parse_extended_status;
    use crate::model::device::resolve_identity;
    use serde_json::json;

    const LIVE: Address = [1, 2, 3, 4, 5, 6];
    const OFFLINE: Address = [10, 11, 12, 13, 14, 15];

    /// Connects `active`, with both controllers paired. Returns its name.
    fn connect(names: &mut ControllerNames, active: Address, edge: bool, code: Option<&str>) -> String {
        let mut payload = [0; 63];
        payload[2] = 1;
        payload[3] = if edge { 0b111 } else { 0b001 };
        payload[16..20].copy_from_slice(&[b'P', 1, 4, 2]);
        payload[20..26].copy_from_slice(&active);
        payload[26..32].copy_from_slice(&OFFLINE);
        payload[32..38].copy_from_slice(&LIVE);
        let mut status = parse_extended_status(&payload).unwrap();
        status.pairings.as_mut().unwrap().color_code = code.map(Into::into);
        let identity = resolve_identity(0, Some(&status));
        let pairings = status.pairings.as_ref().unwrap();
        names.learn(pairings, identity.as_ref());
        names.active_name(Some(pairings), identity.as_ref()).unwrap()
    }

    fn titles(names: &ControllerNames) -> [String; 2] {
        [LIVE, OFFLINE].map(|address| names.get(&mac(&address)).title())
    }

    #[test]
    fn addresses_are_written_as_everywhere_else() {
        assert_eq!(mac(&OFFLINE), "0A:0B:0C:0D:0E:0F");
    }

    #[test]
    fn the_model_and_finish_survive_a_controller_change_and_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut names = ControllerNames::load(Some(&dir.path().into()));
        assert_eq!(connect(&mut names, LIVE, true, None), "DualSense Edge");
        assert_eq!(titles(&names), ["DualSense Edge", "Wireless controller"]);
        assert_eq!(connect(&mut names, LIVE, true, Some("00")), "DualSense Edge White");
        assert_eq!(connect(&mut names, OFFLINE, false, Some("14")), "DualSense 5 Green");
        assert_eq!(titles(&names), ["DualSense Edge White", "DualSense 5 Green"]);
        assert_eq!(connect(&mut names, OFFLINE, false, None), "DualSense 5 Green", "a status without the code");
        assert_eq!(names.active_name(None, None), None);

        let restarted = ControllerNames::load(Some(&dir.path().into()));
        assert_eq!(titles(&restarted), ["DualSense Edge White", "DualSense 5 Green"]);
    }

    #[test]
    fn nicknames_and_colors_follow_the_address_and_can_be_reset() {
        let dir = tempfile::tempdir().unwrap();
        let mut names = ControllerNames::load(Some(&dir.path().into()));
        let id = mac(&OFFLINE);
        names.save(&id, "  Living room  ", ColorChoice::Green).unwrap();
        assert_eq!(connect(&mut names, OFFLINE, false, Some("01")), "Living room");
        let name = names.get(&id);
        assert_eq!((name.nickname.as_str(), name.color), ("Living room", ColorChoice::Green));
        assert_eq!(name.finish.as_deref(), Some("Black"));
        assert_eq!(name.default_name(name.color), "DualSense 5 Green");
        assert_eq!(name.default_name(ColorChoice::Auto), "DualSense 5 Black");
        assert_eq!(name.default_name(ColorChoice::None), "DualSense 5");
        names.save(&id, "", ColorChoice::Auto).unwrap();
        assert_eq!(names.get(&id).title(), "DualSense 5 Black");
    }

    #[test]
    fn the_file_has_the_shape_of_the_old_storage() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NAMES_FILE);
        let old = json!({
            "01:02:03:04:05:06": { "model": "dualsense-edge", "code": "Z1", "nickname": "客厅", "color": "auto" },
            "0A:0B:0C:0D:0E:0F": { "model": "dualsense" },
            "10:0B:0C:0D:0E:0F": "damaged",
        });
        std::fs::write(&file, old.to_string()).unwrap();
        let mut names = ControllerNames::load(Some(&dir.path().into()));
        assert_eq!(titles(&names), ["客厅", "DualSense 5"]);
        assert_eq!(names.get(&mac(&LIVE)).default_name(ColorChoice::Auto), "DualSense Edge God of War Ragnarök");
        names.save(&mac(&OFFLINE), "Desk", ColorChoice::None).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let expected = json!({
            "01:02:03:04:05:06": { "model": "dualsense-edge", "code": "Z1", "nickname": "客厅", "color": "auto" },
            "0A:0B:0C:0D:0E:0F": { "model": "dualsense", "nickname": "Desk", "color": "none" },
        });
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), expected);
        std::fs::write(&file, "[]").unwrap();
        assert_eq!(titles(&ControllerNames::load(Some(&dir.path().into()))), ["Wireless controller"; 2]);
    }

    #[test]
    fn a_name_that_cannot_be_saved_is_not_shown() {
        let mut names = ControllerNames::load(None);
        assert_eq!(connect(&mut names, LIVE, true, Some("08")), "DualSense Edge Silver", "learned for this session");
        assert!(names.save(&mac(&LIVE), "Desk", ColorChoice::Auto).is_err());
        assert_eq!(titles(&names)[0], "DualSense Edge Silver");
    }

    #[test]
    fn every_color_has_a_name() {
        for color in ColorChoice::COLORS {
            let name = color.name().unwrap();
            assert!(!name.contains("pairings."), "{name}");
        }
        for code in ["07", "09", "13", "15", "30"] {
            assert!(!finish(code).unwrap().contains("pairings."), "{code}");
        }
        assert_eq!(finish("ZZ"), None);
    }
}
