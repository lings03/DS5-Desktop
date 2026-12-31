//! "Start with Windows": the per-user Run entry, under the name and with the
//! argument earlier releases used, plus the switch in Task Manager.

/// Passed at login, so that launch can stay in the tray.
pub const ARGUMENT: &str = "--autostart";

#[cfg(windows)]
mod platform {
    use std::io;

    use winreg::enums::{RegType, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::{RegKey, RegValue};

    const NAME: &str = if cfg!(debug_assertions) { "DS5 Dongle (dev)" } else { "DS5 Dongle" };
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    /// Task Manager stores an even first byte for an entry it left enabled.
    pub fn approved(value: Option<&[u8]>) -> bool {
        value.and_then(|bytes| bytes.first()).is_none_or(|first| first % 2 == 0)
    }

    pub fn enabled() -> bool {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let listed = root.open_subkey(RUN).and_then(|key| key.get_value::<String, _>(NAME)).is_ok();
        let state = root.open_subkey(APPROVED).and_then(|key| key.get_raw_value(NAME)).ok();
        listed && approved(state.as_ref().map(|value| &*value.bytes))
    }

    pub fn set(enabled: bool) -> io::Result<()> {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let (run, _) = root.create_subkey(RUN)?;
        if !enabled {
            return match run.delete_value(NAME) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        let exe = std::env::current_exe()?;
        run.set_value(NAME, &format!("\"{}\" {}", exe.display(), super::ARGUMENT))?;
        if let Ok(key) = root.open_subkey_with_flags(APPROVED, KEY_READ | KEY_WRITE) {
            let mut bytes = vec![0; 12];
            bytes[0] = 2;
            key.set_raw_value(NAME, &RegValue { bytes: bytes.into(), vtype: RegType::REG_BINARY })?;
        }
        Ok(())
    }
}

#[cfg(windows)]
pub fn enabled() -> bool {
    platform::enabled()
}

#[cfg(windows)]
pub fn set(enabled: bool) -> Result<(), String> {
    platform::set(enabled).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set(_: bool) -> Result<(), String> {
    Err("unavailable".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::platform::approved;

    #[test]
    fn task_manager_can_switch_the_entry_off() {
        assert!(approved(None) && approved(Some(&[2, 0, 0])) && approved(Some(&[6])));
        assert!(!approved(Some(&[3, 0, 0, 0, 1])) && !approved(Some(&[7])));
    }
}
