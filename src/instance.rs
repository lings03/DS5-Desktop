//! One running copy per user. A second launch shows the first one's window.

use std::ptr::null;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

use crate::backend::{App, Event, IDENTIFIER};

/// Holding the event marks the running copy; setting it asks for the window.
pub struct Instance(HANDLE);

// A kernel handle is valid on every thread of the process.
unsafe impl Send for Instance {}

impl Instance {
    /// `None` when another copy runs. It has been asked to show its window.
    pub fn acquire() -> Option<Self> {
        #[cfg_attr(not(debug_assertions), expect(unused_mut))]
        let mut name = format!(r"Local\{IDENTIFIER}-show");
        // Demos have no dongle to share, so several can run at once.
        #[cfg(debug_assertions)]
        if std::env::var_os("DS5_DEMO").is_some() {
            name.push_str(&std::process::id().to_string());
        }
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // Auto-reset, initially not set.
        let (event, exists) = unsafe {
            let event = CreateEventW(null(), 0, 0, name.as_ptr());
            (event, GetLastError() == ERROR_ALREADY_EXISTS)
        };
        if !event.is_null() && exists {
            unsafe {
                // Only the process the user just started may hand over focus.
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(event);
                CloseHandle(event);
            }
            return None;
        }
        // Without an event there is nothing to share, but the app still works.
        Some(Self(event))
    }

    /// Forwards requests of later launches.
    pub fn listen(&self, app: App) {
        let event = self.0 as usize;
        if event == 0 {
            return;
        }
        let spawned = std::thread::Builder::new().name("ds5-instance".into()).spawn(move || {
            while unsafe { WaitForSingleObject(event as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
                app.send(Event::ShowWindow);
            }
        });
        if let Err(error) = spawned {
            log::warn!("cannot listen for further launches: {error}");
        }
    }

    /// Lets a relaunch take over before this process is gone.
    pub fn release(self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}
