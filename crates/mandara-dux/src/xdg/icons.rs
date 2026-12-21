
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use crate::raster::{self, PREFERRED_RASTER_SIDE};

use super::cache::list_names;
use super::dirs::{Dirs, dir_path, ext_path, join_path, read_dir_entries, read_text, real_path, within};
use super::lock;

/// Supported vendor icon file extensions in priority order.
pub const VENDOR_EXTENSIONS: &[&str] = &[".svg", ".svgz", ".png", ".xpm"];

pub(crate) fn is_vendor_ext(ext: &str) -> bool {
    VENDOR_EXTENSIONS.contains(&ext)
}

#[derive(Clone, Debug)]
struct IconCandidate {
    is_other_context: bool,
    kind0: i64,
    kind1: i64,
    root_order: usize,
    size_dir: String,
    context: String,
    path: String,
}

/// Resolves desktop `Icon=` values against hicolor, pixmaps, loose icons and
/// listed vendor themes.
pub struct VendorIcons<'a> {
    pub dirs: &'a Dirs,
    pub themes: Vec<String>,
    theme_dirs: Mutex<HashMap<String, Vec<String>>>,
    index: OnceLock<HashMap<String, Vec<IconCandidate>>>,
}

impl<'a> VendorIcons<'a> {
    /// Constructs a resolver for `dirs` and fallback `themes`.
    pub fn new(dirs: &'a Dirs, themes: &[String]) -> Self {
        Self { dirs, themes: themes.to_vec(), theme_dirs: Mutex::new(HashMap::new()), index: OnceLock::new() }
    }

    fn hicolor(&self) -> &HashMap<String, Vec<IconCandidate>> {
        self.index.get_or_init(|| {
            let mut index: HashMap<String, Vec<IconCandidate>> = HashMap::new();
            for (root_order, base) in self.dirs.icon_bases().iter().enumerate() {
                let root = join_path(&[base, "hicolor"]);
                for (size_name, _) in read_dir_entries(&root) {
                    if size_name == "symbolic" || !is_dir_follow(&join_path(&[&root, &size_name])) {
                        continue;
                    }
                    let pixels = parse_size_dir_pixels(&size_name);
                    let scalable = size_name.starts_with("scalable");
                    let size_path = join_path(&[&root, &size_name]);

                    for (ctx_name, _) in read_dir_entries(&size_path) {
                        let ctx_path = join_path(&[&size_path, &ctx_name]);
                        if !is_dir_follow(&ctx_path) {
                            continue;
                        }
                        let is_other = ctx_name != "apps";
                        for (fname, _) in read_dir_entries(&ctx_path) {
                            let ext = ext_path(&fname);
                            let stem = fname.strip_suffix(ext.as_str()).unwrap_or(&fname).to_string();
                            let lower_ext = ext.to_lowercase();
                            if !is_vendor_ext(&lower_ext) {
                                continue;
                            }
                            let (k0, k1) = if lower_ext == ".svg" || lower_ext == ".svgz" {
                                if scalable { (0, 0) } else { (1, -pixels) }
                            } else if lower_ext == ".xpm" {
                                (4, -pixels)
                            } else if pixels >= i64::from(PREFERRED_RASTER_SIDE) {
                                (2, pixels)
                            } else {
                                (3, -pixels)
                            };
                            index.entry(stem).or_default().push(IconCandidate {
                                is_other_context: is_other,
                                kind0: k0,
                                kind1: k1,
                                root_order,
                                size_dir: size_name.clone(),
                                context: ctx_name.clone(),
                                path: join_path(&[&ctx_path, &fname]),
                            });
                        }
                    }
                }
            }

            for candidates in index.values_mut() {
                candidates.sort_by(compare_candidates);
            }
            index
        })
    }

