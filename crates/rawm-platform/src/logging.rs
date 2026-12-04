//! A tiny capped rotating file logger.
//!
//! The daemon runs with `windows_subsystem = "windows"` and `panic = "abort"`,
//! so a file log is the only way a user can attach diagnostics to a bug
//! report. The file is capped at [`MAX_LOG_BYTES`] and rotated once.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use log::{LevelFilter, Log, Metadata, Record};

use crate::error::Result;

/// Maximum size of a log file before it is rotated.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

struct FileLogger {
    path: PathBuf,
    file: Mutex<File>,
    level: LevelFilter,
}

impl FileLogger {
    fn rotate(&self, file: &mut File) {
        let Ok(metadata) = file.metadata() else {
            return;
        };
        if metadata.len() < MAX_LOG_BYTES {
            return;
        }
        let rotated = self.path.with_extension("log.1");
        let _ = std::fs::rename(&self.path, &rotated);
        if let Ok(reopened) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            *file = reopened;
        }
    }
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= self.level
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let Ok(mut file) = self.file.lock() else {
            return;
        };
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let _ = writeln!(
            file,
            "{timestamp} {:<5} {}: {}",
            record.level(),
            record.target(),
            record.args()
        );
        let _ = file.flush();
        self.rotate(&mut file);
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

/// Installs the file logger.
///
/// # Errors
///
/// Returns [`crate::Error::Io`] when the log file cannot be opened.
pub fn init(path: &Path, level: LevelFilter) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let logger = FileLogger {
        path: path.to_path_buf(),
        file: Mutex::new(file),
        level,
    };
    let _ = log::set_boxed_logger(Box::new(logger));
    log::set_max_level(level);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_threshold_is_one_megabyte() {
        assert_eq!(MAX_LOG_BYTES, 1_048_576);
    }
}
