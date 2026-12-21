//! File identity states and the system-file check.
//!
//! Unix (the Linux target) uses `std::os::unix::fs::MetadataExt`; other
//! platforms fall back to size and mtime like the original's `stat_other.go`.

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    /// `"dev:ino:size:mtime_ns:ctime_ns"` for `path`, or `"-"` when stat fails.
    pub fn file_state(path: &Path) -> String {
        file_state_impl(path, true)
    }

    /// Tracks file identity, size and mtime without link-count changes.
    pub fn file_content_state(path: &Path) -> String {
        file_state_impl(path, false)
    }

    fn file_state_impl(path: &Path, change_time: bool) -> String {
        let Ok(meta) = std::fs::metadata(path) else {
            return "-".to_string();
        };
        let mtime = i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec());
        if change_time {
            let ctime = i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec());
            format!("{}:{}:{}:{mtime}:{ctime}", meta.dev(), meta.ino(), meta.size())
        } else {
            format!("{}:{}:{}:{mtime}", meta.dev(), meta.ino(), meta.size())
        }
    }

    /// Whether `path` resolves to a world-readable file owned by root, which
    /// holds nothing private.
    pub fn system_file(path: &Path) -> bool {
        match std::fs::metadata(path) {
            Ok(meta) => meta.uid() == 0 && meta.mode() & 0o004 != 0,
            Err(_) => false,
        }
    }
}

#[cfg(unix)]
pub use unix::{file_content_state, file_state, system_file};

#[cfg(not(unix))]
mod other {
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn nanos(time: SystemTime) -> i128 {
        match time.duration_since(UNIX_EPOCH) {
            Ok(since) => i128::try_from(since.as_nanos()).unwrap_or(i128::MAX),
            Err(before) => -i128::try_from(before.duration().as_nanos()).unwrap_or(i128::MAX),
        }
    }

    /// `"size:mtime_ns"` on platforms without BSD/Linux stat timestamps, or
    /// `"-"` when stat fails.
    pub fn file_state(path: &Path) -> String {
        let Ok(meta) = std::fs::metadata(path) else {
            return "-".to_string();
        };
        let modified = meta.modified().map(nanos).unwrap_or(0);
        format!("{}:{modified}", meta.len())
    }

    /// Falls back to size and mtime when platform stat data is unavailable.
    pub fn file_content_state(path: &Path) -> String {
        file_state(path)
    }

    /// Cannot tell file ownership here, so only icon roots are trusted.
    pub fn system_file(_path: &Path) -> bool {
        false
    }
}

#[cfg(not(unix))]
pub use other::{file_content_state, file_state, system_file};
