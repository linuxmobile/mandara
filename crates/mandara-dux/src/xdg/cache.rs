//! The lookup cache (`lookups.json`) and the build fingerprint.
//!
//! Every input a vendor icon or glyph lookup depends on is hashed into a key;
//! resolved lookups are cached under that key so a rebuild only repeats the
//! work whose inputs changed.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::assets::Assets;

use super::desktop::{glyph_names, is_icon_path, vendor_apps, walk_desktop_files};
use super::dirs::{Dirs, LOOKUPS_FILE, LOOKUPS_VERSION, MIME_FILES, dir_path, ext_path, join_path, read_dir_entries};
use super::glyphs::{GlyphSource, Glyphs, theme_app_dirs, theme_roots};
use super::icons::{VendorIcons, is_dir_follow, is_vendor_ext, theme_directories};
use super::lock;
use super::stat::file_state;

/// Sorted entry names of `dir`, empty when it cannot be read.
pub(crate) fn list_names(dir: &str) -> Vec<String> {
    list_names_opt(dir).unwrap_or_default()
}

/// Sorted entry names of `dir`, or `None` when it cannot be read.
pub(crate) fn list_names_opt(dir: &str) -> Option<Vec<String>> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut names: Vec<String> = entries.flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
    names.sort();
    Some(names)
}

#[derive(Clone, Debug, Default)]
struct PathState {
    path: String,
    state: String,
}

fn path_state(path: &str) -> Value {
    json!({"p": path, "s": file_state(Path::new(path))})
}

/// Identifies the runtime in the lookup key. Cargo does not expose the
/// compiler version, and the binary state already changes with the toolchain.
fn runtime_version() -> &'static str {
    "rust"
}

/// Canonical JSON describing every input a vendor lookup depends on.
pub fn lookup_inputs(dirs: &Dirs, themes: &[String], assets: Option<&Assets>, src_dir: &str) -> Vec<u8> {
    let exe_state = std::env::current_exe()
        .ok()
        .filter(|exe| !exe.as_os_str().is_empty())
        .map(|exe| file_state(&exe))
        .unwrap_or_else(|| "-".to_string());

    let mut src_files: Vec<Value> = Vec::new();
    if !src_dir.is_empty() {
        let tmpl = join_path(&[&dir_path(src_dir), "index.theme.in"]);
        src_files.push(path_state(&tmpl));
        walk_disk_sorted(src_dir, &mut |p| src_files.push(path_state(&p)));
    } else if let Some(assets) = assets {
        for state in hash_fs_assets(assets) {
            src_files.push(json!({"p": state.path, "s": state.state}));
        }
    }

    let mut desktops: Vec<Value> = Vec::new();
    let mut pixmaps: Vec<Value> = Vec::new();
    let mut mime: Vec<Value> = Vec::new();
    for base in &dirs.data {
        let apps = join_path(&[base, "applications"]);
        if is_dir_follow(&apps) {
            walk_desktop_files(&apps, "", &mut |rel, full| {
                if rel.ends_with(".desktop") {
                    desktops.push(path_state(full));
                }
            });
        }
        pixmaps.push(path_state(&join_path(&[base, "pixmaps"])));
        for name in MIME_FILES {
            mime.push(path_state(&join_path(&[base, "mime", name])));
        }
    }

    let mut base_loose: Vec<Value> = Vec::new();
    let mut hicolor_index: Vec<Value> = Vec::new();
    let mut hicolor_extra: Vec<Value> = Vec::new();
    let mut hicolor_dirs: Vec<Value> = Vec::new();
    let mut hicolor_ctxs: Vec<Value> = Vec::new();
    let mut theme_index: Vec<Value> = Vec::new();
    let mut theme_dirs: Vec<Value> = Vec::new();
    for base in dirs.icon_bases() {
        let loose: Vec<String> = list_names(&base).into_iter().filter(|name| is_vendor_ext(&ext_path(name).to_lowercase())).collect();
        base_loose.push(json!({"p": base.clone(), "n": loose}));

        let root = join_path(&[&base, "hicolor"]);
        let index = join_path(&[&root, "index.theme"]);
        hicolor_index.push(path_state(&index));
        let root_slashes = root.matches('/').count();
        for directory in theme_directories(&index) {
            if directory.matches('/').count() > root_slashes + 2 {
                hicolor_extra.push(path_state(&directory));
            }
        }
        for size in list_names(&root) {
            let size_dir = join_path(&[&root, &size]);
            let ctxs = list_names_opt(&size_dir);
            hicolor_dirs.push(json!({
                "p": size_dir.clone(),
                "present": ctxs.is_some(),
                "n": ctxs.clone().unwrap_or_default(),
            }));
            for ctx in ctxs.unwrap_or_default() {
                hicolor_ctxs.push(path_state(&join_path(&[&size_dir, &ctx])));
            }
        }
        for theme in themes {
            let index = join_path(&[&base, theme, "index.theme"]);
            theme_index.push(path_state(&index));
            for directory in theme_directories(&index) {
                theme_dirs.push(path_state(&directory));
            }
        }
    }

    let mut root_index: Vec<Value> = Vec::new();
    let mut root_app_dirs: Vec<Value> = Vec::new();
    for root in theme_roots(dirs) {
        root_index.push(path_state(&join_path(&[&root, "index.theme"])));
        for app_dir in theme_app_dirs(&root) {
            root_app_dirs.push(path_state(&app_dir));
        }
    }

    let payload = json!({
        "version": LOOKUPS_VERSION,
        "runtime": runtime_version(),
        "binary": exe_state,
        "themes": themes,
        "srcDir": src_dir,
        "srcFiles": src_files,
        "desktops": desktops,
        "pixmaps": pixmaps,
        "mime": mime,
        "baseLoose": base_loose,
        "hicolorIndex": hicolor_index,
        "hicolorExtra": hicolor_extra,
        "hicolorDirs": hicolor_dirs,
        "hicolorCtxs": hicolor_ctxs,
        "themeIndex": theme_index,
        "themeDirs": theme_dirs,
        "rootIndex": root_index,
        "rootAppDirs": root_app_dirs,
    });
    serde_json::to_vec(&payload).unwrap_or_default()
}

