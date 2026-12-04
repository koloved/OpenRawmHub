//! Launch-at-startup registration.

use crate::error::Result;

/// Name used for the autostart entry.
pub const ENTRY_NAME: &str = "OpenRawmHub";

/// Returns `true` when the application is registered to start with the OS.
///
/// # Errors
///
/// Returns a platform error when the registration cannot be read.
pub fn is_enabled() -> Result<bool> {
    platform::is_enabled()
}

/// Enables or disables launch-at-startup.
///
/// # Errors
///
/// Returns a platform error when the registration cannot be written.
pub fn set_enabled(enabled: bool) -> Result<()> {
    platform::set_enabled(enabled)
}

/// Returns the command line the OS should launch.
fn launch_command() -> String {
    let exe = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "openrawmhub".to_owned());
    format!("\"{exe}\" --minimized")
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };

    use super::{ENTRY_NAME, launch_command};
    use crate::error::{Error, Result};

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open_key(access: u32) -> Result<HKEY> {
        let path = wide(RUN_KEY);
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: `path` is NUL-terminated and `key` is a valid out-pointer.
        let status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &raw mut key) };
        if status != ERROR_SUCCESS {
            return Err(Error::Windows(format!("RegOpenKeyExW failed: {status}")));
        }
        Ok(key)
    }

    pub(super) fn is_enabled() -> Result<bool> {
        let key = open_key(KEY_QUERY_VALUE)?;
        let name = wide(ENTRY_NAME);
        let mut size = 0u32;
        // SAFETY: the key is open and `size` is a valid out-pointer.
        let status = unsafe {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut size,
            )
        };
        // SAFETY: the key was opened above and is closed exactly once.
        unsafe {
            RegCloseKey(key);
        }
        match status {
            ERROR_SUCCESS => Ok(true),
            ERROR_FILE_NOT_FOUND => Ok(false),
            other => Err(Error::Windows(format!("RegQueryValueExW failed: {other}"))),
        }
    }

    pub(super) fn set_enabled(enabled: bool) -> Result<()> {
        let key = open_key(KEY_SET_VALUE)?;
        let name = wide(ENTRY_NAME);
        let status = if enabled {
            let value = wide(&launch_command());
            let bytes = value.len() * std::mem::size_of::<u16>();
            // SAFETY: `value` is a valid UTF-16 buffer of `bytes` length.
            unsafe {
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    value.as_ptr().cast::<u8>(),
                    bytes as u32,
                )
            }
        } else {
            // SAFETY: the key is open for writing.
            unsafe { RegDeleteValueW(key, name.as_ptr()) }
        };
        // SAFETY: the key was opened above and is closed exactly once.
        unsafe {
            RegCloseKey(key);
        }
        if status != ERROR_SUCCESS && !(status == ERROR_FILE_NOT_FOUND && !enabled) {
            return Err(Error::Windows(format!("registry update failed: {status}")));
        }
        let _ = REG_OPTION_NON_VOLATILE;
        let _: *const c_void = std::ptr::null();
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::path::PathBuf;

    use super::{ENTRY_NAME, launch_command};
    use crate::error::Result;

    fn desktop_file() -> PathBuf {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| dirs::config_dir())
            .unwrap_or_else(|| PathBuf::from("."));
        config.join("autostart").join("openrawmhub.desktop")
    }

    pub(super) fn is_enabled() -> Result<bool> {
        Ok(desktop_file().exists())
    }

    pub(super) fn set_enabled(enabled: bool) -> Result<()> {
        let path = desktop_file();
        if enabled {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let contents = format!(
                "[Desktop Entry]\nType=Application\nName={ENTRY_NAME}\nExec={}\nX-GNOME-Autostart-enabled=true\n",
                launch_command()
            );
            std::fs::write(path, contents)?;
        } else if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::path::PathBuf;

    use super::{ENTRY_NAME, launch_command};
    use crate::error::Result;

    fn plist_path() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Library/LaunchAgents/com.openrawmhub.plist")
    }

    pub(super) fn is_enabled() -> Result<bool> {
        Ok(plist_path().exists())
    }

    pub(super) fn set_enabled(enabled: bool) -> Result<()> {
        let path = plist_path();
        if enabled {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let contents = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\">\n\
                 <dict>\n\
                   <key>Label</key><string>com.openrawmhub</string>\n\
                   <key>ProgramArguments</key>\n\
                   <array><string>{}</string><string>--minimized</string></array>\n\
                   <key>RunAtLoad</key><true/>\n\
                 </dict>\n\
                 </plist>\n",
                launch_command()
            );
            std::fs::write(path, contents)?;
        } else if path.exists() {
            std::fs::remove_file(path)?;
        }
        let _ = ENTRY_NAME;
        Ok(())
    }
}
