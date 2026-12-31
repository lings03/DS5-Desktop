//! What changed between two versions, from a Markdown history with a heading
//! per version and one labelled line per change.

use crate::i18n::{language, Language};

/// History of the original firmware, which publishes none itself.
pub const ORIGINAL_FIRMWARE: &str = include_str!("../../docs/updates/original.md");

const MAX_RELEASES: usize = 5;
const MAX_CHANGES: usize = 8;

/// The language the notes are written in for a reader of `language`. Also the
/// name of the file in `docs/updates`.
pub fn notes_language(language: Language) -> &'static str {
    match language {
        Language::SimplifiedChinese | Language::TraditionalChinese => "zh",
        Language::English | Language::Japanese => "en",
        Language::Russian => "ru",
        Language::French => "fr",
    }
}

/// What a version of this application brought after `previous`, or its latest
/// releases without a `target`.
pub fn desktop(previous: Option<&str>, target: Option<&str>) -> Vec<Release> {
    changes_since(desktop_history(language()), target, previous)
}

/// The same for a firmware `history`, which is either [`ORIGINAL_FIRMWARE`] or
/// the attachment of a release.
pub fn firmware(history: &str, previous: Option<&str>, target: &str) -> Vec<Release> {
    changes_since(localized(history, language()), Some(target), previous)
}

fn desktop_history(language: Language) -> &'static str {
    match notes_language(language) {
        "zh" => include_str!("../../docs/updates/zh.md"),
        "ru" => include_str!("../../docs/updates/ru.md"),
        "fr" => include_str!("../../docs/updates/fr.md"),
        _ => include_str!("../../docs/updates/en.md"),
    }
}

/// A firmware history has all languages in one file, behind `<!-- lang=xx -->` lines.
fn localized(markdown: &str, language: Language) -> &str {
    section(markdown, notes_language(language)).or_else(|| section(markdown, "en")).unwrap_or_default()
}

fn section<'a>(markdown: &'a str, language: &str) -> Option<&'a str> {
    let mut start = None;
    let mut end = 0;
    for line in markdown.split_inclusive('\n') {
        let marker = line.trim_end().strip_prefix("<!-- lang=").and_then(|rest| rest.strip_suffix(" -->"));
        if let (Some(start), Some(_)) = (start, marker) {
            return Some(&markdown[start..end]);
        }
        end += line.len();
        if marker == Some(language) {
            start = Some(end);
        }
    }
    start.map(|start| &markdown[start..])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// "New", "Fixed" …
    pub label: String,
    pub text: String,
}

/// `v0.8.1-lings.23-preview`: the base version, then the revision of the fork.
/// A preview counts as its release.
fn build(version: &str) -> Option<[u64; 4]> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let version = version.strip_suffix("-preview").unwrap_or(version);
    let (base, revision) = version.split_once("-lings.").unwrap_or((version, "0"));
    let mut parts = base.split('.').chain([revision]).map(|part| {
        let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse().ok().filter(|_| digits)
    });
    let build = [parts.next()??, parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(build)
}

/// False when either is not a release number.
pub fn older_build(candidate: &str, installed: &str) -> bool {
    matches!((build(candidate), build(installed)), (Some(a), Some(b)) if a < b)
}

/// "- **New** Text", with bounds for a downloaded history.
fn change(line: &str) -> Option<Change> {
    let (label, text) = line.strip_prefix("- **")?.split_once("** ")?;
    let fits = |text: &str, max| (1..=max).contains(&text.chars().count());
    (fits(label, 32) && !label.contains('*') && fits(text, 500))
        .then(|| Change { label: label.into(), text: text.into() })
}

