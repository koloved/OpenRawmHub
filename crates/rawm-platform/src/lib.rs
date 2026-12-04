//! OS integrations: paths, logging, single-instance locking, autostart, the
//! system tray and the window/process watchers.
//!
//! Every platform-specific block is isolated behind `#[cfg(target_os = ...)]`
//! so the rest of the workspace stays portable.

#![deny(unsafe_code)]

pub mod autostart;
pub mod error;
pub mod logging;
pub mod paths;
pub mod single_instance;
pub mod tray;
pub mod watcher;

pub use error::{Error, Result};
pub use paths::AppPaths;
pub use single_instance::InstanceLock;
pub use tray::{Tray, TrayCommand};
pub use watcher::{WatchEvent, Watcher};

/// Dispatches any pending OS window messages.
///
/// The daemon owns the tray icon, and the tray needs a message pump on the
/// thread that created it. The daemon loop calls this on every tick instead of
/// blocking in `GetMessageW`, so the same thread can also service IPC and HID.
pub fn pump_messages() {
    platform::pump_messages();
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
    };

    pub(super) fn pump_messages() {
        // SAFETY: the message structure is zero-initialised and only read by
        // the OS calls below.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub(super) fn pump_messages() {}
}
