//! Symbolic glyph resolution: the project's own curated sets and installed
//! themes.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::assets::Assets;
use crate::error::{DuxError, Result};

use super::dirs::{Dirs, clean_path, ext_path, join_path, read_dir_entries, read_text, OWN_THEME_GLOBS, SYMBOLIC_SUFFIX};
use super::icons::{is_published, is_regular_follow};
use super::lock;

/// A read-only view of a source tree: an [`Assets`] root plus the prefix that
/// paths inside it are relative to (the original's `fs.FS` and `fs.Sub`).
#[derive(Clone, Debug)]
pub struct GlyphSource {
    assets: Assets,
    prefix: String,
}

impl GlyphSource {
    /// Reads paths relative to the root of `assets`.
    pub fn new(assets: Assets) -> Self {
        Self { assets, prefix: String::new() }
    }

    /// Reads paths relative to `prefix` inside `assets`.
    pub fn sub(assets: Assets, prefix: &str) -> Self {
        Self { assets, prefix: clean_path(prefix) }
    }

    fn full(&self, rel: &str) -> String {
        let rel = clean_path(rel);
        if self.prefix.is_empty() || self.prefix == "." { rel } else { join_path(&[&self.prefix, &rel]) }
    }

    /// Whether `rel` exists as a file.
    pub fn exists(&self, rel: &str) -> bool {
        self.assets.exists(&self.full(rel))
    }

    /// The bytes of `rel`, if it exists.
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        self.assets.read(&self.full(rel))
    }

    /// The file names directly under `rel`, sorted.
    pub fn read_dir(&self, rel: &str) -> Vec<String> {
        self.assets.read_dir(&self.full(rel))
    }
}

#[derive(Default)]
struct GlyphsCache {
    curated: Option<HashMap<String, String>>,
    curated_err: Option<DuxError>,
    symbolic: Option<HashMap<String, String>>,
    themed: Option<HashMap<String, String>>,
}

/// Resolves monochrome/symbolic glyphs from `src` (embedded or on disk) and
/// installed themes.
pub struct Glyphs<'a> {
    pub src: Option<GlyphSource>,
    pub dirs: &'a Dirs,
    cache: Mutex<GlyphsCache>,
}

impl<'a> Glyphs<'a> {
    /// Constructs a resolver backed by `src` (rooted at its tree) and `dirs`.
    pub fn new(src: Option<GlyphSource>, dirs: &'a Dirs) -> Self {
        Self { src, dirs, cache: Mutex::new(GlyphsCache::default()) }
    }

    /// Reads a file inside the source tree (for example a path returned by
    /// [`own`](Self::own) or [`curated`](Self::curated)).
    pub fn read_src(&self, rel: &str) -> Result<Vec<u8>> {
        self.src.as_ref().and_then(|src| src.read(rel)).ok_or_else(|| DuxError::skip("not-found"))
    }

    /// The relative path inside the source for our own symbolic glyph
    /// (`<name>-symbolic.svg`), if present.
    pub fn own(&self, name: &str) -> Option<String> {
        let src = self.src.as_ref()?;
        let rel = join_path(&["art", "symbolic", &format!("{name}{SYMBOLIC_SUFFIX}")]);
        if src.exists(&rel) { Some(rel) } else { None }
    }

    fn curated_index(&self) -> Result<HashMap<String, String>> {
        {
            let cache = lock(&self.cache);
            if let Some(index) = &cache.curated {
                return Ok(index.clone());
            }
            if let Some(err) = &cache.curated_err {
                return Err(err.clone());
            }
        }

        let mut index: HashMap<String, String> = HashMap::new();
        if let Some(src) = &self.src {
            for name in src.read_dir("mono/apps") {
                if !src.exists(&join_path(&["mono", "apps", &name])) || ext_path(&name) != ".svg" {
                    continue;
                }
                let stem = name.strip_suffix(".svg").unwrap_or(&name).to_lowercase();
                index.entry(stem).or_insert_with(|| join_path(&["mono", "apps", &name]));
            }

            let aliases_path = "mono/aliases.json";
            let aliases_err = match src.read(aliases_path) {
                Some(raw) => load_curated_aliases(&raw, aliases_path, &mut index).err(),
                None if src.exists(aliases_path) => Some(DuxError::build(format!("cannot read {aliases_path}: unreadable"))),
                None => None,
            };
            if let Some(err) = aliases_err {
                {
                    let mut cache = lock(&self.cache);
                    cache.curated_err = Some(err.clone());
                }
                return Err(err);
            }
        }

        let mut cache = lock(&self.cache);
        if cache.curated.is_none() {
            cache.curated = Some(index);
        }
        Ok(cache.curated.clone().unwrap_or_default())
    }

