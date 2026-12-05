//! OS integrations: paths, logging, single-instance locking, autostart, the
//! system tray, app discovery, and the window/process watchers.
//!
//! Every platform-specific block is isolated behind `#[cfg(target_os = ...)]`
//! so the rest of the workspace stays portable.

#![deny(unsafe_code)]

pub mod apps;
pub mod autostart;
pub mod error;
pub mod icon;
pub mod logging;
pub mod paths;
pub mod single_instance;
pub mod tray;
pub mod watcher;

pub use apps::{DiscoveredApp, browse_executable, discover_installed_apps};
pub use error::{Error, Result};
pub use icon::app_icon_rgba;
pub use paths::AppPaths;
pub use single_instance::InstanceLock;
pub use tray::{Tray, TrayCommand, TrayState};
pub use watcher::{WatchEvent, Watcher};

/// Dispatches any pending OS window messages.
///
/// The daemon owns the tray icon, and the tray needs a message pump on the
/// thread that created it. The daemon loop calls this regularly instead of
/// blocking in `GetMessageW`, so the same thread can also service IPC and HID.
pub fn pump_messages() {
    platform::pump_messages();
}

/// Returns `true` when the OS prefers a dark colour scheme.
#[must_use]
pub fn system_prefers_dark() -> bool {
    platform::system_prefers_dark()
}

/// Brings an existing window with the given title to the foreground.
#[must_use]
pub fn focus_existing_window(title: &str) -> bool {
    platform::focus_existing_window(title)
}

/// Requests an existing window with the given title to close.
#[must_use]
pub fn close_existing_window(title: &str) -> bool {
    platform::close_existing_window(title)
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, FindWindowW, HWND_NOTOPMOST, HWND_TOPMOST, MSG, PM_REMOVE, PeekMessageW,
        PostMessageW, SW_RESTORE, SW_SHOW, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SetForegroundWindow, SetWindowPos, ShowWindow, TranslateMessage, WM_CLOSE,
    };

    pub(super) fn pump_messages() {
        // SAFETY: the message structure is zero-initialised and only read by
        // the OS calls below.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&raw mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) > 0 {
                TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
            }
        }
    }

    pub(super) fn system_prefers_dark() -> bool {
        let subkey: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let value: Vec<u16> = "AppsUseLightTheme"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: registry handle is closed before returning.
        unsafe {
            let mut key = std::ptr::null_mut();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &raw mut key,
            ) != 0
            {
                return true;
            }
            let mut kind = 0u32;
            let mut data = 0u32;
            let mut size = std::mem::size_of::<u32>() as u32;
            let rc = RegQueryValueExW(
                key,
                value.as_ptr(),
                std::ptr::null_mut(),
                &raw mut kind,
                (&raw mut data).cast(),
                &raw mut size,
            );
            RegCloseKey(key);
            if rc == 0 && kind == REG_DWORD {
                data == 0
            } else {
                true
            }
        }
    }

    pub(super) fn focus_existing_window(title: &str) -> bool {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is NUL-terminated.
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
            if hwnd.is_null() {
                return false;
            }
            ShowWindow(hwnd, SW_RESTORE);
            ShowWindow(hwnd, SW_SHOW);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            SetForegroundWindow(hwnd);
            true
        }
    }

    pub(super) fn close_existing_window(title: &str) -> bool {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is NUL-terminated.
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
            if hwnd.is_null() {
                return false;
            }
            PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub(super) fn pump_messages() {}

    pub(super) fn system_prefers_dark() -> bool {
        if let Ok(theme) = std::env::var("GTK_THEME") {
            return theme.to_ascii_lowercase().contains("dark");
        }
        true
    }

    pub(super) fn focus_existing_window(_title: &str) -> bool {
        false
    }

    pub(super) fn close_existing_window(_title: &str) -> bool {
        false
    }
}
