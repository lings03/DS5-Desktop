//! Interface languages. The texts are in `locales/`, read by `rust-i18n`. The
//! component library uses it too, so its own texts follow the same switch.

use std::borrow::Cow;

use rust_i18n::t;
use serde::{Deserialize, Deserializer, Serialize};

/// What `t!` returns.
pub type Text = Cow<'static, str>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "zh-CN")]
    SimplifiedChinese,
    #[serde(rename = "zh-TW")]
    TraditionalChinese,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "ru")]
    Russian,
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "ja")]
    Japanese,
}

impl Language {
    pub const ALL: [Self; 6] = [
        Self::SimplifiedChinese,
        Self::TraditionalChinese,
        Self::English,
        Self::Russian,
        Self::French,
        Self::Japanese,
    ];

    /// Its own name for itself.
    pub fn name(self) -> &'static str {
        match self {
            Self::SimplifiedChinese => "简体中文",
            Self::TraditionalChinese => "繁體中文",
            Self::English => "English",
            Self::Russian => "Русский",
            Self::French => "Français",
            Self::Japanese => "日本語",
        }
    }

    pub fn locale(self) -> &'static str {
        match self {
            Self::SimplifiedChinese => "zh-CN",
            Self::TraditionalChinese => "zh-TW",
            Self::English => "en",
            Self::Russian => "ru",
            Self::French => "fr",
            Self::Japanese => "ja",
        }
    }

    /// From a language tag such as `zh-Hant-HK`, `fr-CA` or `ja`.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let mut parts = tag.split(['-', '_']).map(str::to_ascii_lowercase);
        Some(match parts.next()?.as_str() {
            "zh" if parts.any(|part| matches!(part.as_str(), "hant" | "tw" | "hk" | "mo")) => Self::TraditionalChinese,
            "zh" => Self::SimplifiedChinese,
            "en" => Self::English,
            "ru" => Self::Russian,
            "fr" => Self::French,
            "ja" => Self::Japanese,
            _ => return None,
        })
    }

    /// The Windows display language, English when it is not translated.
    pub fn system() -> Self {
        #[cfg(windows)]
        {
            let mut buffer = [0u16; 85];
            let len = unsafe {
                windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32)
            };
            if len > 1 {
                let tag = String::from_utf16_lossy(&buffer[..len as usize - 1]);
                return Self::from_tag(&tag).unwrap_or(Self::English);
            }
        }
        Self::English
    }

    /// Reads a stored choice. One this version does not know follows Windows,
    /// instead of making the whole settings file unreadable.
    pub fn stored<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Self>, D::Error> {
        Ok(Option::<String>::deserialize(value)?.as_deref().and_then(Self::from_tag))
    }
}

/// Switches this application and the component library.
pub fn set_language(language: Option<Language>) {
    rust_i18n::set_locale(language.unwrap_or_else(Language::system).locale());
}

pub fn language() -> Language {
    Language::from_tag(&rust_i18n::locale()).unwrap_or(Language::English)
}

/// The text for a key built at run time, if there is one.
pub fn lookup(key: &str) -> Option<Text> {
    let text = t!(key);
    (text != key).then(|| Cow::Owned(text.into_owned()))
}

/// `rust-i18n` has no plural forms. A text that needs them is stored as
/// `key_one`, `key_few`, `key_many` and `key_other`, as far as the language
/// distinguishes them. Fills in `%{count}`.
pub fn plural(key: &str, count: usize) -> String {
    let form = plural_form(language(), count);
    let text = lookup(&format!("{key}_{form}")).or_else(|| lookup(&format!("{key}_other"))).unwrap_or_default();
    text.replace("%{count}", &count.to_string())
}

