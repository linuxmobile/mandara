//! Loads the system's fonts into a `fontdb` database. FreeBSD keeps
//! fontconfig's files under `/usr/local/etc/fonts`, where fontdb doesn't
//! look, so there the font folders FreeBSD's packages install into are
//! read directly (the same folders fontdb falls back to, without its
//! warning).
//!
//! Fontconfig owns the desktop's font choices (which family `monospace`
//! means, which faces cover a language), so Mandara asks it instead of
//! carrying its own lists. The `fc-*` tools come with fontconfig; where
//! they are missing the callers keep their own fallbacks.

use std::collections::{BTreeSet, HashMap};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

/// Font folders on FreeBSD: packages, then the user's own.
#[cfg(target_os = "freebsd")]
const FREEBSD_DIRS: [&str; 1] = ["/usr/local/share/fonts"];

/// Families kept per language: enough for weight and style coverage
/// without making every fallback lookup scan the whole font list.
const LANGUAGE_FAMILIES: usize = 4;

pub fn load(db: &mut fontdb::Database) {
    #[cfg(target_os = "freebsd")]
    {
        for dir in FREEBSD_DIRS {
            db.load_fonts_dir(dir);
        }
        if let Some(home) = dirs::home_dir() {
            db.load_fonts_dir(home.join(".fonts"));
            db.load_fonts_dir(home.join(".local/share/fonts"));
        }
    }
    #[cfg(not(target_os = "freebsd"))]
    db.load_system_fonts();
}

fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    cell.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One fontconfig query's output lines (empty when the tool is missing).
fn lines(bin: &str, args: &[&str]) -> Vec<String> {
    let Ok(out) = Command::new(bin).args(args).output() else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

/// The family fontconfig matches for `generic` (`monospace`, `sans-serif`).
///
/// Cached: fontconfig's configuration doesn't change under a running shell.
pub fn preferred_family(generic: &str) -> Option<String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(hit) = lock(cache).get(generic).cloned() {
        return hit;
    }
    let family = lines("fc-match", &["-f", "%{family[0]}", generic]).into_iter().next();
    lock(cache).insert(generic.to_string(), family.clone());
    family
}

/// fontconfig's family preference order (`fc-match -s`), read once.
fn preferred_sans() -> &'static [String] {
    static ORDER: OnceLock<Vec<String>> = OnceLock::new();
    ORDER.get_or_init(|| lines("fc-match", &["-s", "-f", "%{family[0]}\n", "sans-serif"]))
}

/// Families covering `lang` (an ISO 639 tag such as `ar` or `ko`), the
/// desktop's preferred ones first: what `fc-list` reports covers the
/// language, ordered by `fc-match`'s preference. Empty when fontconfig
/// has nothing for it.
///
/// Cached like [`preferred_family`].
pub fn families_for_language(lang: &str) -> Vec<String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(hit) = lock(cache).get(lang).cloned() {
        return hit;
    }
    let pattern = format!(":lang={lang}");
    let covering: BTreeSet<String> = lines("fc-list", &[&pattern, "family"])
        .into_iter()
        .filter_map(|line| line.split(',').next().map(str::trim).filter(|family| !family.is_empty()).map(str::to_owned))
        .collect();
    let mut families: Vec<String> = Vec::new();
    let mut push = |family: String| {
        if families.len() < LANGUAGE_FAMILIES && !families.iter().any(|f| f.eq_ignore_ascii_case(&family)) {
            families.push(family);
        }
    };
    for family in preferred_sans() {
        if covering.contains(family) {
            push(family.clone());
        }
    }
    for family in covering {
        push(family);
    }
    lock(cache).insert(lang.to_string(), families.clone());
    families
}

#[cfg(test)]
mod tests {
    #[test]
    fn fontconfig_answers_for_the_system() {
        let Some(mono) = super::preferred_family("monospace") else {
            eprintln!("fc-match not installed; skipping");
            return;
        };
        assert!(!mono.is_empty());
        // A second ask is the cached answer.
        assert_eq!(super::preferred_family("monospace"), Some(mono));
        // Whatever covers English, no entry is blank.
        assert!(super::families_for_language("en").iter().all(|family| !family.is_empty()));
    }
}