fn hash_fs_assets(assets: &Assets) -> Vec<PathState> {
    let files = asset_files(assets);
    let has_src_sub = files.iter().any(|p| p.starts_with("src/"));
    let mut out: Vec<PathState> = Vec::new();
    for p in files {
        if has_src_sub && p != "index.theme.in" && !p.starts_with("src/") {
            continue;
        }
        let state = match assets.read(&p) {
            Some(data) => sha256_hex(&data),
            None => "-".to_string(),
        };
        out.push(PathState { path: p, state });
    }
    out
}

/// Every file under `assets`, relative to it, sorted.
fn asset_files(assets: &Assets) -> Vec<String> {
    fn walk(assets: &Assets, dir: &str, depth: usize, out: &mut Vec<String>) {
        if depth > 64 {
            return;
        }
        for name in assets.read_dir(dir) {
            let rel = join_path(&[dir, &name]);
            if assets.read(&rel).is_some() {
                out.push(rel);
            } else {
                walk(assets, &rel, depth + 1, out);
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    walk(assets, "", 0, &mut out);
    out.sort();
    out
}

fn walk_disk_sorted(dir: &str, f: &mut impl FnMut(String)) {
    let mut subdirs: Vec<String> = Vec::new();
    for (name, is_dir) in read_dir_entries(dir) {
        let p = join_path(&[dir, &name]);
        if is_dir {
            subdirs.push(p);
        } else {
            f(p);
        }
    }
    for sub in subdirs {
        walk_disk_sorted(&sub, f);
    }
}

fn sha256_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for &byte in digest.iter() {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xf) as usize] as char);
    }
    out
}

/// The SHA-256 hex digest of [`lookup_inputs`].
pub fn lookup_key(dirs: &Dirs, themes: &[String], assets: Option<&Assets>, src_dir: &str) -> String {
    sha256_hex(&lookup_inputs(dirs, themes, assets, src_dir))
}

#[derive(Default)]
struct LookupsData {
    resolved: HashMap<String, Option<String>>,
    glyphs: HashMap<String, Option<String>>,
    shadows: Vec<String>,
    shadow_chain: Vec<String>,
    shadows_set: bool,
    dirty: bool,
}

