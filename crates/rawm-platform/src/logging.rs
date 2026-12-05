//! A tiny capped rotating file logger.
//!
//! The daemon runs with `windows_subsystem = "windows"` and `panic = "abort"`,
//! so a file log is the only way a user can attach diagnostics to a bug
//! report. The file is capped at [`MAX_LOG_BYTES`] and rotated once.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use log::{LevelFilter, Log, Metadata, Record};

use crate::error::Result;

/// Maximum size of a log file before it is rotated.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;
const MAX_BUFFERED_RECORDS: usize = 200;

/// One captured log line for the in-app Developer debug inspector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferedLog {
    /// Unix epoch in milliseconds.
    pub unix_ms: u64,
    /// Log severity string (`"ERROR"`, `"WARN"`, `"INFO"`, `"DEBUG"`, `"TRACE"`).
    pub level: String,
    /// Logger target module.
    pub target: String,
    /// Formatted log message.
    pub message: String,
}

static RECENT_LOGS: OnceLock<Mutex<VecDeque<BufferedLog>>> = OnceLock::new();

fn recent_queue() -> &'static Mutex<VecDeque<BufferedLog>> {
    RECENT_LOGS.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_BUFFERED_RECORDS)))
}

struct FileLogger {
    path: PathBuf,
    file: Mutex<File>,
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
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let timestamp = now.as_secs();
        let msg = format!("{}", record.args());

        if let Ok(mut queue) = recent_queue().lock() {
            if queue.len() >= MAX_BUFFERED_RECORDS {
                queue.pop_front();
            }
            queue.push_back(BufferedLog {
                unix_ms: u64::try_from(now.as_millis()).unwrap_or(u64::MAX),
                level: record.level().to_string(),
                target: record.target().to_owned(),
                message: msg.clone(),
            });
        }

        let Ok(mut file) = self.file.lock() else {
            return;
        };
        let _ = writeln!(
            file,
            "{timestamp} {:<5} {}: {msg}",
            record.level(),
            record.target(),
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
    };
    let _ = log::set_boxed_logger(Box::new(logger));
    log::set_max_level(level);
    Ok(())
}

/// Adjusts the active log filter level dynamically at runtime.
pub fn set_level(level: LevelFilter) {
    log::set_max_level(level);
}

/// Drains buffered log records captured since the previous call.
#[must_use]
pub fn drain_recent() -> Vec<BufferedLog> {
    recent_queue()
        .lock()
        .map(|mut q| q.drain(..).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_threshold_is_one_megabyte() {
        assert_eq!(MAX_LOG_BYTES, 1_048_576);
    }
}
