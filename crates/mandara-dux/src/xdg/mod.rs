//! XDG base directories, desktop entries, icon and glyph lookups, MIME
//! mappings and the lookup cache.
//!
//! Ported from Dux Icons' `internal/xdg` package: the same directory
//! resolution, the same first-match ordering for icon themes, and the same
//! SHA-256 fingerprint over every input a build depends on.

pub mod cache;
pub mod desktop;
pub mod dirs;
pub mod exec;
pub mod glyphs;
pub mod icons;
pub mod mime;
pub mod stat;

pub use cache::{fingerprint, load_lookups, load_recipe, lookup_inputs, lookup_key, write_cache_file, Lookups};
pub use desktop::{desktop_entries, glyph_names, is_icon_path, read_desktop_entry, vendor_apps, AppRecord, DesktopEntry, Report};
pub use dirs::{real_path, within, Dirs, LOOKUPS_FILE, LOOKUPS_VERSION, MARKER, MIME_FILES, OWN_THEME_GLOBS, SYMBOLIC_SUFFIX};
pub use exec::{exec_args, exec_program, window_names};
pub use glyphs::{theme_app_dirs, theme_roots, GlyphSource, Glyphs};
pub use icons::{inherited_theme_icons, is_published, symbolic_shadows, theme_chain, theme_directories, theme_icons, ThemeIcon, VendorIcons, VENDOR_EXTENSIONS};
pub use mime::mime_generic_icons;
pub use stat::{file_content_state, file_state};

use std::sync::{Mutex, MutexGuard};

/// Locks a cache mutex, treating poisoning as a non-issue: every guarded
/// value stays valid after a panic elsewhere.
fn lock<T>(cache: &Mutex<T>) -> MutexGuard<'_, T> {
    cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::dirs::join_path;
    use super::real_path;

    pub fn temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("mandara-dux-xdg-{label}-{}-{stamp}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn fixtures_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("xdg")
    }

    pub fn path_string(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    pub fn fixture_env(label: &str) -> (HashMap<String, String>, PathBuf, String, String) {
        let tmp = PathBuf::from(real_path(&path_string(&temp_dir(label))));
        let home = join_path(&[&path_string(&tmp), "home"]);
        let data_home = join_path(&[&home, ".local", "share"]);
        let cache_home = join_path(&[&path_string(&tmp), "cache"]);
        std::fs::create_dir_all(&data_home).unwrap();
        std::fs::create_dir_all(&cache_home).unwrap();
        let mut env = HashMap::new();
        env.insert("HOME".to_string(), home.clone());
        env.insert("XDG_DATA_HOME".to_string(), data_home.clone());
        env.insert("XDG_DATA_DIRS".to_string(), real_path(&path_string(&fixtures_dir().join("data"))));
        env.insert("XDG_CACHE_HOME".to_string(), cache_home);
        (env, tmp, home, data_home)
    }

    pub fn write_file(path: &Path, content: impl AsRef<[u8]>) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, content).unwrap();
    }

    pub fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            let target = dst.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir(&entry.path(), &target)?;
            } else {
                std::fs::copy(entry.path(), &target)?;
            }
        }
        Ok(())
    }
}
