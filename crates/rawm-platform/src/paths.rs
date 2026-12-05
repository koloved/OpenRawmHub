//! Application directories.

use std::path::{Path, PathBuf};

use crate::error::Result;

/// Directory layout used by the daemon and the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    /// Discovers the per-user application directory.
    ///
    /// `OPENRAWMHUB_DATA_DIR` overrides the location, which is what the
    /// portable build and the integration tests use.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Io`] when the platform has no local data
    /// directory.
    pub fn discover() -> Result<Self> {
        if let Some(root) = std::env::var_os("OPENRAWMHUB_DATA_DIR") {
            return Ok(Self {
                root: PathBuf::from(root),
            });
        }
        let base = dirs::data_local_dir()
            .or_else(dirs::data_dir)
            .ok_or_else(|| {
                crate::Error::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "no local data directory",
                ))
            })?;
        let root = base.join("OpenRawmHub");
        // A locked-down or redirected profile can make the per-user directory
        // unwritable. Fall back to a portable directory next to the executable
        // instead of failing to start at all.
        if std::fs::create_dir_all(&root).is_ok() {
            return Ok(Self { root });
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(directory) = exe.parent()
        {
            let portable = directory.join("OpenRawmHub-data");
            if std::fs::create_dir_all(&portable).is_ok() {
                return Ok(Self { root: portable });
            }
        }
        Err(crate::Error::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("cannot create {}", root.display()),
        )))
    }

    /// Creates a layout rooted at `root`.
    #[must_use]
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Returns the root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the profile directory.
    #[must_use]
    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    /// Returns the log directory.
    #[must_use]
    pub fn log_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// Returns the log file path.
    #[must_use]
    pub fn log_file(&self) -> PathBuf {
        self.log_dir().join("openrawmhub.log")
    }

    /// Returns the IPC endpoint path on Unix platforms.
    #[must_use]
    pub fn ipc_socket(&self) -> PathBuf {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        runtime.join("openrawmhub.sock")
    }

    /// Returns the name of the Windows named pipe.
    #[must_use]
    pub fn ipc_pipe_name(&self) -> String {
        r"\\.\pipe\openrawmhub".to_owned()
    }

    /// Creates every directory the application needs.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Io`] when a directory cannot be created.
    pub fn ensure(&self) -> Result<()> {
        std::fs::create_dir_all(self.profiles_dir())?;
        std::fs::create_dir_all(self.log_dir())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_derived_from_the_root() {
        let paths = AppPaths::with_root("/tmp/openrawmhub");
        assert_eq!(
            paths.profiles_dir(),
            PathBuf::from("/tmp/openrawmhub/profiles")
        );
        assert_eq!(
            paths.log_file(),
            PathBuf::from("/tmp/openrawmhub/logs/openrawmhub.log")
        );
    }

    #[test]
    fn ensure_creates_directories() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-tmp")
            .join(format!("paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = AppPaths::with_root(&root);
        paths.ensure().expect("ensure");
        assert!(paths.profiles_dir().is_dir());
        assert!(paths.log_dir().is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }
}
