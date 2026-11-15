//! Process watcher: the running executables and the foreground window's
//! process, polled (no hooks, no injection). Windows only; elsewhere it
//! reports nothing, so no profile ever matches.
//!
//! Cost: a ToolHelp snapshot every [`RUNNING_INTERVAL`] plus one
//! `OpenProcess` per process the watcher has not seen before (paths are
//! cached per PID while the PID stays in the snapshot), and
//! `GetForegroundWindow` every [`FOREGROUND_INTERVAL`]. A process that cannot
//! be opened (protected, or elevated beyond limited-query access) is reported
//! by file name only.

use std::time::Duration;

use serde::Serialize;

use super::matching::{ProcessId, RunningSet};

pub const RUNNING_INTERVAL: Duration = Duration::from_secs(2);
pub const FOREGROUND_INTERVAL: Duration = Duration::from_millis(750);

/// A process that owns a visible top-level window, for the "add from running
/// apps" picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningApp {
    /// File name as Windows reports it (original case).
    pub exe_name: String,
    /// Full image path, when the process could be opened.
    pub path: Option<String>,
    /// Title of its first visible window.
    pub title: String,
}

/// Keeps the most recent order and the first title per executable (by path,
/// else by name, case-insensitively).
pub fn dedupe_apps(apps: Vec<RunningApp>) -> Vec<RunningApp> {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<RunningApp> = apps
        .into_iter()
        .filter(|app| {
            let key = app.path.as_deref().map(super::matching::normalize_path).unwrap_or_else(|| app.exe_name.to_lowercase());
            seen.insert(key)
        })
        .collect();
    out.sort_by_key(|app| app.exe_name.to_lowercase());
    out
}

pub use platform::{visible_apps, Watcher};