    /// The relative path inside the source for the first matching curated
    /// glyph in `mono/apps`.
    pub fn curated(&self, names: &[String]) -> Result<String> {
        let index = self.curated_index()?;
        for name in names {
            if let Some(found) = index.get(&name.to_lowercase()) {
                return Ok(found.clone());
            }
        }
        Ok(String::new())
    }

    fn symbolic_index(&self) -> HashMap<String, String> {
        {
            let cache = lock(&self.cache);
            if let Some(index) = &cache.symbolic {
                return index.clone();
            }
        }
        let mut folders: Vec<String> = Vec::new();
        for base in self.dirs.icon_bases() {
            folders.push(join_path(&[&base, "hicolor", "symbolic", "apps"]));
            folders.push(join_path(&[&base, "hicolor", "scalable", "apps"]));
        }
        let index = symbolic_dir_index(&folders);
        let mut cache = lock(&self.cache);
        cache.symbolic.get_or_insert(index).clone()
    }

    fn theme_index(&self) -> HashMap<String, String> {
        {
            let cache = lock(&self.cache);
            if let Some(index) = &cache.themed {
                return index.clone();
            }
        }
        let mut folders: Vec<String> = Vec::new();
        for root in theme_roots(self.dirs) {
            folders.extend(theme_app_dirs(&root));
        }
        let index = symbolic_dir_index(&folders);
        let mut cache = lock(&self.cache);
        cache.themed.get_or_insert(index).clone()
    }

    fn first_match(&self, index: &HashMap<String, String>, names: &[String]) -> Option<String> {
        let roots = self.dirs.icon_roots();
        for name in names {
            if let Some(p) = index.get(&name.to_lowercase())
                && is_regular_follow(p)
                && self.dirs.source_allowed(p, roots)
                && !is_published(p)
            {
                return Some(p.clone());
            }
        }
        None
    }

    fn lookup(&self, kind: &str, names: &[String], build_index: impl Fn() -> HashMap<String, String>) -> Option<String> {
        let Some(lookups) = self.dirs.lookups.as_ref() else {
            return self.first_match(&build_index(), names);
        };
        let key = std::iter::once(kind.to_string()).chain(names.iter().cloned()).collect::<Vec<String>>().join("\n");
        if let Some(known) = lookups.get_glyph(&key) {
            let known = known?;
            if !known.is_empty() && is_regular_follow(&known) && self.dirs.source_allowed(&known, self.dirs.icon_roots()) {
                return Some(known);
            }
        }
        match self.first_match(&build_index(), names) {
            None => {
                lookups.found_glyph(&key, None);
                None
            }
            Some(found) => {
                lookups.found_glyph(&key, Some(&found));
                Some(found)
            }
        }
    }

    /// The app's own symbolic icon path in hicolor, if any.
    pub fn symbolic(&self, names: &[String]) -> Option<String> {
        self.lookup("symbolic", names, || self.symbolic_index())
    }

    /// A symbolic icon path for the app from an installed third-party theme,
    /// if any.
    pub fn theme_symbolic(&self, names: &[String]) -> Option<String> {
        self.lookup("theme-symbolic", names, || self.theme_index())
    }
}