/// The releases after `previous` up to `target`, newest first. Only `target`
/// when `previous` is unknown or not older, the latest ones without a target.
fn changes_since(markdown: &str, target: Option<&str>, previous: Option<&str>) -> Vec<Release> {
    let mut releases: Vec<Release> = Vec::new();
    let mut in_release = false;
    for line in markdown.lines() {
        if let Some(version) = line.strip_prefix("## ").map(str::trim) {
            in_release = build(version).is_some();
            if in_release {
                releases.push(Release { version: version.into(), changes: Vec::new() });
            }
        } else if let Some(change) = change(line).filter(|_| in_release) {
            if let Some(release) = releases.last_mut().filter(|release| release.changes.len() < MAX_CHANGES) {
                release.changes.push(change);
            }
        }
    }
    releases.retain(|release| !release.changes.is_empty());
    if let Some(target) = target {
        if !releases.iter().any(|release| release.version == target) {
            return Vec::new();
        }
        let previous = previous.filter(|previous| older_build(previous, target));
        releases.retain(|Release { version, .. }| match previous {
            Some(previous) => older_build(previous, version) && !older_build(target, version),
            None => version == target,
        });
    }
    releases.truncate(MAX_RELEASES);
    releases
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(releases: &[Release]) -> Vec<&str> {
        releases.iter().map(|release| release.version.as_str()).collect()
    }

    #[test]
    fn every_language_has_the_same_releases_and_change_counts() {
        let counts = |language| {
            let releases = changes_since(desktop_history(language), None, None);
            releases.into_iter().map(|release| (release.version, release.changes.len())).collect::<Vec<_>>()
        };
        let english = counts(Language::English);
        assert_eq!((english.len(), english[0].0.as_str()), (5, env!("CARGO_PKG_VERSION")));
        for language in Language::ALL {
            assert_eq!(counts(language), english, "{language:?}");
            assert_eq!(desktop_history(language).lines().filter(|line| line.starts_with("## ")).count(), 5);
            let original = changes_since(localized(ORIGINAL_FIRMWARE, language), Some("v0.8.0"), None);
            assert_eq!((original.len(), original[0].changes.len()), (1, 3), "{language:?}");
        }
    }

    #[test]
    fn languages_without_their_own_notes_get_a_related_one() {
        assert_eq!(desktop_history(Language::TraditionalChinese), desktop_history(Language::SimplifiedChinese));
        assert_eq!(desktop_history(Language::Japanese), desktop_history(Language::English));
        assert_ne!(desktop_history(Language::French), desktop_history(Language::Russian));
    }

    #[test]
    fn an_upgrade_shows_the_releases_that_were_skipped() {
        let all = desktop(None, None);
        let all = versions(&all);
        assert_eq!((all.len(), all[0]), (5, env!("CARGO_PKG_VERSION")), "every release needs its notes");
        assert_eq!(versions(&desktop(Some(all[2]), Some(all[0]))), all[..2]);
        assert_eq!(versions(&firmware(ORIGINAL_FIRMWARE, None, "v0.8.0")), ["v0.8.0"]);
    }

    #[test]
    fn firmware_summaries_follow_the_installed_version_including_gaps() {
        let notes = [
            "<!-- lang=en -->",
            "## v0.8.1-lings.23",
            "- **New** New controller features",
            "<!-- lang=zh -->",
            "## v0.8.1-lings.23",
            "- **新增** 电量灯条",
            "## v0.8.1-lings.20",
            "- **修复** 扬声器音效",
            "## v0.8.1-lings.9",
            "- **改进** 旧版",
            "<!-- lang=xx -->",
            "## v0.8.1-lings.22",
            "- **?** Another language",
        ]
        .join("\r\n");
        let chinese = localized(&notes, Language::SimplifiedChinese);
        let latest = "v0.8.1-lings.23";
        let updates = changes_since(chinese, Some(latest), Some("v0.8.1-lings.9"));
        assert_eq!(versions(&updates), [latest, "v0.8.1-lings.20"]);
        assert_eq!(updates[0].changes, [Change { label: "新增".into(), text: "电量灯条".into() }]);
        for previous in [None, Some(latest), Some("dev"), Some("v0.8.1-lings.24-preview")] {
            assert_eq!(changes_since(chinese, Some(latest), previous), updates[..1], "{previous:?}");
        }
        assert_eq!(changes_since(chinese, Some("v0.8.1-lings.25"), Some(latest)), []);
        assert!(localized(&notes, Language::French).contains("New controller features"));
        assert_eq!(localized("## v1.0.0", Language::English), "");
    }

    #[test]
    fn builds_compare_the_base_version_then_the_revision_of_the_fork() {
        for (older, newer) in [
            ("v0.8.1-lings.9", "v0.8.1-lings.10"),
            ("v0.8.1-lings.18", "v0.8.1-lings.19-preview"),
            ("0.8.1", "v0.8.1-lings.1"),
            ("v0.8.1-lings.23", "0.9.0"),
        ] {
            assert!(older_build(older, newer) && !older_build(newer, older), "{older} {newer}");
        }
        assert!(!older_build("v1.2.3", "1.2.3-preview"));
        for unknown in ["dev", "1.2", "1.2.3.4", "1.2.3-hotfix", "1.2.+3", "1.2.3-lings.", ""] {
            assert!(!older_build(unknown, "9.9.9") && !older_build("0.0.0", unknown), "{unknown}");
        }
    }

    #[test]
    fn only_short_labelled_lines_under_a_version_are_shown() {
        let long = "x".repeat(501);
        let many = "- **Fixed** One\n".repeat(9);
        let notes = format!("- **New** Before\n## 1.0.1\n- plain\n- **New** {long}\n{many}## Notes\n- **New** No\n");
        let releases = changes_since(&notes, None, None);
        assert_eq!((versions(&releases), releases[0].changes.len()), (vec!["1.0.1"], 8));
        assert_eq!(changes_since("## 1.0.0\n", Some("1.0.0"), None), [], "a release without notes");
    }
}
