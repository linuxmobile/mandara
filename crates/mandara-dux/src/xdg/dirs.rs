//! XDG base directory resolution and slash-path helpers.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use crate::raster;

use super::cache::Lookups;
use super::desktop::DesktopEntry;
use super::stat::system_file;

pub const MARKER: &str = ".dux-icons-build";
pub const LOOKUPS_VERSION: u64 = 7;
pub const LOOKUPS_FILE: &str = "dux-icons/lookups.json";
pub const SYMBOLIC_SUFFIX: &str = "-symbolic.svg";
pub const OWN_THEME_GLOBS: &[&str] = &["dux-icons*", "*-dms-*"];
pub const MIME_FILES: &[&str] = &["generic-icons", "types", "aliases"];

/// XDG base directories and icon search paths, resolved from an environment map.
pub struct Dirs {
    pub home: String,
    pub data_home: String,
    pub cache_home: String,
    pub data: Vec<String>,
    pub lookups: Option<Lookups>,
    pub(crate) entries: OnceLock<Vec<DesktopEntry>>,
    pub(crate) roots: OnceLock<Vec<String>>,
}

impl Dirs {
    /// Resolves the XDG base directories from `env`, matching the XDG Base
    /// Directory specification and Flatpak defaults.
    pub fn new(env: &HashMap<String, String>) -> Self {
        let mut home = env.get("HOME").map(String::as_str).unwrap_or("").to_string();
        if home.is_empty() {
            home = std::env::var("HOME").ok().filter(|h| !h.is_empty()).unwrap_or_else(|| "/".to_string());
        }
        let home = clean_path(&home);

        let mut data_home = abs_path(env.get("XDG_DATA_HOME").map(String::as_str).unwrap_or(""));
        if data_home.is_empty() {
            data_home = join_path(&[&home, ".local", "share"]);
        }
        let mut cache_home = abs_path(env.get("XDG_CACHE_HOME").map(String::as_str).unwrap_or(""));
        if cache_home.is_empty() {
            cache_home = join_path(&[&home, ".cache"]);
        }

        let mut raw: Vec<String> = Vec::new();
        for p in env.get("XDG_DATA_DIRS").map(String::as_str).unwrap_or("").split(':') {
            if p.starts_with('/') {
                raw.push(clean_path(p));
            }
        }
        if raw.is_empty() {
            raw = vec![
                "/usr/local/share".to_string(),
                "/usr/share".to_string(),
                join_path(&[&data_home, "flatpak", "exports", "share"]),
                "/var/lib/flatpak/exports/share".to_string(),
            ];
        }

        let mut seen: HashSet<String> = HashSet::with_capacity(1 + raw.len());
        let mut data = Vec::with_capacity(1 + raw.len());
        for p in std::iter::once(data_home.clone()).chain(raw) {
            if seen.insert(p.clone()) {
                data.push(p);
            }
        }

        Self { home, data_home, cache_home, data, lookups: None, entries: OnceLock::new(), roots: OnceLock::new() }
    }

    /// Constructs from the current process environment.
    pub fn from_env() -> Self {
        let env: HashMap<String, String> = std::env::vars().collect();
        Self::new(&env)
    }

    /// The ordered icon theme search bases: `data_home/icons`, `~/.icons`,
    /// then `icons` under each system data dir.
    pub fn icon_bases(&self) -> Vec<String> {
        let mut bases = Vec::with_capacity(self.data.len() + 1);
        bases.push(join_path(&[self.data.first().map(String::as_str).unwrap_or(""), "icons"]));
        bases.push(join_path(&[&self.home, ".icons"]));
        for p in self.data.iter().skip(1) {
            bases.push(join_path(&[p, "icons"]));
        }
        bases
    }

    /// The real paths inside which icon-by-name lookups may resolve.
    pub fn icon_roots(&self) -> &[String] {
        self.roots.get_or_init(|| {
            let mut raw: Vec<String> = Vec::new();
            let mut bases: Vec<String> = self.data.clone();
            bases.push(join_path(&[&self.home, ".icons"]));
            for base in &bases {
                raw.push(real_path(base));
                if is_flatpak_export_share(base) {
                    raw.push(real_path(&dir_path(&dir_path(base))));
                }
            }
            raw.push("/nix/store".to_string());
            raw.push("/gnu/store".to_string());

            let mut seen: HashSet<String> = HashSet::with_capacity(raw.len());
            let mut roots = Vec::with_capacity(raw.len());
            for r in raw {
                if seen.insert(r.clone()) {
                    roots.push(r);
                }
            }
            roots
        })
    }

    /// Whether `path` may be read as icon art: inside an icon root, or a
    /// public system file outside home, where packages often link their
    /// hicolor icons.
    pub fn source_allowed(&self, path: &str, roots: &[String]) -> bool {
        if within(path, roots) {
            return true;
        }
        system_file(Path::new(path)) && !within(path, &[real_path(&self.home)])
    }
}