    fn directories(&self, root: &str) -> Vec<String> {
        {
            let cache = lock(&self.theme_dirs);
            if let Some(cached) = cache.get(root) {
                return cached.clone();
            }
        }
        let found: Vec<String> = theme_dirs(root)
            .into_iter()
            .filter(|dir| !dir.rel.to_lowercase().contains("symbolic"))
            .map(|dir| join_path(&[root, &dir.rel]))
            .collect();
        lock(&self.theme_dirs).insert(root.to_string(), found.clone());
        found
    }

    fn themed(&self, name: &str) -> Option<String> {
        for theme in &self.themes {
            for base in self.dirs.icon_bases() {
                let folders = self.directories(&join_path(&[&base, theme]));
                let mut candidates: Vec<String> = Vec::with_capacity(folders.len() * VENDOR_EXTENSIONS.len());
                for folder in folders {
                    for ext in VENDOR_EXTENSIONS {
                        candidates.push(join_path(&[&folder, &format!("{name}{ext}")]));
                    }
                }
                if let Some(found) = self.first(&candidates, false) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// Looks up a scalable `.svg` or `.svgz` icon across the listed vendor
    /// themes for the first matching name.
    pub fn scalable(&self, names: &[String]) -> Option<String> {
        let exts = [".svg", ".svgz"];
        for name in names {
            for theme in &self.themes {
                for base in self.dirs.icon_bases() {
                    let folders = self.directories(&join_path(&[&base, theme]));
                    let mut candidates: Vec<String> = Vec::with_capacity(folders.len() * exts.len());
                    for folder in folders {
                        for ext in exts {
                            candidates.push(join_path(&[&folder, &format!("{name}{ext}")]));
                        }
                    }
                    if let Some(found) = self.first(&candidates, false) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }

    /// Whether `path` belongs to a published dux-icons theme.
    pub fn is_published(&self, path: &str) -> bool {
        crate::xdg::icons::is_published(path)
    }

    fn first(&self, candidates: &[String], anywhere: bool) -> Option<String> {
        let roots: &[String] = if anywhere { &[] } else { self.dirs.icon_roots() };
        for candidate in candidates {
            if is_regular_follow(candidate) && (anywhere || self.dirs.source_allowed(candidate, roots)) && !is_published(candidate) {
                return Some(candidate.clone());
            }
        }
        None
    }

    /// Replaces a leading `~/` in `icon` with `Dirs.home`.
    pub fn expand(&self, icon: &str) -> String {
        match icon.strip_prefix("~/") {
            Some(rest) => join_path(&[&self.dirs.home, rest]),
            None => icon.to_string(),
        }
    }

    /// Locates the source icon file for `icon`, using `Dirs.lookups` when
    /// cached and applicable.
    pub fn resolve(&self, icon: &str) -> crate::error::Result<String> {
        let lookups = self.dirs.lookups.as_ref().filter(|lookups| lookups.themes == self.themes && !icon.contains('/'));
        let Some(lookups) = lookups else {
            return self.resolve_uncached(icon);
        };
        if let Some(known) = lookups.get_resolved(icon) {
            match known {
                None => return Err(crate::error::DuxError::skip("not-found")),
                Some(known) => {
                    if !known.is_empty() && is_regular_follow(&known) && self.dirs.source_allowed(&known, self.dirs.icon_roots()) {
                        return Ok(known);
                    }
                }
            }
        }
        match self.resolve_uncached(icon) {
            Ok(found) => {
                lookups.found(icon, Some(&found));
                Ok(found)
            }
            Err(err) => {
                lookups.found(icon, None);
                Err(err)
            }
        }
    }

    fn resolve_uncached(&self, icon: &str) -> crate::error::Result<String> {
        use crate::error::DuxError;

        if icon.is_empty() || icon.contains('\n') || icon.starts_with("image:") {
            return Err(DuxError::skip("not-found"));
        }
        let icon = self.expand(icon);
        if icon.starts_with('/') {
            return self.first(std::slice::from_ref(&icon), true).ok_or_else(|| DuxError::skip("not-found"));
        }

        let mut names = vec![icon.clone()];
        let ext = ext_path(&icon);
        let stem = icon.strip_suffix(ext.as_str()).unwrap_or(&icon);
        if is_vendor_ext(&ext.to_lowercase()) && !stem.is_empty() {
            names.push(stem.to_string());
        }
        for name in &names {
            if let Some(found) = self.find_inherited(name) {
                return Ok(found);
            }
        }
        for name in &names {
            if let Some(found) = self.themed(name) {
                return Ok(found);
            }
        }
        Err(DuxError::skip("not-found"))
    }

    /// Finds `name` in hicolor, pixmaps or loose icon files, where any
    /// theme's lookup ends.
    fn find_inherited(&self, name: &str) -> Option<String> {
        let mut candidates: Vec<String> = Vec::new();
        if let Some(list) = self.hicolor().get(name) {
            candidates.extend(list.iter().map(|cand| cand.path.clone()));
        }
        for base in &self.dirs.data {
            for e in VENDOR_EXTENSIONS {
                candidates.push(join_path(&[base, "pixmaps", &format!("{name}{e}")]));
            }
        }
        for base in self.dirs.icon_bases() {
            for e in VENDOR_EXTENSIONS {
                candidates.push(join_path(&[&base, &format!("{name}{e}")]));
            }
        }
        self.first(&candidates, false)
    }

    /// Whether `name` already has an icon in hicolor, pixmaps or loose icon
    /// files.
    pub fn inherited(&self, name: &str) -> bool {
        self.find_inherited(name).is_some()
    }
}

fn compare_candidates(a: &IconCandidate, b: &IconCandidate) -> std::cmp::Ordering {
    a.is_other_context
        .cmp(&b.is_other_context)
        .then_with(|| a.kind0.cmp(&b.kind0))
        .then_with(|| a.kind1.cmp(&b.kind1))
        .then_with(|| a.root_order.cmp(&b.root_order))
        .then_with(|| a.size_dir.cmp(&b.size_dir))
        .then_with(|| a.context.cmp(&b.context))
        .then_with(|| a.path.cmp(&b.path))
}

fn parse_size_dir_pixels(name: &str) -> i64 {
    let bytes = name.as_bytes();
    let mut i = 0usize;
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start || i >= bytes.len() || bytes[i] != b'x' {
        return 0;
    }
    let size_digits = &name[start..i];
    i += 1;
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return 0;
    }
    let mut scale: i64 = 1;
    if i < bytes.len() && bytes[i] == b'@' {
        i += 1;
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return 0;
        }
        let Ok(parsed) = name[start..i].parse::<i64>() else {
            return 0;
        };
        if parsed <= 0 || parsed > 1000 {
            return 0;
        }
        scale = parsed;
        if i < bytes.len() && bytes[i] == b'x' {
            i += 1;
        }
    }
    if i != bytes.len() {
        return 0;
    }
    let Ok(size) = size_digits.parse::<i64>() else {
        return 0;
    };
    if size <= 0 || size > 100_000 {
        return 0;
    }
    size * scale
}

#[derive(Clone, Debug)]
struct ThemeDir {
    rel: String,
    context: String,
    size: i64,
    scale: i64,
    pixels: i64,
}

/// The sized directories `root`'s `index.theme` declares, largest first.
fn theme_dirs(root: &str) -> Vec<ThemeDir> {
    let text = read_text(&join_path(&[root, "index.theme"])).unwrap_or_default();

    let mut sizes: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut section = String::new();
    for raw in text.split('\n') {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_string();
        } else if !section.is_empty()
            && let Some((k, val)) = line.split_once('=')
        {
            sizes.entry(section.clone()).or_default().insert(k.trim().to_string(), val.trim().to_string());
        }
    }

    let mut ranked: Vec<ThemeDir> = Vec::new();
    for (rel, keys) in &sizes {
        let Some(size_val) = keys.get("Size") else {
            continue;
        };
        let parts: Vec<&str> = rel.split('/').collect();
        if rel.starts_with('/') || parts.contains(&"..") {
            continue;
        }
        let sz_str = keys.get("MaxSize").filter(|s| !s.is_empty()).unwrap_or(size_val);
        let Ok(sz) = sz_str.parse::<i64>() else {
            continue;
        };
        if sz > 100_000 {
            continue;
        }
        let mut scale: i64 = 1;
        if let Some(sc_str) = keys.get("Scale").filter(|s| !s.is_empty()) {
            match sc_str.parse::<i64>() {
                Ok(sc) if sc <= 1000 => scale = sc,
                _ => continue,
            }
        }
        let size = size_val.parse::<i64>().unwrap_or(0);
        ranked.push(ThemeDir { rel: rel.clone(), context: keys.get("Context").cloned().unwrap_or_default(), size, scale, pixels: sz.wrapping_mul(scale) });
    }
    ranked.sort_by(|a, b| b.pixels.cmp(&a.pixels).then_with(|| a.rel.cmp(&b.rel)));
    ranked
}

/// An installed icon in one format: its largest file, and the files drawn for
/// the sizes asked for.
#[derive(Clone, Debug, Default)]
pub struct ThemeIcon {
    pub ext: String,
    pub largest: Vec<u8>,
    pub sized: HashMap<i64, Vec<u8>>,
}

#[derive(Clone, Debug)]
struct ThemeFile {
    path: String,
    size: i64,
    scale: i64,
}

#[derive(Clone, Debug)]
struct ThemeFolder {
    path: String,
    context: String,
    size: i64,
    scale: i64,
}

/// Reads each icon name `wanted` accepts from the first of `themes` that
/// draws it in a directory of one of `contexts`.
///
/// A theme that only files the name under `MimeTypes` keeps it from the
/// themes after it.
pub fn theme_icons<F: Fn(&str) -> bool>(dirs: &Dirs, themes: &[String], sizes: &[i64], contexts: &[String], wanted: F) -> HashMap<String, ThemeIcon> {
    let mut found: HashMap<String, ThemeIcon> = HashMap::new();
    let mut settled: HashSet<String> = HashSet::new();
    let roots = dirs.icon_roots();
    for (i, theme) in themes.iter().enumerate() {
        if themes[..i].contains(theme) {
            continue;
        }
        let mut drawn: HashMap<String, Vec<ThemeFile>> = HashMap::new();
        let mut file_types: HashSet<String> = HashSet::new();
        for folder in theme_folders(dirs, theme) {
            let is_file_types = folder.context == "MimeTypes";
            if !is_file_types && !contexts.contains(&folder.context) {
                continue;
            }
            for file in dir_names(&folder.path) {
                let ext = ext_path(&file);
                let name = file.strip_suffix(ext.as_str()).unwrap_or(&file).to_string();
                if ext_rank(&file) == VENDOR_EXTENSIONS.len() || settled.contains(&name) || !wanted(&name) {
                    continue;
                }
                if is_file_types {
                    file_types.insert(name);
                    continue;
                }
                drawn.entry(name).or_default().push(ThemeFile { path: join_path(&[&folder.path, &file]), size: folder.size, scale: folder.scale });
            }
        }
        for (name, files) in &drawn {
            if let Some(icon) = read_theme_icon(files.clone(), sizes, roots) {
                found.insert(name.clone(), icon);
                settled.insert(name.clone());
            }
        }
        for name in file_types {
            if !drawn.contains_key(&name) {
                settled.insert(name);
            }
        }
    }
    found
}

/// Lists a theme's directories in every icon base, largest first, as its
/// first `index.theme` declares them: toolkits read one index for all bases.
fn theme_folders(dirs: &Dirs, theme: &str) -> Vec<ThemeFolder> {
    let bases = dirs.icon_bases();
    let mut declared: Vec<ThemeDir> = Vec::new();
    for base in &bases {
        declared = theme_dirs(&join_path(&[base, theme]));
        if !declared.is_empty() {
            break;
        }
    }
    let mut folders: Vec<ThemeFolder> = Vec::with_capacity(declared.len() * bases.len());
    for dir in declared {
        for base in &bases {
            folders.push(ThemeFolder { path: join_path(&[base, theme, &dir.rel]), context: dir.context.clone(), size: dir.size, scale: dir.scale });
        }
    }
    folders
}

/// Reads `files`, listed largest first, in the best format any of them has.
fn read_theme_icon(mut files: Vec<ThemeFile>, sizes: &[i64], roots: &[String]) -> Option<ThemeIcon> {
    files.sort_by_key(|file| ext_rank(&file.path));
    let mut icon = ThemeIcon::default();
    for file in files {
        let ext = ext_path(&file.path).to_lowercase();
        if !icon.ext.is_empty() && ext != icon.ext {
            break;
        }
        let filled = icon.sized.contains_key(&file.size);
        let sized = file.scale == 1 && sizes.contains(&file.size) && !filled;
        if !icon.ext.is_empty() && !sized {
            continue;
        }
        if !within(&file.path, roots) || is_published(&file.path) {
            continue;
        }
        let Ok(data) = raster::read_source(Path::new(&file.path)) else {
            continue;
        };
        if icon.ext.is_empty() {
            icon.ext = ext;
            icon.largest = data.clone();
        }
        if sized {
            icon.sized.insert(file.size, data);
        }
    }
    if icon.ext.is_empty() { None } else { Some(icon) }
}

/// Lists `dir` unsorted and untyped, and never waits on a FIFO declared as a
/// directory.
fn dir_names(dir: &str) -> Vec<String> {
    std::fs::read_dir(dir).map(|entries| entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect()).unwrap_or_default()
}

fn ext_rank(file: &str) -> usize {
    let ext = ext_path(file).to_lowercase();
    VENDOR_EXTENSIONS.iter().position(|e| *e == ext.as_str()).unwrap_or(VENDOR_EXTENSIONS.len())
}

/// Lists every directory declared as an INI section in an installed theme's
/// `index.theme`.
pub fn theme_directories(index_path: &str) -> Vec<String> {
    let Some(text) = read_text(index_path) else {
        return Vec::new();
    };
    let root = dir_path(index_path);
    let mut found: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let line = line.trim_matches(|c| c == ' ' || c == '\t');
        let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) else {
            continue;
        };
        if inner.contains(']') || inner.contains('\r') || inner.contains('\n') {
            continue;
        }
        if inner == "Icon Theme" || inner.starts_with('/') || inner.split('/').any(|p| p == "..") {
            continue;
        }
        found.push(join_path(&[&root, inner]));
    }
    found
}

/// The installed theme inheritance chain starting from `inherits` with
/// `hicolor` last.
pub fn theme_chain(dirs: &Dirs, inherits: &[String]) -> Vec<String> {
    let mut chain: Vec<String> = Vec::new();
    let mut queue: std::collections::VecDeque<String> = inherits.iter().cloned().collect();
    queue.push_back("hicolor".to_string());

    while let Some(name) = queue.pop_front() {
        let name = name.trim().to_string();
        if name.is_empty() || chain.contains(&name) || name.contains('/') || name.starts_with('.') {
            continue;
        }
        chain.push(name.clone());
        for base in dirs.icon_bases() {
            let Some(text) = read_text(&join_path(&[&base, &name, "index.theme"])) else {
                continue;
            };
            if let Some(value) = inherits_value(&text) {
                queue.extend(value.split(',').map(str::to_string));
            }
            break;
        }
    }

    let mut out: Vec<String> = chain.into_iter().filter(|c| c != "hicolor").collect();
    out.push("hicolor".to_string());
    out
}

/// The first `Inherits = ...` value of a theme index.
fn inherits_value(text: &str) -> Option<String> {
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("Inherits") else {
            continue;
        };
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        return Some(value.to_string());
    }
    None
}