/// Caches resolved vendor icon and glyph lookups under
/// `$XDG_CACHE_HOME/dux-icons/lookups.json`.
pub struct Lookups {
    pub path: String,
    pub key: String,
    pub themes: Vec<String>,
    data: Mutex<LookupsData>,
}

impl Lookups {
    fn fresh(path: String, key: String, themes: Vec<String>) -> Self {
        Self { path, key, themes, data: Mutex::new(LookupsData { dirty: true, ..LookupsData::default() }) }
    }

    fn loaded(path: String, key: String, themes: Vec<String>, disk: LookupsDisk) -> Self {
        let data = LookupsData {
            resolved: disk.resolved,
            glyphs: disk.glyphs,
            shadows: disk.shadows,
            shadow_chain: disk.chain,
            shadows_set: disk.shadows_present,
            dirty: false,
        };
        Self { path, key, themes, data: Mutex::new(data) }
    }

    /// The cached resolution of `icon`: `None` inside when it is known not to
    /// resolve.
    pub(crate) fn get_resolved(&self, icon: &str) -> Option<Option<String>> {
        lock(&self.data).resolved.get(icon).cloned()
    }

    /// The cached resolution of a glyph lookup key.
    pub(crate) fn get_glyph(&self, key: &str) -> Option<Option<String>> {
        lock(&self.data).glyphs.get(key).cloned()
    }

    /// Whether the lookup key tracks every theme in `chain`.
    pub(crate) fn covers(&self, chain: &[String]) -> bool {
        chain.iter().all(|theme| theme == "hicolor" || self.themes.contains(theme))
    }

    pub(crate) fn get_shadows(&self, chain: &[String]) -> Option<Vec<String>> {
        let data = lock(&self.data);
        if !data.shadows_set || data.shadow_chain.as_slice() != chain {
            return None;
        }
        Some(data.shadows.clone())
    }

    pub(crate) fn set_shadows(&self, chain: &[String], shadows: &[String]) {
        let mut data = lock(&self.data);
        data.shadows = shadows.to_vec();
        data.shadow_chain = chain.to_vec();
        data.shadows_set = true;
        data.dirty = true;
    }

    /// Records the resolved path (or `None` when not found) of a vendor icon
    /// lookup.
    pub fn found(&self, icon: &str, path: Option<&str>) {
        let mut data = lock(&self.data);
        let new = path.map(str::to_string);
        if data.resolved.get(icon).cloned() != Some(new.clone()) {
            data.resolved.insert(icon.to_string(), new);
            data.dirty = true;
        }
    }

    /// Records the resolved path (or `None` when not found) of a symbolic
    /// glyph lookup.
    pub fn found_glyph(&self, key: &str, path: Option<&str>) {
        let mut data = lock(&self.data);
        let new = path.map(str::to_string);
        if data.glyphs.get(key).cloned() != Some(new.clone()) {
            data.glyphs.insert(key.to_string(), new);
            data.dirty = true;
        }
    }

    /// The inherit chain the cached shadows were taken from.
    pub fn shadow_chain(&self) -> Vec<String> {
        lock(&self.data).shadow_chain.clone()
    }

    /// Atomically writes `lookups.json` when dirty; write errors are ignored
    /// on a best-effort basis.
    pub fn save(&self) {
        let mut data = lock(&self.data);
        if !data.dirty {
            return;
        }
        let disk = json!({
            "version": LOOKUPS_VERSION,
            "key": self.key,
            "resolved": string_map_json(&data.resolved),
            "glyphs": string_map_json(&data.glyphs),
            "shadows": if data.shadows_set { json!(&data.shadows) } else { Value::Null },
            "chain": if data.shadows_set { json!(&data.shadow_chain) } else { Value::Null },
        });
        let mut bytes = serde_json::to_vec(&disk).unwrap_or_default();
        bytes.push(b'\n');
        if write_cache_file(&self.path, &bytes).is_ok() {
            data.dirty = false;
        }
    }
}

fn string_map_json(map: &HashMap<String, Option<String>>) -> Value {
    let mut out = Map::with_capacity(map.len());
    for (key, value) in map {
        out.insert(key.clone(), value.as_ref().map_or(Value::Null, |s| Value::String(s.clone())));
    }
    Value::Object(out)
}