fn load_curated_aliases(raw: &[u8], aliases_path: &str, index: &mut HashMap<String, String>) -> Result<()> {
    let parsed: serde_json::Value =
        serde_json::from_slice(raw).map_err(|err| DuxError::build(format!("cannot read {aliases_path}: {err}")))?;
    let Some(apps_raw) = parsed.get("apps").and_then(serde_json::Value::as_object) else {
        return Err(DuxError::build(format!(
            "{aliases_path} must be {{\"apps\": {{\"<glyph>\": [\"<icon name>\", ...]}}}}"
        )));
    };
    let mut stems: Vec<&String> = apps_raw.keys().collect();
    stems.sort();
    for stem in stems {
        let target = index.get(&stem.to_lowercase()).cloned();
        let names_list = apps_raw.get(stem).and_then(serde_json::Value::as_array);
        let (Some(target), Some(names_list)) = (target, names_list) else {
            return Err(DuxError::build(format!("{aliases_path}: '{stem}' must name a file in mono/apps and list icon names")));
        };
        for n in names_list {
            let Some(name) = n.as_str() else {
                return Err(DuxError::build(format!("{aliases_path}: '{stem}' must name a file in mono/apps and list icon names")));
            };
            index.entry(name.to_lowercase()).or_insert_with(|| target.clone());
        }
    }
    Ok(())
}

fn symbolic_dir_index(folders: &[String]) -> HashMap<String, String> {
    let mut index: HashMap<String, String> = HashMap::new();
    for folder in folders {
        for name in super::cache::list_names(folder) {
            if let Some(stem) = name.strip_suffix(SYMBOLIC_SUFFIX)
                && !stem.is_empty()
            {
                index.entry(stem.to_lowercase()).or_insert_with(|| join_path(&[folder, &name]));
            }
        }
    }
    index
}

/// An installed theme's application directories, ordered: symbolic first,
/// scalable next, then largest pixels.
pub fn theme_app_dirs(root: &str) -> Vec<String> {
    let Some(text) = read_text(&join_path(&[root, "index.theme"])) else {
        return Vec::new();
    };

    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut section = String::new();
    for line in text.split('\n') {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_string();
        } else if !section.is_empty()
            && let Some((k, v)) = line.split_once('=')
        {
            sections.entry(section.clone()).or_default().entry(k.trim().to_string()).or_insert_with(|| v.trim().to_string());
        }
    }

    let head = sections.get("Icon Theme");
    let head_value = |key: &str| head.and_then(|h| h.get(key)).map(String::as_str).unwrap_or("");
    let mut seen_dirs: HashMap<String, bool> = HashMap::new();
    let mut listed: Vec<String> = Vec::new();
    for list_key in ["Directories", "ScaledDirectories"] {
        for item in head_value(list_key).split(',') {
            let d = item.trim();
            if !d.is_empty() && seen_dirs.insert(d.to_string(), true).is_none() {
                listed.push(d.to_string());
            }
        }
    }

    struct AppDirEntry {
        not_symbolic: bool,
        not_scalable: bool,
        neg_pixels: i64,
        rel: String,
    }
    let mut ranked: Vec<AppDirEntry> = Vec::new();
    for rel in listed {
        let parts: Vec<&str> = rel.split('/').collect();
        if rel.starts_with('/') || parts.contains(&"..") {
            continue;
        }
        let empty: HashMap<String, String> = HashMap::new();
        let keys = sections.get(&rel).unwrap_or(&empty);
        let key = |name: &str| keys.get(name).map(String::as_str).unwrap_or("");
        if key("Context") != "Applications" && !parts.contains(&"apps") {
            continue;
        }
        let mut pixels: i64 = 0;
        if !key("Size").is_empty()
            && let Ok(sz) = key("Size").parse::<i64>()
            && (0..=100_000).contains(&sz)
        {
            let mut scale: i64 = 1;
            if !key("Scale").is_empty() {
                match key("Scale").parse::<i64>() {
                    Ok(sc) if (0..=1000).contains(&sc) => scale = sc,
                    _ => scale = 0,
                }
            }
            pixels = sz * scale;
        }
        let symbolic = rel.to_lowercase().contains("symbolic");
        ranked.push(AppDirEntry { not_symbolic: !symbolic, not_scalable: key("Type") != "Scalable", neg_pixels: -pixels, rel });
    }

    ranked.sort_by(|a, b| {
        a.not_symbolic
            .cmp(&b.not_symbolic)
            .then_with(|| a.not_scalable.cmp(&b.not_scalable))
            .then_with(|| a.neg_pixels.cmp(&b.neg_pixels))
            .then_with(|| a.rel.cmp(&b.rel))
    });

    ranked.into_iter().map(|r| join_path(&[root, &r.rel])).collect()
}