fn abs_path(value: &str) -> String {
    if value.starts_with('/') { clean_path(value) } else { String::new() }
}

fn is_flatpak_export_share(p: &str) -> bool {
    let cleaned = clean_path(p);
    let parts: Vec<&str> = cleaned.trim_start_matches('/').split('/').collect();
    let n = parts.len();
    n >= 3 && parts[n - 3] == "flatpak" && parts[n - 2] == "exports" && parts[n - 1] == "share"
}

/// Resolves symlinks in `path` while tolerating nonexistent trailing
/// components.
pub fn real_path(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let mut path = path.to_string();
    if !path.starts_with('/')
        && let Ok(cwd) = std::env::current_dir()
    {
        let cwd = cwd.to_string_lossy().into_owned();
        path = join_path(&[&cwd, &path]);
    }
    if let Ok(resolved) = std::fs::canonicalize(&path) {
        return resolved.to_string_lossy().into_owned();
    }

    let mut parts: Vec<String> = split_components(&path);
    let mut cur = "/".to_string();
    let mut links = 0usize;
    let mut i = 0usize;
    while i < parts.len() {
        let part = parts[i].clone();
        if part.is_empty() || part == "." {
            i += 1;
            continue;
        }
        if part == ".." {
            cur = dir_path(&cur);
            i += 1;
            continue;
        }
        let next = join_path(&[&cur, &part]);
        let Ok(meta) = std::fs::symlink_metadata(&next) else {
            let mut rest = vec![cur.clone(), part.clone()];
            rest.extend(parts[i + 1..].iter().cloned());
            return join_owned(&rest);
        };
        if meta.file_type().is_symlink() {
            links += 1;
            let target = std::fs::read_link(&next);
            if links > 40 || target.is_err() {
                let mut rest = vec![cur.clone(), part.clone()];
                rest.extend(parts[i + 1..].iter().cloned());
                return join_owned(&rest);
            }
            let target = target.unwrap_or_default();
            let remaining = &parts[i + 1..];
            let target_text = target.to_string_lossy();
            let mut target_parts = split_components(&target_text);
            if target.is_absolute() {
                cur = "/".to_string();
            }
            target_parts.extend(remaining.iter().cloned());
            parts = target_parts;
            i = 0;
            continue;
        }
        cur = next;
        i += 1;
    }
    cur
}

fn join_owned(parts: &[String]) -> String {
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    join_path(&refs)
}

fn split_components(p: &str) -> Vec<String> {
    p.split('/').filter(|part| !part.is_empty()).map(str::to_string).collect()
}

/// Whether `path`, after symlink resolution, lies inside one of `roots`.
pub fn within(path: &str, roots: &[String]) -> bool {
    let real = real_path(path);
    for root in roots {
        let trimmed = root.trim_end_matches('/');
        if trimmed.is_empty() {
            if real.starts_with('/') {
                return true;
            }
            continue;
        }
        if real == trimmed || real.starts_with(&format!("{trimmed}/")) {
            return true;
        }
    }
    false
}

