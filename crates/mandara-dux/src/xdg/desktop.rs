//! `.desktop` discovery and the vendor application records built from it.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::raster;

use super::dirs::{base_path, ext_path, join_path, lossy_text, read_dir_entries, real_path, Dirs};
use super::exec::window_names;
use super::icons::{VendorIcons, is_vendor_ext};

/// A freedesktop desktop file ID (without `.desktop`) and its
/// `[Desktop Entry]` keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopEntry {
    pub id: String,
    pub keys: HashMap<String, String>,
}

/// Desktop entry references aggregated to one vendor application icon.
#[derive(Clone, Debug, Default)]
pub struct AppRecord {
    pub icons: Vec<String>,
    pub aliases: Vec<String>,
    pub labels: HashMap<String, String>,
    /// Unambiguous window app IDs (`StartupWMClass`, Exec program) to alias
    /// the icon under.
    pub windows: Vec<String>,
}

/// Discovery and build counters.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub counts: HashMap<String, i64>,
}

impl Report {
    /// Increments counter `key` by `amount`.
    pub fn add(&mut self, key: &str, amount: i64) {
        *self.counts.entry(key.to_string()).or_insert(0) += amount;
    }
}

/// Reads and parses the `[Desktop Entry]` section of `path` via bounded
/// [`raster::read_source`].
pub fn read_desktop_entry(path: &str) -> Option<HashMap<String, String>> {
    let data = raster::read_source(Path::new(path)).ok()?;
    let text = lossy_text(&data);

    let mut entry: HashMap<String, String> = HashMap::new();
    let mut in_group = false;
    for raw in text.split('\n') {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        if !in_group {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        entry.entry(key.trim().to_string()).or_insert_with(|| val.trim().to_string());
    }
    Some(entry)
}

/// Collects all `.desktop` entries under `dirs.data/applications`, the first
/// data dir winning per ID.
pub fn desktop_entries(dirs: &Dirs) -> &[DesktopEntry] {
    dirs.entries
        .get_or_init(|| {
            let mut seen: HashMap<String, HashMap<String, String>> = HashMap::new();
            for base in &dirs.data {
                let apps = join_path(&[base, "applications"]);
                if !std::fs::metadata(&apps).map(|m| m.is_dir()).unwrap_or(false) {
                    continue;
                }
                walk_desktop_files(&apps, "", &mut |rel, full| {
                    if !rel.ends_with(".desktop") {
                        return;
                    }
                    let entry_id = rel.replace('/', "-");
                    let entry_id = entry_id.strip_suffix(".desktop").unwrap_or(&entry_id).to_string();
                    if seen.contains_key(&entry_id) {
                        return;
                    }
                    if let Some(entry) = read_desktop_entry(full) {
                        seen.insert(entry_id, entry);
                    }
                });
            }

            let mut entries: Vec<DesktopEntry> = seen.into_iter().map(|(id, keys)| DesktopEntry { id, keys }).collect();
            entries.sort_by(|a, b| a.id.cmp(&b.id));
            entries
        })
        .as_slice()
}

/// Walks `dir` recursively in sorted order (follows a symlinked root, skips
/// symlinked subdirectories).
pub(crate) fn walk_desktop_files(dir: &str, rel_prefix: &str, f: &mut impl FnMut(&str, &str)) {
    let mut subdirs: Vec<String> = Vec::new();
    for (name, is_dir) in read_dir_entries(dir) {
        if is_dir {
            subdirs.push(name);
            continue;
        }
        let rel = if rel_prefix.is_empty() { name.clone() } else { format!("{rel_prefix}/{name}") };
        f(&rel, &join_path(&[dir, &name]));
    }
    for sub in subdirs {
        let next_rel = if rel_prefix.is_empty() { sub.clone() } else { format!("{rel_prefix}/{sub}") };
        walk_desktop_files(&join_path(&[dir, &sub]), &next_rel, f);
    }
}

/// Whether `icon` is an absolute or `~/` home-relative path rather than a
/// theme icon name.
pub fn is_icon_path(icon: &str) -> bool {
    icon.starts_with('/') || icon.starts_with("~/")
}

struct AppItem {
    name: String,
    icon: String,
    entry_id: String,
    label: String,
    windows: Vec<String>,
    shown: bool,
}

struct MissingItem {
    entry_id: String,
    label: String,
    windows: Vec<String>,
    shown: bool,
}

#[derive(Default)]
struct RecordSets {
    icons: HashSet<String>,
    aliases: HashSet<String>,
    labels: HashMap<String, String>,
}

fn add(report: &mut Option<&mut Report>, key: &str, amount: i64) {
    if let Some(report) = report.as_deref_mut() {
        report.add(key, amount);
    }
}

/// Extracts the requested vendor application icons and metadata from
/// [`desktop_entries`].
pub fn vendor_apps(dirs: &Dirs, icons: Option<&VendorIcons<'_>>, mut report: Option<&mut Report>, iconless: bool) -> HashMap<String, AppRecord> {
    let mut entries: Vec<AppItem> = Vec::new();
    let mut missing: Vec<MissingItem> = Vec::new();

    for de in desktop_entries(dirs) {
        add(&mut report, "entries", 1);
        if let Some(t) = de.keys.get("Type")
            && t != "Application"
        {
            add(&mut report, "entries-not-app", 1);
            continue;
        }
        if de.keys.get("Hidden").is_some_and(|v| v.eq_ignore_ascii_case("true")) {
            add(&mut report, "entries-hidden", 1);
            continue;
        }
        let icon = de.keys.get("Icon").cloned().unwrap_or_default();
        if icon.is_empty() {
            add(&mut report, "entries-no-icon", 1);
            missing.push(MissingItem {
                entry_id: de.id.clone(),
                label: de.keys.get("Name").cloned().unwrap_or_default(),
                windows: window_names(&de.keys),
                shown: shown(&de.keys),
            });
            continue;
        }
        add(&mut report, "entries-visible", 1);
        let mut name = icon.clone();
        if is_icon_path(&icon) {
            name = base_path(&icon);
        }
        let ext = ext_path(&name);
        let stem = name.strip_suffix(ext.as_str()).unwrap_or(&name).to_string();
        if is_vendor_ext(&ext.to_lowercase()) && !stem.is_empty() {
            name = stem;
        }
        entries.push(AppItem {
            name,
            icon,
            entry_id: de.id.clone(),
            label: de.keys.get("Name").cloned().unwrap_or_default(),
            windows: window_names(&de.keys),
            shown: shown(&de.keys),
        });
    }

    let mut files: HashMap<String, HashSet<String>> = HashMap::new();
    for it in &entries {
        if !is_icon_path(&it.icon) {
            continue;
        }
        let set = files.entry(it.name.clone()).or_default();
        let expanded = match icons {
            Some(icons) => icons.expand(&it.icon),
            None => {
                if let Some(rest) = it.icon.strip_prefix("~/") {
                    join_path(&[&dirs.home, rest])
                } else {
                    it.icon.clone()
                }
            }
        };
        set.insert(real_path(&expanded));
    }

    let mut builders: HashMap<String, RecordSets> = HashMap::new();
    // Maps a window name to every icon name an entry would give it; a
    // NoDisplay entry (a helper or daemon) can make a name ambiguous but
    // never claims one alone.
    let mut claims: HashMap<String, HashSet<String>> = HashMap::new();
    let mut offered: HashSet<String> = HashSet::new();
    fn claim(claims: &mut HashMap<String, HashSet<String>>, offered: &mut HashSet<String>, window: &str, target: &str, shown: bool) {
        claims.entry(window.to_string()).or_default().insert(target.to_string());
        if shown {
            offered.insert(window.to_string());
        }
    }
    for it in &entries {
        let mut name = it.name.clone();
        if is_icon_path(&it.icon) && files.get(&name).map_or(0, HashSet::len) > 1 {
            name = it.entry_id.clone();
        }
        let rec = builders.entry(name.clone()).or_default();
        rec.icons.insert(it.icon.clone());
        rec.labels.insert(it.entry_id.clone(), it.label.clone());
        if it.entry_id != name {
            rec.aliases.insert(it.entry_id.clone());
        }
        for w in &it.windows {
            claim(&mut claims, &mut offered, w, &name, it.shown);
        }
    }
    for m in &missing {
        for w in &m.windows {
            claim(&mut claims, &mut offered, w, &m.entry_id, m.shown);
        }
    }

    // A window name is kept only when one icon claims it and no app or entry
    // already owns it.
    let mut owned: HashSet<String> = HashSet::with_capacity(builders.len() + entries.len() + missing.len());
    owned.extend(builders.keys().cloned());
    owned.extend(entries.iter().map(|it| it.entry_id.clone()));
    owned.extend(missing.iter().map(|m| m.entry_id.clone()));
    let mut windows: HashMap<String, Vec<String>> = HashMap::new();
    for (w, targets) in &claims {
        if targets.len() != 1 || owned.contains(w) || !offered.contains(w) {
            continue;
        }
        for target in targets {
            windows.entry(target.clone()).or_default().push(w.clone());
        }
    }
    for list in windows.values_mut() {
        list.sort();
    }

    let mut wanted: HashMap<String, AppRecord> = HashMap::with_capacity(builders.len());
    for (name, b) in builders {
        wanted.insert(
            name.clone(),
            AppRecord {
                icons: sorted_keys(&b.icons),
                aliases: sorted_keys(&b.aliases),
                labels: b.labels,
                windows: windows.get(&name).cloned().unwrap_or_default(),
            },
        );
    }

    if iconless {
        let mut taken: HashSet<String> = HashSet::with_capacity(wanted.len());
        for (name, rec) in &wanted {
            taken.insert(name.clone());
            for alias in &rec.aliases {
                taken.insert(alias.clone());
            }
        }
        for m in &missing {
            if !taken.contains(&m.entry_id) {
                let mut labels = HashMap::new();
                labels.insert(m.entry_id.clone(), m.label.clone());
                wanted.insert(
                    m.entry_id.clone(),
                    AppRecord {
                        icons: Vec::new(),
                        aliases: Vec::new(),
                        labels,
                        windows: windows.get(&m.entry_id).cloned().unwrap_or_default(),
                    },
                );
            }
        }
    }
    wanted
}

/// Whether an entry appears in menus (not `NoDisplay`).
fn shown(keys: &HashMap<String, String>) -> bool {
    !keys.get("NoDisplay").is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

fn sorted_keys(map: &HashSet<String>) -> Vec<String> {
    if map.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = map.iter().cloned().collect();
    out.sort();
    out
}

/// The ordered candidate names for an app's glyph: icon name, `Icon=`
/// basenames, then entry aliases.
pub fn glyph_names(name: &str, record: &AppRecord) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(1 + record.icons.len() + record.aliases.len());
    names.push(name.to_string());
    let mut icons = record.icons.clone();
    icons.sort();
    for icon in icons {
        let base = base_path(&icon);
        let ext = ext_path(&base);
        let stem = base.strip_suffix(ext.as_str()).unwrap_or(&base);
        if is_vendor_ext(&ext.to_lowercase()) && !stem.is_empty() {
            names.push(stem.to_string());
        } else {
            names.push(base);
        }
    }
    let mut aliases = record.aliases.clone();
    aliases.sort();
    names.extend(aliases);
    names
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{fixture_env, write_file};
    use super::*;

    #[test]
    fn desktop_entries_and_vendor_apps() {
        let (env, tmp, _, data_home) = fixture_env("desktop");
        let dirs = Dirs::new(&env);
        assert_eq!(desktop_entries(&dirs).len(), 22);

        let icons = VendorIcons::new(&dirs, &["Stock".to_string()]);
        let mut rep = Report::default();
        let apps = vendor_apps(&dirs, Some(&icons), Some(&mut rep), false);
        assert_eq!(rep.counts.get("entries"), Some(&22));
        assert_eq!(rep.counts.get("entries-visible"), Some(&19));
        assert_eq!(rep.counts.get("entries-hidden"), Some(&1));
        assert_eq!(rep.counts.get("entries-no-icon"), Some(&1));
        assert_eq!(rep.counts.get("entries-not-app"), Some(&1));

        let alpha = apps.get("alpha").expect("alpha record");
        assert!(alpha.aliases.contains(&"twin".to_string()));
        let zipped = apps.get("zipped").expect("zipped record");
        assert!(zipped.aliases.contains(&"actions".to_string()), "actions action section Icon=ghost must be ignored");
        let nobox = apps.get("nobox").expect("nobox record");
        assert!(nobox.aliases.contains(&"kde-nested".to_string()));

        // A user entry shadows a system entry.
        write_file(
            Path::new(&join_path(&[&data_home, "applications", "styled.desktop"])),
            b"[Desktop Entry]\nType=Application\nName=styled\nIcon=styled\nHidden=true\n",
        );
        let dirs2 = Dirs::new(&env);
        let mut rep2 = Report::default();
        let apps2 = vendor_apps(&dirs2, Some(&VendorIcons::new(&dirs2, &[])), Some(&mut rep2), false);
        assert_eq!(rep2.counts.get("entries-hidden"), Some(&2));
        assert!(!apps2.contains_key("styled"), "shadowed hidden styled app should not appear");

        // Two distinct absolute files sharing one basename become two apps
        // keyed by entry ID.
        let one = join_path(&[&tmp.to_string_lossy(), "one", "icon.svg"]);
        let two = join_path(&[&tmp.to_string_lossy(), "two", "icon.svg"]);
        write_file(Path::new(&one), b"<svg/>");
        write_file(Path::new(&two), b"<svg/>");
        write_file(Path::new(&join_path(&[&data_home, "applications", "one-app.desktop"])), format!("[Desktop Entry]\nType=Application\nIcon={one}\n").as_bytes());
        write_file(Path::new(&join_path(&[&data_home, "applications", "two-app.desktop"])), format!("[Desktop Entry]\nType=Application\nIcon={two}\n").as_bytes());
        let dirs3 = Dirs::new(&env);
        let apps3 = vendor_apps(&dirs3, Some(&VendorIcons::new(&dirs3, &[])), None, true);
        assert!(!apps3.contains_key("icon"), "colliding basename should split by entry ID");
        assert!(apps3.contains_key("one-app"));
        assert!(apps3.contains_key("two-app"));
        assert!(apps3.contains_key("plain"), "iconless=true should include plain");

        assert!(is_icon_path("/a/b.png") && is_icon_path("~/a.png") && !is_icon_path("alpha"));
        assert_eq!(glyph_names("alpha", alpha), vec!["alpha", "alpha", "hidden", "twin"]);
    }
}