/// Installed icon themes (excluding hicolor, own themes and published
/// builds), sorted by theme name.
pub fn theme_roots(dirs: &Dirs) -> Vec<String> {
    let mut roots: HashMap<String, Vec<String>> = HashMap::new();
    for base in dirs.icon_bases() {
        for (name, _) in read_dir_entries(&base) {
            if name == "hicolor" || is_own_theme_name(&name) {
                continue;
            }
            let root = join_path(&[&base, &name]);
            if !is_regular_follow(&join_path(&[&root, "index.theme"])) {
                continue;
            }
            if std::fs::metadata(join_path(&[&root, super::dirs::MARKER])).is_ok() {
                continue;
            }
            roots.entry(name).or_default().push(root);
        }
    }

    let mut names: Vec<String> = roots.keys().cloned().collect();
    names.sort_by(|a, b| {
        let (la, lb) = (a.to_lowercase(), b.to_lowercase());
        la.cmp(&lb).then_with(|| a.cmp(b))
    });

    let mut out: Vec<String> = Vec::new();
    for name in names {
        out.extend(roots.remove(&name).unwrap_or_default());
    }
    out
}

fn is_own_theme_name(name: &str) -> bool {
    OWN_THEME_GLOBS.iter().any(|glob| glob_match(glob, name))
}