struct LookupsDisk {
    version: u64,
    key: String,
    resolved: HashMap<String, Option<String>>,
    glyphs: HashMap<String, Option<String>>,
    shadows: Vec<String>,
    chain: Vec<String>,
    shadows_present: bool,
}

fn parse_string_map(value: &Value) -> Option<HashMap<String, Option<String>>> {
    let object = value.as_object()?;
    let mut out = HashMap::with_capacity(object.len());
    for (key, item) in object {
        let parsed = if item.is_null() { None } else { Some(item.as_str()?.to_string()) };
        out.insert(key.clone(), parsed);
    }
    Some(out)
}

fn parse_string_list(value: Option<&Value>) -> Option<Vec<String>> {
    match value {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Array(items)) => items.iter().map(|item| item.as_str().map(str::to_string)).collect(),
        Some(_) => None,
    }
}

fn parse_lookups_disk(raw: &[u8]) -> Option<LookupsDisk> {
    let value: Value = serde_json::from_slice(raw).ok()?;
    let object = value.as_object()?;
    let version = object.get("version")?.as_u64()?;
    let key = object.get("key")?.as_str()?.to_string();
    let resolved = parse_string_map(object.get("resolved")?)?;
    let glyphs = parse_string_map(object.get("glyphs")?)?;
    let shadows_value = object.get("shadows");
    let shadows = parse_string_list(shadows_value)?;
    let chain = parse_string_list(object.get("chain"))?;
    let shadows_present = shadows_value.is_some_and(|value| !value.is_null());
    Some(LookupsDisk { version, key, resolved, glyphs, shadows, chain, shadows_present })
}

/// Loads cached lookups when valid and matching [`lookup_key`], otherwise
/// returns clean dirty lookups.
pub fn load_lookups(dirs: &Dirs, themes: &[String], assets: Option<&Assets>, src_dir: &str) -> Lookups {
    let themes = themes.to_vec();
    let key = lookup_key(dirs, &themes, assets, src_dir);
    let cache_path = join_path(&[&dirs.cache_home, LOOKUPS_FILE]);

    if let Ok(raw) = std::fs::read(&cache_path)
        && let Some(disk) = parse_lookups_disk(&raw)
        && disk.version == LOOKUPS_VERSION
        && disk.key == key
    {
        return Lookups::loaded(cache_path, key, themes, disk);
    }
    Lookups::fresh(cache_path, key, themes)
}

/// Atomically publishes cache data, creating its parent directory if needed.
pub fn write_cache_file(path: &str, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let parent = dir_path(path);
    std::fs::create_dir_all(&parent)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let mut opened = None;
    let mut tmp_path = String::new();
    for _ in 0..100 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        tmp_path = join_path(&[&parent, &format!(".cache-{}-{stamp}-{n}.tmp", std::process::id())]);
        match create_private(&tmp_path) {
            Ok(file) => {
                opened = Some(file);
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    let Some(mut file) = opened else {
        return Err(std::io::Error::other("no cache temp file"));
    };
    if let Err(err) = file.write_all(data) {
        drop(file);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    drop(file);
    match std::fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = std::fs::remove_file(&tmp_path);
            Err(err)
        }
    }
}

fn create_private(path: &str) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

/// Reads `recipe.json` from `src_dir` (when non-empty) or `assets`.
pub fn load_recipe(assets: Option<&Assets>, src_dir: &str) -> crate::error::Result<(Map<String, Value>, GlyphSource)> {
    use crate::error::DuxError;

    let (raw, source, origin): (std::io::Result<Vec<u8>>, GlyphSource, String) = if !src_dir.is_empty() {
        let origin = join_path(&[src_dir, "recipe.json"]);
        (std::fs::read(&origin), GlyphSource::new(Assets::from_dir(src_dir)), origin)
    } else {
        let Some(assets) = assets else {
            return Err(DuxError::build("missing file: recipe.json"));
        };
        if assets.exists("src/recipe.json") {
            let raw = assets.read("src/recipe.json").ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound));
            (raw, GlyphSource::sub(assets.clone(), "src"), "src/recipe.json".to_string())
        } else {
            let raw = assets.read("recipe.json").ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound));
            (raw, GlyphSource::new(assets.clone()), "recipe.json".to_string())
        }
    };
    let raw = match raw {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Err(DuxError::build(format!("missing file: {origin}"))),
        Err(err) => return Err(DuxError::build(format!("cannot read {origin}: {err}"))),
    };
    let parsed: Value = serde_json::from_slice(&raw).map_err(|_| DuxError::build(format!("{origin} is not a JSON object")))?;
    let Value::Object(recipe) = parsed else {
        return Err(DuxError::build(format!("{origin} is not a JSON object")));
    };
    Ok((recipe, source))
}