fn plural_form(language: Language, count: usize) -> &'static str {
    match language {
        Language::English if count == 1 => "one",
        Language::French if count < 2 => "one",
        Language::Russian => match (count % 10, count % 100) {
            (1, tens) if tens != 11 => "one",
            (2..=4, tens) if !(12..=14).contains(&tens) => "few",
            _ => "many",
        },
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    type Table = BTreeMap<String, String>;

    /// The files as written: `t!` would hide a missing key behind English.
    fn table(language: Language) -> Table {
        fn walk(prefix: &str, value: serde_json::Value, table: &mut Table) {
            match value {
                serde_json::Value::Object(entries) => {
                    for (key, child) in entries {
                        walk(&if prefix.is_empty() { key } else { format!("{prefix}.{key}") }, child, table);
                    }
                }
                serde_json::Value::String(text) => {
                    table.insert(prefix.into(), text);
                }
                _ => {}
            }
        }
        let path = format!("{}/locales/{}.json", env!("CARGO_MANIFEST_DIR"), language.locale());
        let mut table = Table::new();
        walk("", serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap(), &mut table);
        table
    }

    fn base(key: &str) -> &str {
        ["_one", "_few", "_many", "_other"].iter().find_map(|form| key.strip_suffix(form)).unwrap_or(key)
    }

    fn placeholders(text: &str) -> BTreeSet<&str> {
        text.split("%{").skip(1).filter_map(|rest| rest.split_once('}').map(|(name, _)| name)).collect()
    }

    #[test]
    fn every_language_is_complete() {
        let english = table(Language::English);
        let keys: BTreeSet<_> = english.keys().map(|key| base(key)).collect();
        for language in Language::ALL {
            let table = table(language);
            let translated: BTreeSet<_> = table.keys().map(|key| base(key)).collect();
            assert_eq!(keys.difference(&translated).collect::<Vec<_>>(), Vec::<&&str>::new(), "missing in {language:?}");
            assert_eq!(translated.difference(&keys).collect::<Vec<_>>(), Vec::<&&str>::new(), "extra in {language:?}");
            for (key, text) in &table {
                assert!(!text.trim().is_empty(), "{language:?} {key}");
                let reference = english.get(&format!("{}_other", base(key))).or_else(|| english.get(key)).unwrap();
                let mut expected = placeholders(reference);
                // "Every day" needs no number.
                if key.ends_with("_one") && !text.contains("%{count}") {
                    expected.remove("count");
                }
                assert_eq!(placeholders(text), expected, "{language:?} {key}");
                if key.ends_with("_other") {
                    for count in 0..30 {
                        let form = format!("{}_{}", base(key), plural_form(language, count));
                        assert!(table.contains_key(&form), "{language:?} {form}");
                    }
                }
            }
        }
    }

    #[test]
    fn plural_forms() {
        let forms = |language, counts: &[usize]| counts.iter().map(|&n| plural_form(language, n)).collect::<Vec<_>>();
        assert_eq!(forms(Language::Russian, &[1, 2, 5, 11, 12, 21, 22]), ["one", "few", "many", "many", "many", "one", "few"]);
        assert_eq!(forms(Language::French, &[0, 1, 2]), ["one", "one", "other"]);
        assert_eq!(forms(Language::English, &[0, 1, 2]), ["other", "one", "other"]);
        assert_eq!(forms(Language::Japanese, &[0, 1, 2]), ["other"; 3]);
    }

    #[test]
    fn language_tags() {
        for (tag, language) in [
            ("zh-SG", Language::SimplifiedChinese),
            ("zh-Hans-CN", Language::SimplifiedChinese),
            ("zh", Language::SimplifiedChinese),
            ("zh-HK", Language::TraditionalChinese),
            ("zh-Hant-TW", Language::TraditionalChinese),
            ("ja-JP", Language::Japanese),
            ("fr_CA", Language::French),
        ] {
            assert_eq!(Language::from_tag(tag), Some(language), "{tag}");
        }
        assert_eq!(Language::from_tag("de-DE"), None);
        for language in Language::ALL {
            assert_eq!(Language::from_tag(language.locale()), Some(language));
            assert_eq!(serde_json::to_value(language).unwrap(), language.locale());
        }
    }
}
