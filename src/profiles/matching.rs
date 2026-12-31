//! Which processes a profile's executable entries refer to. Pure string work
//! on values the watcher produced, so it is tested without Windows.
//!
//! - An entry without a slash or backslash is an executable file name and
//!   matches any process with that file name, case-insensitively.
//! - An entry with one is a full path and matches only the process started
//!   from that file (case-insensitive, `/` and `\` equivalent). A process whose
//!   path could not be read (elevated, protected) never matches a path entry.

use std::collections::HashSet;

/// One running process as the watcher saw it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProcessId {
    /// Executable file name, lower case (`eldenring.exe`).
    pub name: String,
    /// Normalised full image path, when the process could be opened.
    pub path: Option<String>,
}

impl ProcessId {
    /// From the raw values Windows returns.
    pub fn new(name: &str, path: Option<&str>) -> Self {
        let path = path.map(normalize_path).filter(|p| !p.is_empty());
        let name = if name.is_empty() {
            path.as_deref().map(file_name).unwrap_or_default().to_owned()
        } else {
            name.to_lowercase()
        };
        Self { name, path }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExePattern {
    Name(String),
    Path(String),
}

pub fn is_path_pattern(entry: &str) -> bool {
    entry.contains(['\\', '/'])
}

impl ExePattern {
    pub fn parse(entry: &str) -> Self {
        let entry = entry.trim();
        if is_path_pattern(entry) {
            ExePattern::Path(normalize_path(entry))
        } else {
            ExePattern::Name(entry.to_lowercase())
        }
    }

    pub fn matches(&self, process: &ProcessId) -> bool {
        match self {
            ExePattern::Name(name) => process.name == *name,
            ExePattern::Path(path) => process.path.as_deref() == Some(path.as_str()),
        }
    }
}

/// Lower case, backslashes, without the `\\?\` prefix.
pub fn normalize_path(path: &str) -> String {
    let path = path.trim().replace('/', "\\").to_lowercase();
    path.strip_prefix("\\\\?\\").map(str::to_owned).unwrap_or(path)
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// The running executables, indexed for pattern lookups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunningSet {
    names: HashSet<String>,
    paths: HashSet<String>,
}

impl RunningSet {
    pub fn contains(&self, pattern: &ExePattern) -> bool {
        match pattern {
            ExePattern::Name(name) => self.names.contains(name),
            ExePattern::Path(path) => self.paths.contains(path),
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.names.len()
    }
}

impl FromIterator<ProcessId> for RunningSet {
    fn from_iter<I: IntoIterator<Item = ProcessId>>(processes: I) -> Self {
        let mut set = RunningSet::default();
        for process in processes {
            if let Some(path) = process.path {
                set.paths.insert(path);
            }
            if !process.name.is_empty() {
                set.names.insert(process.name);
            }
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_case_insensitively() {
        let process = ProcessId::new("EldenRing.exe", Some("D:\\Steam\\ELDEN RING\\Game\\eldenring.exe"));
        assert!(ExePattern::parse("eldenring.exe").matches(&process));
        assert!(ExePattern::parse("ELDENRING.EXE").matches(&process));
        assert!(ExePattern::parse("  eldenring.exe ").matches(&process));
        assert!(!ExePattern::parse("eldenring").matches(&process), "no implicit extension");
        assert!(!ExePattern::parse("ring.exe").matches(&process), "no substring match");
    }

    #[test]
    fn paths_match_as_paths() {
        let process = ProcessId::new("game.exe", Some("\\\\?\\C:\\Games\\A\\Game.exe"));
        assert_eq!(process.path.as_deref(), Some("c:\\games\\a\\game.exe"));
        assert!(ExePattern::parse("c:/games/a/GAME.exe").matches(&process));
        assert!(ExePattern::parse("C:\\Games\\A\\game.exe").matches(&process));
        assert!(!ExePattern::parse("C:\\Games\\B\\game.exe").matches(&process), "same name, other folder");
    }

    #[test]
    fn unreadable_processes_match_by_name_only() {
        let protected = ProcessId::new("AntiCheat.exe", None);
        assert!(ExePattern::parse("anticheat.exe").matches(&protected));
        assert!(!ExePattern::parse("C:\\AC\\anticheat.exe").matches(&protected));
    }

    #[test]
    fn name_falls_back_to_the_path() {
        let process = ProcessId::new("", Some("C:\\X\\Tool.EXE"));
        assert_eq!(process.name, "tool.exe");
    }

    #[test]
    fn running_set_lookups() {
        let set: RunningSet = [
            ProcessId::new("explorer.exe", Some("C:\\Windows\\explorer.exe")),
            ProcessId::new("game.exe", None),
        ]
        .into_iter()
        .collect();
        assert_eq!(set.len(), 2);
        assert!(set.contains(&ExePattern::parse("EXPLORER.exe")));
        assert!(set.contains(&ExePattern::parse("c:/windows/explorer.exe")));
        assert!(set.contains(&ExePattern::parse("game.exe")));
        assert!(!set.contains(&ExePattern::parse("C:\\Games\\game.exe")));
    }
}