fn recipe_themes(recipe: &Map<String, Value>) -> Vec<String> {
    let Some(Value::Array(items)) = recipe.get("vendorThemes") else {
        return Vec::new();
    };
    items.iter().map(go_sprint).collect()
}

/// `fmt.Sprint` for the JSON values a recipe can hold.
fn go_sprint(value: &Value) -> String {
    match value {
        Value::Null => "<nil>".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(items) => format!("[{}]", items.iter().map(go_sprint).collect::<Vec<String>>().join(" ")),
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let body: Vec<String> = keys.into_iter().map(|k| format!("{k}:{}", go_sprint(&map[k]))).collect();
            format!("map[{}]", body.join(" "))
        }
    }
}

/// A 64-character hex SHA-256 digest covering lookup inputs and resolved
/// vendor/symbolic icon states.
pub fn fingerprint(dirs: &mut Dirs, assets: Option<&Assets>, src_dir: &str) -> crate::error::Result<String> {
    let (recipe, source) = load_recipe(assets, src_dir)?;
    let themes = recipe_themes(&recipe);
    let lookups = load_lookups(dirs, &themes, assets, src_dir);
    dirs.lookups = Some(lookups);
    let themes = dirs.lookups.as_ref().map(|l| l.themes.clone()).unwrap_or_default();
    let icons = VendorIcons::new(dirs, &themes);
    let glyphs = Glyphs::new(Some(source), dirs);

    let apps = vendor_apps(dirs, Some(&icons), None, false);
    let mut app_names: Vec<&String> = apps.keys().collect();
    app_names.sort();

    let mut sources: Vec<Value> = Vec::new();
    for name in app_names {
        let Some(record) = apps.get(name) else {
            continue;
        };
        let mut sorted_icons = record.icons.clone();
        sorted_icons.sort();
        for icon in sorted_icons {
            let (path, state) = match icons.resolve(&icon) {
                Ok(resolved) => {
                    let state = file_state(Path::new(&resolved));
                    (resolved, state)
                }
                Err(_) => {
                    let path = if is_icon_path(&icon) { icons.expand(&icon) } else { String::new() };
                    let state = if path.is_empty() { "-".to_string() } else { file_state(Path::new(&path)) };
                    (path, state)
                }
            };
            sources.push(json!({"n": name, "k": icon, "p": path, "s": state}));
        }

        let names = glyph_names(name, record);
        if let Some(sym) = glyphs.symbolic(&names) {
            let state = file_state(Path::new(&sym));
            sources.push(json!({"n": name, "k": "symbolic", "p": sym, "s": state}));
        }
        if let Some(sym) = glyphs.theme_symbolic(&names) {
            let state = file_state(Path::new(&sym));
            sources.push(json!({"n": name, "k": "theme-symbolic", "p": sym, "s": state}));
        }
    }

    if let Some(lookups) = dirs.lookups.as_ref() {
        lookups.save();
    }
    let key = dirs.lookups.as_ref().map(|l| l.key.clone()).unwrap_or_default();
    let envelope = json!({"key": key, "sources": sources});
    let encoded = serde_json::to_vec(&envelope).unwrap_or_default();
    Ok(sha256_hex(&encoded))
}

#[cfg(test)]
mod tests {
    use super::super::dirs::MARKER;
    use super::super::test_support::{copy_dir, fixture_env, fixtures_dir, path_string, write_file};
    use super::*;