/// `path.Match` for the `*`-only globs this module uses; `*` matches any run
/// of characters other than `/`.
fn glob_match(pattern: &str, name: &str) -> bool {
    let Some((head, tail)) = pattern.split_once('*') else {
        return pattern == name;
    };
    if !name.starts_with(head) {
        return false;
    }
    let name = &name[head.len()..];
    if tail.is_empty() {
        return !name.contains('/');
    }
    let mut offset = 0usize;
    loop {
        if glob_match(tail, &name[offset..]) {
            return true;
        }
        if offset >= name.len() {
            return false;
        }
        let step = name[offset..].chars().next().map(char::len_utf8).unwrap_or(1);
        if name[offset..offset + step].starts_with('/') {
            return false;
        }
        offset += step;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::dirs::base_path;
    use super::super::test_support::{fixture_env, write_file};
    use super::*;

    fn glyph_source(root: &str) -> GlyphSource {
        GlyphSource::new(Assets::from_dir(root))
    }

    #[test]
    fn glyphs_source_and_themes() {
        let (env, tmp, _, data_home) = fixture_env("glyphs");
        let src = join_path(&[&tmp.to_string_lossy(), "glyph-src"]);
        write_file(Path::new(&join_path(&[&src, "mono", "apps", "Alacritty.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&src, "mono", "apps", "com.mitchellh.ghostty.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&src, "mono", "apps", "com.obsproject.Studio.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&src, "mono", "apps", "slack.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&src, "mono", "apps", "virt-manager.svg"])), b"<svg/>");
        write_file(
            Path::new(&join_path(&[&src, "mono", "aliases.json"])),
            br#"{"apps": {"Alacritty": ["alacritty", "org.alacritty.Alacritty"], "com.mitchellh.ghostty": ["ghostty"], "com.obsproject.Studio": ["obs", "obs-studio"], "slack": ["com.slack.Slack"]}}"#,
        );
        write_file(Path::new(&join_path(&[&src, "art", "symbolic", "dev.duxlabs.files-symbolic.svg"])), b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>");

        let dirs = Dirs::new(&env);
        let glyphs = Glyphs::new(Some(glyph_source(&src)), &dirs);

        assert_eq!(glyphs.own("dev.duxlabs.files"), Some("art/symbolic/dev.duxlabs.files-symbolic.svg".to_string()));
        let data = glyphs.read_src("art/symbolic/dev.duxlabs.files-symbolic.svg").unwrap();
        assert!(String::from_utf8_lossy(&data).contains("<svg"));
        assert_eq!(glyphs.curated(&["nothing".to_string(), "Ghostty".to_string()]).unwrap(), "mono/apps/com.mitchellh.ghostty.svg");
        let cases: [(&str, &str); 5] = [
            ("Alacritty", "mono/apps/Alacritty.svg"),
            ("com.slack.Slack", "mono/apps/slack.svg"),
            ("virt-manager", "mono/apps/virt-manager.svg"),
            ("obs", "mono/apps/com.obsproject.Studio.svg"),
            ("org.gnome.Software", ""),
        ];
        for (name, want) in cases {
            assert_eq!(glyphs.curated(&[name.to_string()]).unwrap(), want, "Curated({name:?})");
        }
        assert_eq!(glyphs.curated(&["google-chrome".to_string()]).unwrap(), "");

        let bad = join_path(&[&tmp.to_string_lossy(), "bad-src"]);
        write_file(Path::new(&join_path(&[&bad, "mono", "apps", "foo.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&bad, "mono", "aliases.json"])), br#"{"apps": {"missing": ["bar"]}}"#);
        let err = Glyphs::new(Some(glyph_source(&bad)), &dirs).curated(&["bar".to_string()]).unwrap_err();
        assert!(matches!(err, DuxError::Build(_)), "expected a build error, got {err:?}");

        let papirus = join_path(&[&data_home, "icons", "Papirus"]);
        write_file(
            Path::new(&join_path(&[&papirus, "index.theme"])),
            b"[Icon Theme]\nName=P\nDirectories=16x16/apps,64x64/apps,16x16/symbolic/apps,22x22/symbolic/apps,\
              16x16/places,scalable/apps,../up/apps\n\
              [16x16/apps]\nSize=16\nContext=Applications\n[64x64/apps]\nSize=64\nContext=Applications\n\
              [16x16/symbolic/apps]\nSize=16\nContext=Applications\n[22x22/symbolic/apps]\nSize=22\n\
              [16x16/places]\nSize=16\nContext=Places\n[scalable/apps]\nSize=64\nType=Scalable\n",
        );
        let got_app_dirs = theme_app_dirs(&papirus);
        let want_rel = ["22x22/symbolic/apps", "16x16/symbolic/apps", "scalable/apps", "64x64/apps", "16x16/apps"];
        let prefix = format!("{papirus}/");
        let got_rel: Vec<String> = got_app_dirs.iter().map(|p| p.strip_prefix(prefix.as_str()).unwrap_or(p).to_string()).collect();
        assert_eq!(got_rel, want_rel);

        for theme in ["aaa-dms-1", "Aardvark", "Beta", "dux-icons"] {
            write_file(
                Path::new(&join_path(&[&data_home, "icons", theme, "index.theme"])),
                format!("[Icon Theme]\nName={theme}\nDirectories=16x16/symbolic/apps\n[16x16/symbolic/apps]\nSize=16\nContext=Applications\n").as_bytes(),
            );
            write_file(Path::new(&join_path(&[&data_home, "icons", theme, "16x16", "symbolic", "apps", "themy-symbolic.svg"])), b"<svg/>");
        }
        write_file(Path::new(&join_path(&[&data_home, "icons", "Aardvark", super::super::dirs::MARKER])), b"dux-icons 1\n");
        let roots = theme_roots(&dirs);
        let base_names: Vec<String> = roots.iter().map(|r| base_path(r)).collect();
        assert_eq!(base_names, vec!["Beta", "Papirus"], "ThemeRoots = {roots:?}");
        let sym = glyphs.theme_symbolic(&["Themy".to_string()]).expect("ThemeSymbolic");
        assert!(sym.contains(&join_path(&["Beta", "16x16", "symbolic", "apps", "themy-symbolic.svg"])), "ThemeSymbolic = {sym:?}");
    }
}
