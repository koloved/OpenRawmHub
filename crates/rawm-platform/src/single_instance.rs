//! Single-instance locking for the daemon.

#[cfg(unix)]
use std::path::PathBuf;

use crate::error::Result;

/// A held single-instance lock.
#[derive(Debug)]
pub struct InstanceLock {
    #[cfg(windows)]
    handle: *mut core::ffi::c_void,
    #[cfg(unix)]
    file: std::fs::File,
    #[cfg(unix)]
    path: PathBuf,
}

impl InstanceLock {
    /// Tries to acquire the lock.
    ///
    /// Returns `Ok(None)` when another process already holds it.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Windows`] or [`crate::Error::Unix`] when the
    /// platform call fails for a reason other than contention.
    pub fn acquire(name: &str) -> Result<Option<Self>> {
        platform::acquire(name)
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    use super::InstanceLock;
    use crate::error::{Error, Result};

    pub(super) fn acquire(name: &str) -> Result<Option<InstanceLock>> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is a valid NUL-terminated UTF-16 string that outlives
        // the call, and the returned handle is owned by `InstanceLock`.
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, wide.as_ptr());
            if handle.is_null() {
                return Err(Error::Windows("CreateMutexW failed".to_owned()));
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                return Ok(None);
            }
            Ok(Some(InstanceLock { handle }))
        }
    }

    impl Drop for InstanceLock {
        fn drop(&mut self) {
            // SAFETY: the handle was created by `CreateMutexW` and is closed
            // exactly once.
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
mod platform {
    use std::fs::OpenOptions;
    use std::os::unix::io::AsRawFd;

    use super::InstanceLock;
    use crate::error::{Error, Result};

    pub(super) fn acquire(name: &str) -> Result<Option<InstanceLock>> {
        let path = std::env::temp_dir().join(format!("{name}.lock"));
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)?;
        // SAFETY: `file` owns a valid descriptor for the duration of the call.
        let result = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if result != 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::WouldBlock {
                return Ok(None);
            }
            return Err(Error::Unix(error.to_string()));
        }
        Ok(Some(InstanceLock { file, path }))
    }

    impl Drop for InstanceLock {
        fn drop(&mut self) {
            // SAFETY: the descriptor is still owned by `self.file`.
            unsafe {
                libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
            }
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
