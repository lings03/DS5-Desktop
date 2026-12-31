//! Network and removable-drive I/O run outside the UI and HID threads.
//! Only one install can own the application, even when initiated by the timer.
mod bootsel;
pub mod desktop;
pub mod firmware;
mod github;

use std::sync::{Mutex, MutexGuard};

use crate::backend::App;
use firmware::Board;

#[derive(Default)]
pub struct Updates {
    install: Mutex<()>,
    // Checking, downloading and consuming a verified release are mutually exclusive.
    desktop_task: Mutex<Option<desktop::Prepared>>,
    desktop: Mutex<desktop::Status>,
    firmware: Mutex<firmware::Progress>,
}

impl Updates {
    fn begin(&self, app: &App) -> Result<MutexGuard<'_, ()>, String> {
        let lock = self.install.try_lock().map_err(|_| "busy")?;
        ready(app)?;
        Ok(lock)
    }

    pub fn try_quit(&self) -> Option<MutexGuard<'_, ()>> {
        self.install.try_lock().ok()
    }
}

fn ready(app: &App) -> Result<(), String> {
    if app.is_quitting() || app.has_unsaved() {
        return Err("busy".into());
    }
    Ok(())
}