/// Icon names whose `<name>-symbolic` would shadow an existing symbolic icon
/// in `inherits`' chain.
pub fn symbolic_shadows(dirs: &Dirs, inherits: &[String]) -> HashSet<String> {
    let inherits = if inherits.is_empty() { vec!["hicolor".to_string()] } else { inherits.to_vec() };
    let chain = theme_chain(dirs, &inherits);
    let lookups = dirs.lookups.as_ref().filter(|lookups| lookups.covers(&chain));
    if let Some(lookups) = lookups
        && let Some(shadows) = lookups.get_shadows(&chain)
    {
        return shadows.into_iter().collect();
    }

    let mut blocked: HashSet<String> = HashSet::new();
    let roots = dirs.icon_roots();
    for base in dirs.icon_bases() {
        for theme in &chain {
            let root = join_path(&[&base, theme]);
            let mut folder_set: HashSet<String> = HashSet::new();
            for size in list_names(&root) {
                let size_path = join_path(&[&root, &size]);
                for ctx in list_names(&size_path) {
                    folder_set.insert(join_path(&[&size_path, &ctx]));
                }
            }
            for td in theme_directories(&join_path(&[&root, "index.theme"])) {
                folder_set.insert(td);
            }
            let mut folders: Vec<String> = folder_set.into_iter().filter(|f| within(f, roots)).collect();
            folders.sort();
            for folder in folders {
                for file in list_names(&folder) {
                    let ext = ext_path(&file);
                    let stem = file.strip_suffix(ext.as_str()).unwrap_or(&file);
                    let stem = stem.strip_suffix(".symbolic").unwrap_or(stem);
                    if !stem.ends_with("-symbolic") || !is_vendor_ext(&ext.to_lowercase()) {
                        continue;
                    }
                    let parts: Vec<&str> = stem.strip_suffix("-symbolic").unwrap_or(stem).split('-').collect();
                    for end in 1..=parts.len() {
                        blocked.insert(parts[..end].join("-"));
                    }
                }
            }
        }
    }

    if let Some(lookups) = lookups {
        let mut sorted: Vec<String> = blocked.iter().cloned().collect();
        sorted.sort();
        lookups.set_shadows(&chain, &sorted);
    }
    blocked
}