/// Go's `filepath.Clean` for slash paths.
pub fn clean_path(p: &str) -> String {
    if p.is_empty() {
        return ".".to_string();
    }
    let rooted = p.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else if !rooted {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if rooted {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

/// Go's `filepath.Join`: joins the non-empty elements and cleans the result.
pub fn join_path(parts: &[&str]) -> String {
    let joined: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
    if joined.is_empty() {
        return String::new();
    }
    clean_path(&joined.join("/"))
}

/// Go's `filepath.Dir`.
pub fn dir_path(p: &str) -> String {
    match p.rfind('/') {
        None => ".".to_string(),
        Some(0) => "/".to_string(),
        Some(i) => {
            let head = p[..i].trim_end_matches('/');
            if head.is_empty() { "/".to_string() } else { clean_path(head) }
        }
    }
}

/// Go's `filepath.Base`.
pub fn base_path(p: &str) -> String {
    if p.is_empty() {
        return ".".to_string();
    }
    let trimmed = p.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    match trimmed.rfind('/') {
        None => trimmed.to_string(),
        Some(i) => trimmed[i + 1..].to_string(),
    }
}

/// Go's `filepath.Ext`.
pub fn ext_path(p: &str) -> String {
    let bytes = p.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        if bytes[i] == b'/' {
            break;
        }
        if bytes[i] == b'.' {
            return p[i..].to_string();
        }
    }
    String::new()
}

/// Directory entries of `dir` as `(name, is_dir)`, sorted by name like
/// Go's `os.ReadDir` (the entry type is not followed through symlinks).
pub(crate) fn read_dir_entries(dir: &str) -> Vec<(String, bool)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, bool)> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_dir = entry.file_type().ok()?.is_dir();
            Some((name, is_dir))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The text of `path` with invalid UTF-8 replaced and line endings
/// normalized, or `None` when it cannot be read.
pub(crate) fn read_text(path: &str) -> Option<String> {
    raster::read_source(Path::new(path)).ok().map(|data| lossy_text(&data))
}

/// A byte string as text: invalid sequences become U+FFFD and CRLF / CR
/// become LF.
pub(crate) fn lossy_text(data: &[u8]) -> String {
    String::from_utf8_lossy(data).replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::super::icons::VendorIcons;
    use super::super::test_support::{fixture_env, path_string, write_file};
    use super::*;

    #[test]
    fn dirs_env_isolation() {
        let (env, tmp, home, data_home) = fixture_env("dirs");
        let dirs = Dirs::new(&env);
        assert_eq!(dirs.home, home);
        assert_eq!(dirs.data_home, data_home);
        assert_eq!(dirs.cache_home, join_path(&[&path_string(&tmp), "cache"]));
        for d in &dirs.data {
            assert!(d != "/usr/share" && d != "/usr/local/share", "host dir leaked into Dirs.Data: {:?}", dirs.data);
        }
        let want_bases = vec![
            join_path(&[&data_home, "icons"]),
            join_path(&[&home, ".icons"]),
            join_path(&[env.get("XDG_DATA_DIRS").map(String::as_str).unwrap_or(""), "icons"]),
        ];
        assert_eq!(dirs.icon_bases(), want_bases);

        let mut default_env = HashMap::new();
        default_env.insert("HOME".to_string(), home.clone());
        default_env.insert("XDG_DATA_DIRS".to_string(), "relative/only".to_string());
        let def_dirs = Dirs::new(&default_env);
        let want_data = vec![
            join_path(&[&home, ".local", "share"]),
            "/usr/local/share".to_string(),
            "/usr/share".to_string(),
            join_path(&[&home, ".local", "share", "flatpak", "exports", "share"]),
            "/var/lib/flatpak/exports/share".to_string(),
        ];
        assert_eq!(def_dirs.data, want_data);

        let roots = def_dirs.icon_roots();
        assert!(roots.contains(&"/nix/store".to_string()), "missing store roots in {roots:?}");
        assert!(roots.contains(&"/gnu/store".to_string()), "missing store roots in {roots:?}");
        assert!(roots.contains(&"/var/lib/flatpak".to_string()), "missing flatpak base root in {roots:?}");
    }

    #[test]
    fn within_and_symlinks_outside_icon_roots() {
        let (env, tmp, _, data_home) = fixture_env("within");
        let outside = join_path(&[&path_string(&tmp), "private", "secret.svg"]);
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32" cy="32" r="20"/></svg>"#;
        write_file(Path::new(&outside), svg);

        let apps = join_path(&[&data_home, "icons", "hicolor", "scalable", "apps"]);
        std::fs::create_dir_all(&apps).unwrap();
        symlink(&outside, join_path(&[&apps, "leak.svg"])).unwrap();
        let shared = join_path(&[&data_home, "icons", "shared.svg"]);
        write_file(Path::new(&shared), svg);
        let kept = join_path(&[&apps, "kept.svg"]);
        symlink(&shared, &kept).unwrap();

        let dirs = Dirs::new(&env);
        let icons = VendorIcons::new(&dirs, &[]);
        let err = icons.resolve("leak").unwrap_err();
        assert_eq!(err.skip_reason(), Some("not-found"));
        assert_eq!(icons.resolve("kept").unwrap(), kept);
        assert_eq!(icons.resolve(&outside).unwrap(), outside);

        assert!(within(&join_path(&[&data_home, "icons", "future", "icon.svg"]), icons.dirs.icon_roots()));
        assert!(!within(&join_path(&[&path_string(&tmp), "private", "missing.svg"]), icons.dirs.icon_roots()));
    }

    #[test]
    fn symlink_to_system_file_outside_icon_roots() {
        let mut target = String::new();
        for p in ["/etc/os-release", "/usr/lib/os-release", "/etc/hosts"] {
            let real = real_path(p);
            if std::fs::metadata(&real).map(|m| m.is_file()).unwrap_or(false) && system_file(Path::new(&real)) {
                target = real;
                break;
            }
        }
        if target.is_empty() {
            return; // no root-owned world-readable file on this host
        }
        let (env, _, _, data_home) = fixture_env("system-link");
        let link = join_path(&[&data_home, "icons", "hicolor", "48x48", "apps", "firefox.png"]);
        std::fs::create_dir_all(dir_path(&link)).unwrap();
        symlink(&target, &link).unwrap();

        let dirs = Dirs::new(&env);
        let icons = VendorIcons::new(&dirs, &[]);
        assert_eq!(icons.resolve("firefox").unwrap(), link);
    }
}
