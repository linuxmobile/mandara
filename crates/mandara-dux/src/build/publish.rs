//! Publishing the generated theme to disk, safely and atomically where the
//! platform allows.

use std::io::Write as _;
use std::path::Path;

use crate::error::{DuxError, Result};
use crate::xdg;

use super::{PRODUCT, Theme};

/// Whether `child` is `root` or inside it, by path components.
pub fn is_equal_or_inside(child: &str, root: &str) -> bool {
    if child == root {
        return true;
    }
    Path::new(child).strip_prefix(root).is_ok()
}

/// Validates that `out` can safely be written or atomically replaced.
pub fn check_out_dir(out: &str, root_dir: &str) -> Result<()> {
    if std::fs::symlink_metadata(out).is_ok_and(|info| info.file_type().is_symlink()) {
        return Err(DuxError::build(format!("refusing --out {out}: it is a symlink")));
    }
    let resolved = xdg::real_path(out);
    if !root_dir.is_empty() {
        let root_resolved = xdg::real_path(root_dir);
        if !root_resolved.is_empty() && is_equal_or_inside(&resolved, &root_resolved) {
            return Err(DuxError::build(format!("refusing --out {out}: it is inside the checkout {root_dir}")));
        }
    }
    if Path::new(&resolved).parent().is_none_or(|parent| parent == Path::new(&resolved)) {
        return Err(DuxError::build(format!("refusing --out {out}")));
    }
    match std::fs::symlink_metadata(out) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(DuxError::build(format!("refusing --out {out}: {err}"))),
        Ok(info) => {
            if !info.is_dir() {
                return Err(DuxError::build(format!("refusing --out {out}: it exists and is not a directory")));
            }
        }
    }
    let marker = xdg::dirs::join_path(&[out, xdg::MARKER]);
    if std::fs::symlink_metadata(&marker).is_ok_and(|info| info.is_file()) {
        return Ok(());
    }
    let entries = std::fs::read_dir(out).map_err(|err| DuxError::build(format!("refusing --out {out}: {err}")))?;
    if entries.count() > 0 {
        return Err(DuxError::build(format!("refusing --out {out}: it holds files that {PRODUCT} did not build (no {} marker)", xdg::MARKER)));
    }
    Ok(())
}

fn write_perm_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(path)?;
    file.write_all(data)?;
    file.flush()
}

fn unique_sibling(parent: &Path, base: &str, kind: &str) -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    format!("{}/.{base}.{kind}-{}-{nanos}", parent.display(), std::process::id())
}

/// Atomically writes `theme` and `index` to `out`.
///
/// The atomic rename-exchange the original uses on Linux is not available
/// through the standard library, so this takes its documented fallback: move
/// the old theme aside, move the new one in, and put the old one back if that
/// fails.
pub fn publish(out: &str, root_dir: &str, theme: &Theme, index: &str) -> Result<()> {
    check_out_dir(out, root_dir)?;
    let out_path = Path::new(out);
    let parent = out_path.parent().unwrap_or(Path::new("."));
    let base = out_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    std::fs::create_dir_all(parent).map_err(|err| DuxError::build(format!("cannot write to {}: {err}", parent.display())))?;

    let tmp = unique_sibling(parent, &base, "tmp");
    std::fs::create_dir(&tmp).map_err(|err| DuxError::build(format!("cannot write to {}: {err}", parent.display())))?;
    let cleanup_tmp = tmp.clone();
    let result = (|| -> Result<()> {
        // Match the process umask without changing it.
        let probe = Path::new(&tmp).join(".umask-probe");
        if std::fs::create_dir(&probe).is_ok() {
            if let Ok(info) = std::fs::metadata(&probe) {
                use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(info.mode() & 0o777));
            }
            let _ = std::fs::remove_dir(&probe);
        }

        let mut made: std::collections::HashSet<String> = std::collections::HashSet::from([tmp.clone()]);
        let mut ensure_dir = |dir: &str| -> Result<()> {
            if made.contains(dir) {
                return Ok(());
            }
            std::fs::create_dir_all(dir).map_err(|err| DuxError::build(format!("cannot publish to {out}: {err}")))?;
            made.insert(dir.to_string());
            Ok(())
        };

        let mut file_keys: Vec<&String> = theme.files.keys().collect();
        file_keys.sort();
        for rel in file_keys {
            let dst = Path::new(&tmp).join(rel);
            let dir = dst.parent().unwrap_or(Path::new(&tmp)).display().to_string();
            ensure_dir(&dir)?;
            write_perm_file(&dst, &theme.files[rel]).map_err(|err| DuxError::build(format!("cannot publish to {out}: {err}")))?;
        }
        let mut link_keys: Vec<&String> = theme.links.keys().collect();
        link_keys.sort();
        for rel in link_keys {
            let dst = Path::new(&tmp).join(rel);
            let dir = dst.parent().unwrap_or(Path::new(&tmp)).display().to_string();
            ensure_dir(&dir)?;
            std::os::unix::fs::symlink(&theme.links[rel], &dst).map_err(|err| DuxError::build(format!("cannot publish to {out}: {err}")))?;
        }
        write_perm_file(&Path::new(&tmp).join(xdg::MARKER), super::MARKER_TEXT.as_bytes()).map_err(|err| DuxError::build(format!("cannot publish to {out}: {err}")))?;
        write_perm_file(&Path::new(&tmp).join("index.theme"), index.as_bytes()).map_err(|err| DuxError::build(format!("cannot publish to {out}: {err}")))?;

        check_out_dir(out, root_dir)?;
        if !Path::new(out).exists() {
            return std::fs::rename(&tmp, out).map_err(|err| DuxError::build(format!("cannot publish to {out}: {err}")));
        }
        let old = unique_sibling(parent, &base, "old");
        std::fs::rename(out, &old).map_err(|err| DuxError::build(format!("cannot publish to {out}: {err}")))?;
        if let Err(err) = std::fs::rename(&tmp, out) {
            let _ = std::fs::rename(&old, out);
            return Err(DuxError::build(format!("cannot publish to {out}: {err}")));
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(())
    })();
    if Path::new(&cleanup_tmp).exists() {
        let _ = std::fs::remove_dir_all(&cleanup_tmp);
    }
    result
}
