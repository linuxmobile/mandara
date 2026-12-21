//! Restore one owned file while retaining interrupted work for a retry.

use super::{Ledger, SyncReport, exists, remove_empty};
use std::io;
use std::path::Path;

impl Ledger {
    pub(super) fn restore_file(&mut self, key: &str, changed: &mut SyncReport) -> io::Result<()> {
        self.restore_file_with(key, changed, super::super::file_io::sync_parent)
    }

    fn restore_file_with(
        &mut self,
        key: &str,
        changed: &mut SyncReport,
        sync_parent: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let Some(entry) = self.files.get(key).cloned() else {
            return Ok(());
        };
        let path = Path::new(key);
        let missing_backup = entry.backup.clone().filter(|backup| !exists(backup));
        if let Some(backup) = missing_backup {
            return self.forget_file(key, path, &backup, entry, changed, sync_parent);
        }
        self.begin_restore(path, &entry)?;
        self.files.remove(key);
        self.dirty = true;
        let result = (|| {
            let unchanged = !std::fs::symlink_metadata(path)
                .is_ok_and(|metadata| metadata.file_type().is_symlink())
                && super::super::fingerprint::matches(path, &entry.hash)?;
            if unchanged {
                std::fs::remove_file(path)?;
                changed.files.push(path.into());
            }
            let mut changed_path = unchanged;
            if let Some(backup) = &entry.backup
                && !exists(path)
                && exists(backup)
            {
                super::super::restore::no_clobber(backup, path)?;
                changed_path = true;
                changed.files.push(path.into());
            }
            if changed_path {
                sync_parent(path)?;
            }
            remove_empty(&entry.created_dirs);
            Ok::<_, io::Error>(())
        })();
        if let Err(error) = result {
            self.files.insert(key.into(), entry);
            return Err(error);
        }
        self.finish_file()
    }

    /// The user's original is gone, so restoring it can never succeed.
    /// Retrying would warn on every sync: take back what is still Mandara's,
    /// keep a file changed since, and stop owning the path.
    fn forget_file(
        &mut self,
        key: &str,
        path: &Path,
        backup: &Path,
        entry: super::FileEntry,
        changed: &mut SyncReport,
        sync_parent: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let ours = match std::fs::symlink_metadata(path) {
            Ok(metadata) if !metadata.file_type().is_symlink() => {
                super::super::fingerprint::matches(path, &entry.hash)?
            }
            Ok(_) => false,
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(error),
        };
        if ours {
            std::fs::remove_file(path)?;
            sync_parent(path)?;
            changed.files.push(path.into());
        }
        remove_empty(&entry.created_dirs);
        self.files.remove(key);
        self.dirty = true;
        let outcome = if ours {
            "Mandara removed its generated file"
        } else if exists(path) {
            "the file changed since was kept"
        } else {
            "nothing was left at the path"
        };
        // Resolved, not failed: keep it out of the report so the applied
        // record is retired and later syncs stay quiet.
        tracing::info!(
            "app theme {}: original backup {} is missing; {outcome}, so Mandara stopped managing it",
            path.display(),
            backup.display()
        );
        self.checkpoint()
    }
}

#[cfg(test)]
mod tests;
