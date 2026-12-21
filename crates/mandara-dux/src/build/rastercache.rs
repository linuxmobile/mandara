//! The raster disk caches: validated PNG checks, downsampled embeds, and
//! raster logo cutouts shared across builds.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

use sha2::{Digest as _, Sha256};

use crate::error::Result;
use crate::ink;
use crate::raster;
use crate::xdg;

use super::PngChecks;

/// The cache version, bumped when the embed algorithm changes.
pub fn embed_raster_version() -> String {
    format!("embed-raster-v1:{}", raster::EMBED_RASTER_SIDE)
}

fn auto_cutout_version() -> String {
    format!("auto-cutout-v2:{}", super::legibility_key())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Tracks the cache entries one theme build used, so stale ones can be
/// pruned after publishing.
pub struct RasterDiskCache {
    dir: String,
    started: SystemTime,
    used: Mutex<HashSet<String>>,
}

/// One raster cache file and the source state it was made from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RasterCacheEntry {
    pub name: String,
    pub file: String,
    pub source: String,
    pub state: String,
}

impl RasterDiskCache {
    /// A cache for `kind` under `cache_home`'s Dux directory, if there is one.
    pub fn new(cache_home: &str, kind: &str) -> Option<Self> {
        if cache_home.is_empty() {
            return None;
        }
        Some(Self { dir: xdg::dirs::join_path(&[cache_home, "dux-icons", kind]), started: SystemTime::now(), used: Mutex::new(HashSet::new()) })
    }

    /// The cache entry for `path` at a content `version`.
    pub fn entry(&self, path: &str, version: &str) -> RasterCacheEntry {
        if path.is_empty() {
            return RasterCacheEntry::default();
        }
        let source = xdg::real_path(path);
        let state = xdg::file_content_state(Path::new(&source));
        if state == "-" {
            return RasterCacheEntry::default();
        }
        let mut hasher = Sha256::new();
        hasher.update(format!("{source}\u{0}{state}\u{0}{version}"));
        let name = hex(&hasher.finalize());
        RasterCacheEntry { name: name.clone(), file: xdg::dirs::join_path(&[&self.dir, &name]), source, state }
    }

    pub fn use_entry(&self, entry: &RasterCacheEntry) {
        if !entry.name.is_empty() {
            self.used.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(entry.name.clone());
        }
    }

    /// Removes unused entries older than this build's start; call it only
    /// after publishing.
    pub fn prune(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        let used = self.used.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.file_type().is_ok_and(|t| t.is_file()) || used.contains(&name) || name.len() != 64 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            if entry.metadata().is_ok_and(|info| info.modified().is_ok_and(|modified| modified < self.started)) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

impl RasterCacheEntry {
    pub fn write(&self, data: &[u8]) {
        if !self.file.is_empty() && xdg::file_content_state(Path::new(&self.source)) == self.state {
            let _ = xdg::write_cache_file(&self.file, data);
        }
    }
}

/// Whether a path's extension is a raster worth caching.
pub fn is_cacheable_raster_ext(path: &str) -> bool {
    matches!(Path::new(path).extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref(), Some("png" | "jpg" | "jpeg"))
}

/// Checks PNG bytes through `checks`, or the header limits when there is no cache.
pub fn check_png_bytes(checks: Option<&PngChecks>, data: &[u8]) -> Result<(u32, u32)> {
    match checks {
        Some(checks) => checks.check(data),
        None => raster::png_check(data),
    }
}

/// A validated cached PNG, or a hit with empty data for an unsupported
/// source: `(data, width, height, hit)`.
pub fn cached_embed_raster(entry: &RasterCacheEntry, checks: Option<&PngChecks>) -> Option<(Vec<u8>, u32, u32, bool)> {
    if entry.file.is_empty() {
        return None;
    }
    let data = raster::read_source(Path::new(&entry.file)).ok()?;
    if data.is_empty() {
        return Some((Vec::new(), 0, 0, true));
    }
    let (w, h) = check_png_bytes(checks, &data).ok()?;
    if w.max(h) > raster::EMBED_RASTER_SIDE {
        return None;
    }
    Some((data, w, h, true))
}

/// Area-downsamples oversized PNG/JPEG bytes and caches the result:
/// `(mime, data, width, height)`.
pub fn downsample_embed_raster(entry: &RasterCacheEntry, kind: &str, data: &[u8], checks: Option<&PngChecks>) -> Option<(String, Vec<u8>, u32, u32)> {
    if !matches!(kind, "png" | "jpeg") {
        return None;
    }
    let Ok(decoded) = raster::decode_raster(data) else {
        entry.write(&[]);
        return None;
    };
    let scaled = raster::downsample(decoded.image, raster::EMBED_RASTER_SIDE);
    let (ow, oh) = scaled.dimensions();
    let encoded = raster::encode_png_level(ow, oh, scaled.as_raw(), image::codecs::png::CompressionType::Default).ok()?;
    if let Some(checks) = checks {
        let _ = checks.check(&encoded);
    }
    entry.write(&encoded);
    Some(("image/png".to_string(), encoded, ow, oh))
}

/// The cutout cache entry for `path`, if its extension can be cut.
fn auto_cutout_entry(cache: &RasterDiskCache, path: &str) -> Option<RasterCacheEntry> {
    if !matches!(Path::new(path).extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref(), Some("png" | "jpg" | "jpeg")) {
        return None;
    }
    let entry = cache.entry(path, &auto_cutout_version());
    (!entry.file.is_empty()).then_some(entry)
}

/// Cached accepted PNG cutouts and empty results for logos without a
/// readable mark: `(png, width, height)`.
pub fn auto_cutout(cache: &RasterDiskCache, path: &str, checks: &PngChecks) -> Option<(Vec<u8>, [u32; 2])> {
    let entry = auto_cutout_entry(cache, path)?;
    cache.use_entry(&entry);
    if let Ok(data) = raster::read_source(Path::new(&entry.file)) {
        if data.is_empty() {
            return None;
        }
        if let Ok((w, h)) = checks.check(&data) {
            return Some((data, [w, h]));
        }
    }
    cut_auto_cutout(&entry)
}

/// Cuts one logo and caches the result: `(png, width, height)`.
pub fn cut_auto_cutout(entry: &RasterCacheEntry) -> Option<(Vec<u8>, [u32; 2])> {
    let data = raster::read_source(Path::new(&entry.source)).ok()?;
    let Ok(source) = raster::decode_raster(&data) else {
        entry.write(&[]);
        return None;
    };
    let (mark, _) = ink::cutout(&source.image);
    let Some(mark) = mark else {
        entry.write(&[]);
        return None;
    };
    let (width, height) = mark.dimensions();
    let cut = raster::Raster { width, height, format: "png", image: mark };
    if !super::cutout_raster_legibility(&cut).readable() {
        entry.write(&[]);
        return None;
    }
    let encoded = raster::encode_png(width, height, cut.image.as_raw()).ok()?;
    entry.write(&encoded);
    Some((encoded, [width, height]))
}