#[cfg(windows)]
mod platform {
    use std::collections::HashMap;

    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
    };

    use super::*;

    struct Cached {
        raw_name: String,
        id: ProcessId,
    }

    #[derive(Default)]
    pub struct Watcher {
        by_pid: HashMap<u32, Cached>,
        last_foreground: Option<(u32, ProcessId)>,
    }

    impl Watcher {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn running(&mut self) -> RunningSet {
            let entries = process_entries();
            let mut by_pid = HashMap::with_capacity(entries.len());
            for (pid, raw_name) in entries {
                let cached = match self.by_pid.remove(&pid) {
                    Some(cached) if cached.raw_name == raw_name => cached,
                    _ => {
                        let path = image_path(pid);
                        Cached { id: ProcessId::new(&raw_name, path.as_deref()), raw_name }
                    }
                };
                by_pid.insert(pid, cached);
            }
            self.by_pid = by_pid;
            self.by_pid.values().map(|c| c.id.clone()).collect()
        }

        /// The process owning the foreground window, `None` for no window
        /// (desktop transitions, lock screen).
        pub fn foreground(&mut self) -> Option<ProcessId> {
            let hwnd = unsafe { GetForegroundWindow() };
            let pid = window_pid(hwnd)?;
            if let Some((last_pid, id)) = &self.last_foreground {
                if *last_pid == pid {
                    return Some(id.clone());
                }
            }
            let id = match self.by_pid.get(&pid) {
                Some(cached) => cached.id.clone(),
                None => {
                    let path = image_path(pid);
                    let name = match path {
                        Some(_) => String::new(),
                        None => process_entries().into_iter().find(|(p, _)| *p == pid).map(|(_, n)| n)?,
                    };
                    ProcessId::new(&name, path.as_deref())
                }
            };
            self.last_foreground = Some((pid, id.clone()));
            Some(id)
        }
    }

    fn window_pid(hwnd: HWND) -> Option<u32> {
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        (pid != 0).then_some(pid)
    }

    fn wide_to_string(wide: &[u16]) -> String {
        let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..end])
    }

    /// `(pid, exe file name)` for every process.
    fn process_entries() -> Vec<(u32, String)> {
        let mut out = Vec::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
                return out;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snapshot, &mut entry) != 0 {
                loop {
                    if entry.th32ProcessID != 0 {
                        out.push((entry.th32ProcessID, wide_to_string(&entry.szExeFile)));
                    }
                    if Process32NextW(snapshot, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snapshot);
        }
        out
    }

    /// Full image path with limited-query access; `None` when the process
    /// cannot be opened.
    fn image_path(pid: u32) -> Option<String> {
        if pid == 0 || pid == 4 {
            return None;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buffer = [0u16; 1024];
            let mut len = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len);
            CloseHandle(handle);
            (ok != 0 && len > 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
        }
    }

    unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let windows = &mut *(lparam as *mut Vec<HWND>);
        windows.push(hwnd);
        1
    }

    fn is_app_window(hwnd: HWND) -> bool {
        unsafe {
            if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
                return false;
            }
            if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
                return false;
            }
            // Suspended UWP apps and windows on other virtual desktops are
            // "visible" but cloaked.
            let mut cloaked = 0u32;
            let result = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            !(result == 0 && cloaked != 0)
        }
    }

    fn window_title(hwnd: HWND) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buffer = vec![0u16; len as usize + 1];
            let copied = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
            String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
        }
    }

    /// Processes with a visible, titled, top-level window, without this one.
    pub fn visible_apps() -> Vec<RunningApp> {
        let mut windows: Vec<HWND> = Vec::new();
        unsafe {
            EnumWindows(Some(collect_window), &mut windows as *mut Vec<HWND> as LPARAM);
        }
        let own = std::process::id();
        let names: HashMap<u32, String> = process_entries().into_iter().collect();
        let mut apps = Vec::new();
        for hwnd in windows {
            if !is_app_window(hwnd) {
                continue;
            }
            let Some(pid) = window_pid(hwnd) else { continue };
            if pid == own {
                continue;
            }
            let title = window_title(hwnd);
            if title.trim().is_empty() {
                continue;
            }
            let path = image_path(pid);
            let exe_name = path
                .as_deref()
                .and_then(|p| p.rsplit(['\\', '/']).next())
                .map(str::to_owned)
                .or_else(|| names.get(&pid).cloned())
                .unwrap_or_default();
            if exe_name.is_empty() {
                continue;
            }
            apps.push(RunningApp { exe_name, path, title });
        }
        dedupe_apps(apps)
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    #[derive(Default)]
    pub struct Watcher;

    impl Watcher {
        pub fn new() -> Self {
            Self
        }

        pub fn running(&mut self) -> RunningSet {
            RunningSet::default()
        }

        pub fn foreground(&mut self) -> Option<ProcessId> {
            None
        }
    }

    pub fn visible_apps() -> Vec<RunningApp> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, path: Option<&str>, title: &str) -> RunningApp {
        RunningApp { exe_name: name.into(), path: path.map(Into::into), title: title.into() }
    }

    #[test]
    fn apps_are_deduplicated_and_sorted() {
        let apps = dedupe_apps(vec![
            app("Zed.exe", Some("C:\\Zed\\Zed.exe"), "Zed"),
            app("chrome.exe", Some("C:\\Chrome\\chrome.exe"), "Tab 1"),
            app("chrome.exe", Some("c:/chrome/CHROME.exe"), "Tab 2"),
            app("game.exe", Some("D:\\A\\game.exe"), "Game A"),
            app("game.exe", Some("D:\\B\\game.exe"), "Game B"),
            app("Protected.exe", None, "Anti-cheat"),
            app("protected.exe", None, "Second window"),
        ]);
        let summary: Vec<_> = apps.iter().map(|a| (a.exe_name.as_str(), a.title.as_str())).collect();
        assert_eq!(
            summary,
            vec![
                ("chrome.exe", "Tab 1"),
                ("game.exe", "Game A"),
                ("game.exe", "Game B"),
                ("Protected.exe", "Anti-cheat"),
                ("Zed.exe", "Zed"),
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn sees_this_process_running() {
        let mut watcher = Watcher::new();
        let running = watcher.running();
        assert!(running.len() > 1);
        let own = std::env::current_exe().unwrap();
        let pattern = super::super::matching::ExePattern::parse(&own.to_string_lossy());
        assert!(running.contains(&pattern), "own path in the running set");
        // The second poll answers from the path cache.
        assert!(watcher.running().contains(&pattern));
    }
}
