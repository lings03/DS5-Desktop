//! Network and removable-drive I/O run outside the webview and HID thread.
//! Only one install can own the application, even when initiated by the timer.
mod bootsel;
pub mod desktop;
pub mod firmware;
mod github;

use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager};

use crate::shell::Shell;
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
    fn begin(&self, app: &AppHandle) -> Result<MutexGuard<'_, ()>, String> {
        let lock = self.install.try_lock().map_err(|_| "busy")?;
        ready(app)?;
        Ok(lock)
    }

    pub fn try_quit(&self) -> Option<MutexGuard<'_, ()>> {
        self.install.try_lock().ok()
    }
}

fn ready(app: &AppHandle) -> Result<(), String> {
    let shell = app.state::<Shell>();
    if shell.is_quitting() || shell.has_unsaved() {
        return Err("busy".into());
    }
    Ok(())
}

async fn background<T: Send + 'static>(task: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task).await.map_err(|_| "unavailable")?
}