/// Whether `path` lies inside a directory tree published by dux-icons
/// (marked with [`.dux-icons-build`](super::dirs::MARKER)).
pub fn is_published(path: &str) -> bool {
    let real = real_path(path);
    let mut dir = dir_path(&real);
    loop {
        if std::fs::metadata(join_path(&[&dir, super::dirs::MARKER])).is_ok() {
            return true;
        }
        let parent = dir_path(&dir);
        if parent == dir {
            return false;
        }
        dir = parent;
    }
}

pub(crate) fn is_dir_follow(path: &str) -> bool {
    std::fs::metadata(path).map(|info| info.is_dir()).unwrap_or(false)
}

pub(crate) fn is_regular_follow(path: &str) -> bool {
    std::fs::metadata(path).map(|info| info.is_file()).unwrap_or(false)
}

/// Finds exact names in any context in the installed inheritance chain.
pub fn inherited_theme_icons(dirs: &Dirs, inherits: &[String], names: &[String]) -> HashMap<String, bool> {
    let mut blocked: HashMap<String, bool> = HashMap::new();
    if names.is_empty() {
        return blocked;
    }
    let chain = theme_chain(dirs, inherits);
    let lookups = dirs.lookups.as_ref().filter(|lookups| lookups.covers(&chain));
    let prefix = format!("/inherited/{}/", chain.join(","));
    let mut pending: HashSet<String> = HashSet::new();
    for name in names {
        if let Some(lookups) = lookups
            && let Some(found) = lookups.get_resolved(&format!("{prefix}{name}"))
        {
            blocked.insert(name.clone(), found.is_some());
            continue;
        }
        pending.insert(name.clone());
    }
    if pending.is_empty() {
        return blocked;
    }
    for base in dirs.icon_bases() {
        for theme in &chain {
            let index = join_path(&[&base, theme, "index.theme"]);
            for folder in theme_directories(&index) {
                for file in list_names(&folder) {
                    let ext = ext_path(&file);
                    let name = file.strip_suffix(ext.as_str()).unwrap_or(&file).to_string();
                    if !pending.contains(&name) || !is_vendor_ext(&ext.to_lowercase()) {
                        continue;
                    }
                    let path = join_path(&[&folder, &file]);
                    if !is_regular_follow(&path) {
                        continue;
                    }
                    blocked.insert(name.clone(), true);
                    pending.remove(&name);
                    if let Some(lookups) = lookups {
                        lookups.found(&format!("{prefix}{name}"), Some(&path));
                    }
                }
            }
        }
    }
    if let Some(lookups) = lookups {
        for name in &pending {
            lookups.found(&format!("{prefix}{name}"), None);
        }
    }
    blocked
}