    #[test]
    fn file_state_lookups_and_fingerprint() {
        let (env, tmp, _, data_home) = fixture_env("fingerprint");
        let src_dir = join_path(&[&path_string(&tmp), "src"]);
        copy_dir(&fixtures_dir().join("src"), Path::new(&src_dir)).unwrap();

        assert_eq!(file_state(Path::new(&join_path(&[&path_string(&tmp), "nonexistent"]))), "-");
        let state = file_state(Path::new(&join_path(&[&src_dir, "recipe.json"])));
        assert!(state.split(':').count() == 5 && state.split(':').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())), "unexpected FileState format: {state:?}");

        let mut dirs = Dirs::new(&env);
        let fp1 = fingerprint(&mut dirs, None, &src_dir).unwrap();
        assert!(fp1.len() == 64 && fp1.bytes().all(|b| b.is_ascii_hexdigit()), "invalid fingerprint format: {fp1:?}");
        let cache_file = join_path(&[env.get("XDG_CACHE_HOME").map(String::as_str).unwrap_or(""), LOOKUPS_FILE]);
        assert!(Path::new(&cache_file).exists(), "lookups.json was not written");

        // Stable across repeated calls and unaffected by publishing
        // dux-icons-dms-*.
        let fp2 = fingerprint(&mut Dirs::new(&env), None, &src_dir).unwrap();
        assert_eq!(fp2, fp1, "Fingerprint unstable");
        write_file(Path::new(&join_path(&[&data_home, "icons", "dux-icons-dms-0123abcd", MARKER])), b"dux-icons 1\n");
        write_file(Path::new(&join_path(&[&data_home, "icons", "dux-icons-dms-0123abcd", "index.theme"])), b"[Icon Theme]\nName=Dux\nDirectories=symbolic/apps\n");
        write_file(Path::new(&join_path(&[&data_home, "icons", "dux-icons-dms-0123abcd", "symbolic", "apps", "new-symbolic.svg"])), b"<svg/>");
        let fp_published = fingerprint(&mut Dirs::new(&env), None, &src_dir).unwrap();
        assert_eq!(fp_published, fp1, "publishing dux-icons-dms-* changed fingerprint");

        // Cache hit, version check and corruption recovery.
        let raw_cache = std::fs::read(&cache_file).unwrap();
        let cached: Value = serde_json::from_slice(&raw_cache).unwrap();
        assert_eq!(cached.get("version").and_then(Value::as_u64), Some(LOOKUPS_VERSION));
        for broken in ["", "{", "[]", r#"{"version":1,"key":"x","resolved":{},"glyphs":{}}"#, r#"{"version":5,"resolved":{"a":1}}"#] {
            write_file(Path::new(&cache_file), broken.as_bytes());
            let fp_broken = fingerprint(&mut Dirs::new(&env), None, &src_dir).unwrap();
            assert_eq!(fp_broken, fp1, "broken cache {broken:?} broke fingerprint");
        }

        // Track changes: new app, rewritten icon in place, new hicolor dir,
        // edited src file, symlink store switch.
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::from([fp1.clone()]);
        let mut add_fp = |label: &str| {
            let fp = fingerprint(&mut Dirs::new(&env), None, &src_dir).unwrap();
            assert!(!seen.contains(&fp), "{label} did not change fingerprint {fp:?}");
            seen.insert(fp);
        };

        let art = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" fill="#c33"/></svg>"##;
        let new_icon = join_path(&[&data_home, "icons", "hicolor", "scalable", "apps", "newapp.svg"]);
        write_file(Path::new(&new_icon), art.as_bytes());
        write_file(Path::new(&join_path(&[&data_home, "applications", "newapp.desktop"])), b"[Desktop Entry]\nType=Application\nName=newapp\nIcon=newapp\n");
        add_fp("added newapp");

        // Rewrite same length with bumped mtime.
        write_file(Path::new(&new_icon), art.replace("#c33", "#3c3").as_bytes());
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
        let file = std::fs::File::options().write(true).open(&new_icon).unwrap();
        file.set_times(std::fs::FileTimes::new().set_modified(future).set_accessed(future)).unwrap();
        add_fp("rewrote newapp.svg in place");

        // New hicolor size dir.
        std::fs::create_dir_all(join_path(&[&data_home, "icons", "hicolor", "128x128", "apps"])).unwrap();
        add_fp("created 128x128/apps");

        // Edit template in srcDir.
        let tmpl = join_path(&[&src_dir, "templates", "circle.svg"]);
        let mut orig_tmpl = std::fs::read(&tmpl).unwrap();
        orig_tmpl.push(b'\n');
        write_file(Path::new(&tmpl), &orig_tmpl);
        add_fp("edited template in srcDir");

        // Symlink generation switch in an installed theme symbolic icon.
        let store = join_path(&[&data_home, "store"]);
        write_file(Path::new(&join_path(&[&store, "1", "newapp-symbolic.svg"])), art.as_bytes());
        write_file(Path::new(&join_path(&[&store, "2", "newapp-symbolic.svg"])), art.replace("#c33", "#111").as_bytes());
        let cur_link = join_path(&[&store, "current"]);
        std::os::unix::fs::symlink(join_path(&[&store, "1"]), &cur_link).unwrap();
        let papirus_sym = join_path(&[&data_home, "icons", "Papirus", "symbolic", "apps", "newapp-symbolic.svg"]);
        std::fs::create_dir_all(dir_path(&papirus_sym)).unwrap();
        write_file(
            Path::new(&join_path(&[&data_home, "icons", "Papirus", "index.theme"])),
            b"[Icon Theme]\nName=Papirus\nDirectories=symbolic/apps\n[symbolic/apps]\nContext=Applications\nSize=16\n",
        );
        std::os::unix::fs::symlink(join_path(&[&cur_link, "newapp-symbolic.svg"]), &papirus_sym).unwrap();
        add_fp("added Papirus theme symlink");

        let next_link = join_path(&[&store, "next"]);
        std::os::unix::fs::symlink(join_path(&[&store, "2"]), &next_link).unwrap();
        std::fs::rename(&next_link, &cur_link).unwrap();
        add_fp("switched store generation symlink");

        // Rewrite the desktop entry and delete it: the fingerprint changes
        // each time.
        let desktop_path = join_path(&[&data_home, "applications", "newapp.desktop"]);
        write_file(Path::new(&desktop_path), b"[Desktop Entry]\nType=Application\nName=newapp\nIcon=alpha\n");
        add_fp("edited newapp.desktop");
        std::fs::remove_file(&desktop_path).unwrap();
        add_fp("deleted newapp.desktop");

        // A loose icon in dataHome/icons changes the fingerprint.
        write_file(Path::new(&join_path(&[&data_home, "icons", "loose.png"])), b"");
        add_fp("added loose.png");

        // A cached gone path triggers a re-lookup and repairs the cache.
        let mut stale_dirs = Dirs::new(&env);
        fingerprint(&mut stale_dirs, None, &src_dir).unwrap();
        let raw_cache = std::fs::read(&cache_file).unwrap();
        let mut disk_cache: Value = serde_json::from_slice(&raw_cache).unwrap();
        if let Some(resolved) = disk_cache.get_mut("resolved").and_then(Value::as_object_mut) {
            resolved.insert("alpha".to_string(), Value::String(join_path(&[&path_string(&tmp), "gone.svg"])));
        }
        write_file(Path::new(&cache_file), serde_json::to_vec(&disk_cache).unwrap().as_slice());
        let mut repaired_dirs = Dirs::new(&env);
        fingerprint(&mut repaired_dirs, None, &src_dir).unwrap();
        let repaired = repaired_dirs.lookups.as_ref().and_then(|l| l.get_resolved("alpha")).flatten();
        assert!(repaired.as_deref().is_some_and(|p| p.ends_with(&join_path(&["scalable", "apps", "alpha.svg"]))), "expected repaired cache for alpha, got {repaired:?}");

        // An unwritable cache directory still computes the fingerprint
        // cleanly without an error.
        if let Some(cache_home) = env.get("XDG_CACHE_HOME") {
            let _ = std::fs::remove_dir_all(cache_home);
            write_file(Path::new(cache_home), b"blocker");
        }
        assert!(fingerprint(&mut Dirs::new(&env), None, &src_dir).is_ok(), "Fingerprint failed with unwritable cache dir");
    }

    #[test]
    fn embedded_fingerprint() {
        let (env, _, _, _) = fixture_env("embedded-fp");
        let mut dirs = Dirs::new(&env);
        let fp = fingerprint(&mut dirs, Some(&Assets::EMBEDDED), "").unwrap();
        assert!(fp.len() == 64 && fp.bytes().all(|b| b.is_ascii_hexdigit()), "embedded Fingerprint = {fp:?}");
    }
}