#[cfg(test)]
mod tests {
    use super::super::cache::load_lookups;
    use super::super::test_support::{fixture_env, write_file};
    use super::*;

    #[test]
    fn vendor_icons_resolution_and_themes() {
        let (env, tmp, _, data_home) = fixture_env("icons");

        // Theme resolution with Stock, ignoring ../escape and symbolic,
        // largest pixels first.
        let stock = join_path(&[&data_home, "icons", "Stock"]);
        write_file(Path::new(&join_path(&[&stock, "16x16", "apps", "stock-thing.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&stock, "64x64", "apps", "stock-thing.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&stock, "symbolic", "apps", "stock-thing.svg"])), b"<svg/>");
        write_file(
            Path::new(&join_path(&[&stock, "index.theme"])),
            b"[Icon Theme]\nName=Stock\nDirectories=16x16/apps,64x64/apps,symbolic/apps,../escape\n\
              [16x16/apps]\nSize=16\n[64x64/apps]\nSize=64\n[symbolic/apps]\nSize=512\n[../escape]\nSize=999\n",
        );
        let unlisted = join_path(&[&data_home, "icons", "Unlisted"]);
        write_file(Path::new(&join_path(&[&unlisted, "64x64", "apps", "other-thing.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&unlisted, "index.theme"])), b"[Icon Theme]\nName=Unlisted\nDirectories=64x64/apps\n[64x64/apps]\nSize=64\n");

        // 64x64@2x (128px) beats 96x96 (96px) in hicolor.
        write_file(Path::new(&join_path(&[&data_home, "icons", "hicolor", "96x96", "apps", "doubled.png"])), b"png");
        let doubled = join_path(&[&data_home, "icons", "hicolor", "64x64@2x", "apps", "doubled.png"]);
        write_file(Path::new(&doubled), b"png");

        // A published theme marker blocks resolution even through symlinks.
        let published = join_path(&[&tmp.to_string_lossy(), "published"]);
        write_file(Path::new(&join_path(&[&published, super::super::dirs::MARKER])), b"dux-icons 1\n");
        write_file(Path::new(&join_path(&[&published, "scalable", "apps", "nobox.svg"])), b"<svg/>");
        std::os::unix::fs::symlink(
            join_path(&[&published, "scalable", "apps", "nobox.svg"]),
            join_path(&[&data_home, "icons", "loose.svg"]),
        )
        .unwrap();

        let dirs = Dirs::new(&env);
        let icons = VendorIcons::new(&dirs, &["Stock".to_string()]);

        let alpha = icons.resolve("alpha").unwrap();
        assert!(alpha.ends_with(&join_path(&["scalable", "apps", "alpha.svg"])), "Resolve(alpha) = {alpha:?}");
        let raster = icons.resolve("raster").unwrap();
        assert!(raster.ends_with(&join_path(&["256x256", "apps", "raster.png"])), "Resolve(raster) = {raster:?}");
        assert_eq!(icons.resolve("doubled").unwrap(), doubled);
        let stock_thing = icons.resolve("stock-thing").unwrap();
        assert!(stock_thing.ends_with(&join_path(&["64x64", "apps", "stock-thing.svg"])), "Resolve(stock-thing) = {stock_thing:?}");
        assert!(icons.resolve("other-thing").is_err(), "unlisted theme icon should not resolve");
        assert!(icons.resolve("loose").is_err(), "symlink into .dux-icons-build published theme must be rejected");
        assert_eq!(icons.scalable(&["stock-thing".to_string()]), Some(stock_thing));
    }

    #[test]
    fn symbolic_shadows_and_theme_chain() {
        let (env, _, _, data_home) = fixture_env("chain");
        write_file(Path::new(&join_path(&[&data_home, "icons", "Parent", "index.theme"])), b"[Icon Theme]\nName=Parent\nInherits=Child\n");
        write_file(Path::new(&join_path(&[&data_home, "icons", "Child", "index.theme"])), b"[Icon Theme]\nName=Child\n");
        write_file(Path::new(&join_path(&[&data_home, "icons", "hicolor", "symbolic", "apps", "a-b-c-symbolic.svg"])), b"<svg/>");
        write_file(Path::new(&join_path(&[&data_home, "icons", "hicolor", "16x16", "actions", "foo-bar-symbolic.symbolic.png"])), b"png");

        let dirs = Dirs::new(&env);
        let chain = theme_chain(&dirs, &["Parent".to_string()]);
        assert_eq!(chain, vec!["Parent", "Child", "hicolor"]);

        let shadows = symbolic_shadows(&dirs, &[]);
        for want in ["a", "a-b", "a-b-c", "foo", "foo-bar"] {
            assert!(shadows.contains(want), "SymbolicShadows missing {want:?}: {shadows:?}");
        }
    }

    #[test]
    fn symbolic_shadows_cache_follows_chain() {
        let (env, _, _, data_home) = fixture_env("shadows-cache");
        write_file(
            Path::new(&join_path(&[&data_home, "icons", "Base", "index.theme"])),
            b"[Icon Theme]\nName=Base\nDirectories=symbolic/apps\n\n[symbolic/apps]\nSize=16\nType=Scalable\n",
        );
        write_file(Path::new(&join_path(&[&data_home, "icons", "Base", "symbolic", "apps", "only-base-symbolic.svg"])), b"<svg/>");

        let mut dirs = Dirs::new(&env);
        let lookups = load_lookups(&dirs, &["Base".to_string()], None, "");
        dirs.lookups = Some(lookups);
        assert!(!symbolic_shadows(&dirs, &["hicolor".to_string()]).contains("only-base"), "hicolor chain must not see Base");
        assert!(symbolic_shadows(&dirs, &["Base".to_string()]).contains("only-base"), "Base chain must see Base");
        assert_eq!(dirs.lookups.as_ref().unwrap().shadow_chain(), vec!["Base", "hicolor"]);
        assert!(!symbolic_shadows(&dirs, &["hicolor".to_string()]).contains("only-base"), "hicolor chain reused Base's cached shadows");

        // A theme the lookup key does not track is never cached.
        let lookups = load_lookups(&dirs, &[], None, "");
        dirs.lookups = Some(lookups);
        symbolic_shadows(&dirs, &["Base".to_string()]);
        assert!(dirs.lookups.as_ref().unwrap().shadow_chain().is_empty(), "untracked chain cached");
    }
}
