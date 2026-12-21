//! Cached, bounded measurements of vendor artwork: tones, ink, small rasters,
//! isolated plate marks, PNG checks and glyph legibility.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::OnceLock;

use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};

use crate::assets::Assets;
use crate::color;
use crate::error::{DuxError, Result};
use crate::ink::{self, Ink, InkData};
use crate::raster::{self, Raster};
use crate::svg::{self, Document};
use crate::xdg::{self, Dirs};

use super::SourceFile;

/// The measurement cache version; older files are ignored.
pub const MEASURE_VERSION: u64 = 5;
/// The cache file, under the XDG cache home.
pub const MEASURES_FILE: &str = "dux-icons/measures.json";
/// Workers measuring artwork in parallel.
pub const MEASURE_WORKERS: usize = 8;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PngCheckResult {
    dims: [u32; 2],
    skip: String,
}

#[derive(Default)]
struct PngState {
    known: HashMap<String, PngCheckResult>,
    used: HashSet<String>,
    dirty: bool,
}

/// Caches PNG header checks by SHA-256 digest of the bytes.
#[derive(Default)]
pub struct PngChecks {
    state: Mutex<PngState>,
}

impl PngChecks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads previously saved entries, ignoring malformed ones.
    pub fn restore(&self, saved: &Map<String, Value>) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.used = HashSet::new();
        state.dirty = false;
        for (key, raw) in saved {
            if let Some(reason) = raw.as_str()
                && !reason.is_empty()
            {
                state.known.insert(key.clone(), PngCheckResult { dims: [0; 2], skip: reason.to_string() });
                continue;
            }
            if let Some(dims) = raw.as_array().filter(|dims| dims.len() == 2).and_then(|dims| Some([dims[0].as_u64()? as u32, dims[1].as_u64()? as u32]))
                && dims[0] > 0
                && dims[1] > 0
            {
                state.known.insert(key.clone(), PngCheckResult { dims, skip: String::new() });
            }
        }
    }

    /// Validates PNG data through the cache, recording hits and misses.
    pub fn check(&self, data: &[u8]) -> Result<(u32, u32)> {
        let key = hex(&sha256(data));
        {
            let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(result) = state.known.get(&key).cloned() {
                state.used.insert(key);
                if !result.skip.is_empty() {
                    return Err(DuxError::skip(result.skip));
                }
                return Ok((result.dims[0], result.dims[1]));
            }
        }
        let result = match raster::png_check(data) {
            Ok((w, h)) => PngCheckResult { dims: [w, h], skip: String::new() },
            Err(err) => PngCheckResult { dims: [0; 2], skip: err.skip_reason().map_or_else(|| "bad-png".to_string(), str::to_string) },
        };
        {
            let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            state.known.insert(key.clone(), result.clone());
            state.used.insert(key);
            state.dirty = true;
        }
        if !result.skip.is_empty() {
            return Err(DuxError::skip(result.skip));
        }
        Ok((result.dims[0], result.dims[1]))
    }

    /// The serializable entries, optionally pruned to those used in this run.
    pub fn dump(&self, prune: bool) -> Map<String, Value> {
        let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut out = Map::new();
        for (key, result) in &state.known {
            if prune && !state.used.contains(key) {
                continue;
            }
            let value = if !result.skip.is_empty() {
                Value::String(result.skip.clone())
            } else {
                Value::Array(vec![Value::from(result.dims[0]), Value::from(result.dims[1])])
            };
            out.insert(key.clone(), value);
        }
        out
    }

    pub fn is_dirty(&self) -> bool {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).dirty
    }
}

/// The shapes dropped for a plate-mark isolation and the ink of the
/// remaining mark.
#[derive(Clone, Debug)]
pub struct MarkData {
    pub drop: Vec<usize>,
    pub ink: InkData,
}

/// Measured products of one source file; the `has_*` flags tell an absent
/// key from a null measurement.
#[derive(Clone, Debug, Default)]
pub struct MeasureEntry {
    pub has_tones: bool,
    pub tones: Option<[f64; 3]>,
    pub bleed: bool,
    pub has_ink: bool,
    pub ink: Option<InkData>,
    pub has_small: bool,
    pub small: Option<String>,
    pub has_mark: bool,
    pub mark: Option<MarkData>,
    pub glyph: Option<GlyphGuess>,
    pub cutout_readable: Option<bool>,
}

impl MeasureEntry {
    fn is_empty(&self) -> bool {
        !self.has_tones && !self.has_ink && !self.has_small && !self.has_mark
    }

    fn all_nil(&self) -> bool {
        self.tones.is_none() && self.ink.is_none() && self.small.is_none() && self.mark.is_none()
    }

    fn has_want(&self, want: &str) -> bool {
        match want {
            "tones" => self.has_tones,
            "ink" => self.has_ink,
            "small" => self.has_small,
            "mark" => self.has_mark,
            _ => false,
        }
    }

    fn merge(&mut self, other: &Self) {
        if other.has_tones {
            self.has_tones = true;
            self.tones = other.tones;
            self.bleed = other.bleed;
        }
        if other.has_ink {
            self.has_ink = true;
            self.ink = other.ink.clone();
        }
        if other.has_small {
            self.has_small = true;
            self.small = other.small.clone();
        }
        if other.has_mark {
            self.has_mark = true;
            self.mark = other.mark.clone();
        }
    }

    /// The entry as JSON, absent keys left out.
    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        if self.has_tones {
            map.insert("tones".to_string(), self.tones.map_or(Value::Null, |tones| Value::Array(tones.iter().map(|v| Value::from(*v)).collect())));
            if self.bleed {
                map.insert("bleed".to_string(), Value::Bool(true));
            }
        }
        if self.has_ink {
            map.insert("ink".to_string(), self.ink.as_ref().map_or(Value::Null, InkData::to_json));
        }
        if self.has_small {
            map.insert("small".to_string(), self.small.as_ref().map_or(Value::Null, |s| Value::String(s.clone())));
        }
        if self.has_mark {
            map.insert("mark".to_string(), self.mark.as_ref().map_or(Value::Null, MarkData::to_json));
        }
        if let Some(glyph) = &self.glyph {
            map.insert("glyph".to_string(), glyph.to_json());
        }
        if let Some(readable) = self.cutout_readable {
            map.insert("cutoutReadable".to_string(), Value::Bool(readable));
        }
        Value::Object(map)
    }

    /// Reads an entry, keeping a flag only when its value parses.
    pub fn from_json(value: &Value) -> Self {
        let mut entry = Self::default();
        let Some(raw) = value.as_object() else { return entry };
        if let Some(r) = raw.get("tones") {
            entry.has_tones = true;
            if !r.is_null() {
                if let Some(vals) = r.as_array().filter(|vals| vals.len() == 3).and_then(|vals| Some([vals[0].as_f64()?, vals[1].as_f64()?, vals[2].as_f64()?])) {
                    entry.tones = Some(vals);
                } else {
                    entry.has_tones = false;
                }
            }
            if let Some(Value::Bool(bleed)) = raw.get("bleed").filter(|_| entry.has_tones) {
                entry.bleed = *bleed;
            }
        }
        if let Some(r) = raw.get("ink") {
            entry.has_ink = true;
            if !r.is_null() {
                match InkData::from_json(r) {
                    Ok(ink) => entry.ink = Some(ink),
                    Err(_) => entry.has_ink = false,
                }
            }
        }
        if let Some(r) = raw.get("small") {
            entry.has_small = true;
            if !r.is_null() {
                match r.as_str() {
                    Some(s) => entry.small = Some(s.to_string()),
                    None => entry.has_small = false,
                }
            }
        }
        if let Some(r) = raw.get("mark") {
            entry.has_mark = true;
            if !r.is_null() {
                match MarkData::from_json(r) {
                    Some(mark) => entry.mark = Some(mark),
                    None => entry.has_mark = false,
                }
            }
        }
        if let Some(r) = raw.get("glyph")
            && let Some(guess) = GlyphGuess::from_json(r)
            && matches!(guess.stage.as_str(), "solid" | "luma-holes" | "depth")
        {
            entry.glyph = Some(guess);
        }
        if let Some(r) = raw.get("cutoutReadable") {
            entry.cutout_readable = r.as_bool();
        }
        entry
    }
}

impl MarkData {
    fn to_json(&self) -> Value {
        serde_json::json!({"drop": self.drop, "ink": self.ink.to_json()})
    }

    fn from_json(value: &Value) -> Option<Self> {
        let raw = value.as_object()?;
        let drop: Vec<usize> = raw.get("drop")?.as_array()?.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect();
        let ink = InkData::from_json(raw.get("ink")?).ok()?;
        Some(Self { drop, ink })
    }
}

/// A guessed one-colour glyph: the tint stage, its alpha row and whether it
/// reads at dock size.
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphGuess {
    pub stage: String,
    pub row: [f64; 5],
    pub readable: bool,
}

impl GlyphGuess {
    fn to_json(&self) -> Value {
        serde_json::json!({"stage": self.stage, "row": self.row, "readable": self.readable})
    }

    fn from_json(value: &Value) -> Option<Self> {
        let raw = value.as_object()?;
        let stage = raw.get("stage")?.as_str()?.to_string();
        let row: Vec<f64> = raw.get("row")?.as_array()?.iter().filter_map(Value::as_f64).collect();
        if row.len() != 5 {
            return None;
        }
        Some(Self { stage, row: [row[0], row[1], row[2], row[3], row[4]], readable: raw.get("readable")?.as_bool()? })
    }
}

/// The legibility algorithm's version, over the constants it depends on.
pub fn legibility_key() -> &'static str {
    static KEY: OnceLock<String> = OnceLock::new();
    KEY.get_or_init(|| {
        let mut hasher = Sha256::new();
        for v in [
            ink::LEGIBLE_DOCK,
            ink::LEGIBLE_MIN_GRID as f64,
            ink::LEGIBLE_SOLID,
            ink::LEGIBLE_MIN_SIDE as f64,
            ink::LEGIBLE_MAX_BLUR,
            ink::LEGIBLE_BLOB_FILL,
            ink::LEGIBLE_MIN_HOLES,
            ink::INK_ALPHA,
            ink::INK_FAINT,
            color::TINT_HUE_CHROMA,
            color::TINT_HUE_SPREAD,
            raster::INK_GRID_SIZE as f64,
            raster::INK_SAMPLE_COUNT as f64,
            color::CANVAS,
            color::GLYPH_GUESS,
            color::GLYPH_SIZE,
            color::CUTOUT_MARGIN,
        ] {
            hasher.update(v.to_bits().to_be_bytes());
        }
        format!("v2-{}", hex(&hasher.finalize()))
    })
}

/// The parsed `NxN` or `NxN@Sx` size directory: `(size, scale)`.
fn parse_size_dir(name: &str) -> Option<(u32, u32)> {
    let (size, rest) = name.split_once('x')?;
    let size: u32 = size.parse().ok()?;
    let mut scale = 1;
    if let Some(at) = rest.find('@') {
        let scale_text = &rest[at + 1..];
        scale = scale_text.strip_suffix('x').unwrap_or(scale_text).parse().ok()?;
        rest[..at].parse::<u32>().ok()?;
    } else {
        rest.parse::<u32>().ok()?;
    }
    Some((size, scale))
}

/// The same icon in other size directories of its hicolor-style theme with
/// at least `need` pixels on a side, smallest first, verified inside the
/// theme or `roots`.
pub fn sibling_rasters(path: &str, need: i64, roots: &[String], listings: &mut HashMap<String, Option<Vec<String>>>) -> Vec<String> {
    let context = xdg::dirs::base_path(&xdg::dirs::dir_path(path));
    let size_dir = xdg::dirs::dir_path(&xdg::dirs::dir_path(path));
    let size_name = xdg::dirs::base_path(&size_dir);
    if parse_size_dir(&size_name).is_none() {
        return Vec::new();
    }
    let theme_root = xdg::dirs::dir_path(&size_dir);
    if !listings.contains_key(&theme_root) {
        let folders = std::fs::read_dir(&theme_root).ok().map(|entries| {
            let mut names: Vec<String> = entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
            names.sort();
            names
        });
        listings.insert(theme_root.clone(), folders);
    }
    let Some(folders) = listings.get(&theme_root).cloned().flatten() else { return Vec::new() };
    let base_name = xdg::dirs::base_path(path);
    let mut found: Vec<(u32, String)> = Vec::new();
    for folder_name in folders {
        let Some((size, scale)) = parse_size_dir(&folder_name) else { continue };
        let folder = xdg::dirs::join_path(&[&theme_root, &folder_name]);
        if folder == size_dir {
            continue;
        }
        let pixels = size * scale;
        if i64::from(pixels) >= need {
            let target = xdg::dirs::join_path(&[&folder, &context, &base_name]);
            if std::fs::metadata(&target).is_ok_and(|info| info.is_file()) {
                found.push((pixels, target));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let home = [xdg::real_path(&theme_root)];
    found.into_iter().map(|(_, path)| path).filter(|path| xdg::within(path, &home) || xdg::within(path, roots)).collect()
}

/// Reads `p` if it is a valid PNG matching `dims`' aspect ratio with longer
/// side in `[least, max(dims))`.
pub fn raster_copy(p: &str, dims: [u32; 2], least: i64, measured: bool, checker: &PngChecks) -> Option<Vec<u8>> {
    let (w, h) = raster::png_dims(Path::new(p))?;
    let longer = w.max(h);
    let target_longer = dims[0].max(dims[1]);
    if i64::from(longer) < least || longer >= target_longer {
        return None;
    }
    if u64::from(w) * u64::from(dims[1]) != u64::from(h) * u64::from(dims[0]) {
        return None;
    }
    let data = raster::read_source(Path::new(p)).ok()?;
    let (cw, ch) = checker.check(&data).ok()?;
    if cw != w || ch != h {
        return None;
    }
    if measured && (data.len() <= 28 || data[28] != 0 || u64::from(w) * u64::from(h) > raster::MAX_DECODE_PIXELS) {
        return None;
    }
    Some(data)
}

/// The smallest valid sibling PNG of at least [`raster::ANALYSIS_SIDE`]
/// pixels when `p` is larger, else `p`.
pub fn analysis_source(p: &str, roots: &[String], listings: &mut HashMap<String, Option<Vec<String>>>, checker: &PngChecks) -> String {
    let Some((w, h)) = raster::png_dims(Path::new(p)) else { return p.to_string() };
    if w.max(h) <= raster::ANALYSIS_SIDE {
        return p.to_string();
    }
    for smaller in sibling_rasters(p, i64::from(raster::ANALYSIS_SIDE), roots, listings) {
        if raster_copy(&smaller, [w, h], i64::from(raster::ANALYSIS_SIDE), true, checker).is_some() {
            return smaller;
        }
    }
    p.to_string()
}

fn lab_dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (d0, d1, d2) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (d0 * d0 + d1 * d1 + d2 * d2).sqrt()
}

/// The `root.iter()` indices of elements that do not belong to `plate`'s
/// isolated mark, or `None` when the plate or mark cannot be cleanly
/// separated.
pub fn plate_mark(doc: &Document, plate: &ink::Plate) -> Option<Vec<usize>> {
    let mark_pts = plate.mark();
    if mark_pts.is_empty() {
        return None;
    }
    let root = doc.root();
    let vp = doc.viewport_map(root, color::Slot { x: 0.0, y: 0.0, size: color::CANVAS }).ok()?;
    let all_shapes = svg::shapes(doc).ok()?;
    let plate_rgb = color::parse_hex(&plate.color).ok()?;
    let plate_lab = color::rgb_to_lab(plate_rgb);
    let mut boxes: Vec<Option<[f64; 4]>> = Vec::with_capacity(all_shapes.len());
    for shape in &all_shapes {
        let (bbox, known) = svg::shape_box(doc, shape.element, &shape.local, shape.ctm, &shape.state);
        if !known {
            return None;
        }
        boxes.push(bbox.map(|bbox| [vp.tx + vp.sx * bbox[0], vp.ty + vp.sy * bbox[1], vp.tx + vp.sx * bbox[2], vp.ty + vp.sy * bbox[3]]));
    }
    let mut found_idx = None;
    for (i, shape) in all_shapes.iter().enumerate() {
        let Some(bbox) = boxes[i] else { continue };
        if shape.local == "image" || shape.local == "line" {
            continue;
        }
        let Some(rgb) = svg::solid_rgb(shape.state.get("fill").map_or("", String::as_str)) else { continue };
        if lab_dist(color::rgb_to_lab(rgb), plate_lab) > ink::MARK_NEAR[0] {
            continue;
        }
        if svg::opacity(shape.state.get("opacity").map_or("", String::as_str)).min(svg::opacity(shape.state.get("fill-opacity").map_or("", String::as_str))) < 1.0 {
            continue;
        }
        let max_diff = (0..4).map(|k| (bbox[k] - plate.box_[k]).abs()).fold(0.0, f64::max);
        if max_diff <= ink::MARK_NEAR[1] {
            found_idx = Some(i);
        }
    }
    let found_idx = found_idx?;
    let pad = ink::MARK_NEAR[1];
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (mark_pts[0][0], mark_pts[0][1], mark_pts[0][0], mark_pts[0][1]);
    for pt in &mark_pts[1..] {
        min_x = min_x.min(pt[0]);
        min_y = min_y.min(pt[1]);
        max_x = max_x.max(pt[0]);
        max_y = max_y.max(pt[1]);
    }
    let mark_box = [min_x - pad, min_y - pad, max_x + pad, max_y + pad];
    let mut dropped: Vec<usize> = (0..=found_idx).map(|i| all_shapes[i].element).collect();
    let mut kept = 0;
    for i in found_idx + 1..all_shapes.len() {
        let Some(bbox) = boxes[i] else {
            dropped.push(all_shapes[i].element);
            continue;
        };
        if bbox[2] <= mark_box[0] || bbox[0] >= mark_box[2] || bbox[3] <= mark_box[1] || bbox[1] >= mark_box[3] {
            dropped.push(all_shapes[i].element);
        } else if mark_box[0] <= bbox[0] && mark_box[1] <= bbox[1] && bbox[2] <= mark_box[2] && bbox[3] <= mark_box[3] {
            kept += 1;
        } else {
            return None;
        }
    }
    if kept == 0 {
        return None;
    }
    let mut seen = HashSet::with_capacity(dropped.len());
    for el in &dropped {
        if !seen.insert(*el) {
            return None;
        }
    }
    let referenced = svg::referenced_ids(doc);
    let order: HashMap<usize, usize> = doc.iter().into_iter().enumerate().map(|(idx, node)| (node, idx)).collect();
    for el in &dropped {
        let mut node = *el;
        while node != root {
            let parent = doc.element(node).parent?;
            let node_id = doc.attr(node, "id");
            if (!node_id.is_empty() && referenced.contains(node_id)) || svg::is_no_render(&doc.element(parent).local) {
                return None;
            }
            node = parent;
        }
    }
    let mut indices: Vec<usize> = dropped.iter().map(|el| order[el]).collect();
    indices.sort_unstable();
    Some(indices)
}

/// The dropped indices and isolated mark ink for an SVG whose plate mark
/// isolates cleanly; `doc` is trimmed to the mark when successful.
pub fn measure_mark(doc: &mut Document, measured: &Ink) -> Option<MarkData> {
    if !measured.reliable || measured.plate.is_none() {
        return None;
    }
    let plate = measured.plate.as_ref()?;
    let mark_pts = plate.mark();
    if mark_pts.is_empty() {
        return None;
    }
    let dropped = plate_mark(doc, plate)?;
    doc.drop_elements(&dropped).ok()?;
    let grid = svg::svg_grid(doc).ok()?;
    let mark_ink = Ink::new(&grid).ok()?;
    if !mark_ink.reliable {
        return None;
    }
    let pad = ink::MARK_NEAR[1];
    let inside = mark_ink.box_[0] >= plate.box_[0] - pad && mark_ink.box_[1] >= plate.box_[1] - pad && mark_ink.box_[2] <= plate.box_[2] + pad && mark_ink.box_[3] <= plate.box_[3] + pad;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (mark_pts[0][0], mark_pts[0][1], mark_pts[0][0], mark_pts[0][1]);
    for pt in &mark_pts[1..] {
        min_x = min_x.min(pt[0]);
        min_y = min_y.min(pt[1]);
        max_x = max_x.max(pt[0]);
        max_y = max_y.max(pt[1]);
    }
    let holds = mark_ink.box_[0] <= min_x + pad && mark_ink.box_[1] <= min_y + pad && mark_ink.box_[2] >= max_x - pad && mark_ink.box_[3] >= max_y - pad;
    if !inside || !holds {
        return None;
    }
    Some(MarkData { drop: dropped, ink: mark_ink.dump() })
}

fn round6(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

/// Reads a source for measuring: from disk when it has a path, else from the
/// asset tree.
fn read_measure_source(assets: Option<&Assets>, source: &SourceFile) -> Result<Vec<u8>> {
    match &source.disk_path {
        Some(path) => raster::read_source(path),
        None => {
            let assets = assets.ok_or_else(|| DuxError::skip("unreadable"))?;
            super::read_source_bytes(assets, source)
        }
    }
}

/// Decodes `source` once and computes the requested products (`tones`,
/// `ink`, `small`, `mark`).
pub fn measure(assets: Option<&Assets>, source: &SourceFile, wants: &HashSet<String>) -> MeasureEntry {
    let mut entry = MeasureEntry {
        has_tones: wants.contains("tones"),
        has_ink: wants.contains("ink"),
        has_small: wants.contains("small"),
        has_mark: wants.contains("mark"),
        ..Default::default()
    };
    let Ok(data) = read_measure_source(assets, source) else { return entry };
    match raster::sniff(&data) {
        "svg" => {
            if !wants.contains("tones") && !wants.contains("ink") && !wants.contains("mark") {
                return entry;
            }
            let Ok(doc) = Document::parse(&data) else { return entry };
            if wants.contains("tones")
                && let Ok(tones) = svg::svg_tones(&doc, true)
                && let Some(levels) = svg::tone_levels(&tones)
            {
                entry.tones = Some([round6(levels[0]), round6(levels[1]), round6(levels[2])]);
            }
            if wants.contains("ink")
                && let Ok(grid) = svg::svg_grid(&doc)
                && let Ok(measured) = Ink::new(&grid)
            {
                entry.ink = Some(measured.dump());
            }
            if wants.contains("mark") {
                let measured = match &entry.ink {
                    Some(ink_data) => ink::load_ink(ink_data.clone()).ok(),
                    None => svg::svg_grid(&doc).ok().and_then(|grid| Ink::new(&grid).ok()),
                };
                let mut doc = doc;
                if let Some(measured) = measured {
                    entry.mark = measure_mark(&mut doc, &measured);
                }
            }
        }
        "png" | "xpm" => {
            let Ok(r) = raster::decode_raster(&data) else { return entry };
            if wants.contains("tones") {
                let tones = raster::raster_tones(&r);
                if let Some(levels) = svg::tone_levels(&tones) {
                    entry.tones = Some([round6(levels[0]), round6(levels[1]), round6(levels[2])]);
                    entry.bleed = raster::full_bleed(&r);
                }
            }
            if wants.contains("ink") {
                let grid = raster::raster_grid(&r);
                if let Ok(measured) = Ink::new(&grid) {
                    entry.ink = Some(measured.dump());
                }
            }
            if wants.contains("small") && r.width.max(r.height) > 2 * raster::SMALL_RASTER_SIDE
                && let Ok(png) = raster::small_raster(&r)
            {
                use base64::Engine as _;
                entry.small = Some(base64::engine::general_purpose::STANDARD.encode(png));
            }
        }
        _ => {}
    }
    entry
}

/// A source file with the measurement products to ensure are cached.
#[derive(Clone, Debug)]
pub struct PrefetchItem {
    pub source: SourceFile,
    pub wants: HashSet<String>,
}

#[derive(Clone, Debug)]
struct ResolvedSource {
    sf: SourceFile,
    key: String,
}

struct MeasuresState {
    wants: HashSet<String>,
    known: HashMap<String, MeasureEntry>,
    used: HashMap<String, MeasureEntry>,
    dirty: bool,
    sources: HashMap<SourceFile, Option<ResolvedSource>>,
    listings: HashMap<String, Option<Vec<String>>>,
}

/// Caches vendor icon measurements (tones, ink, small raster, plate mark)
/// and PNG checks on disk.
pub struct Measures {
    path: String,
    roots: Vec<String>,
    assets: Option<Assets>,
    png_checks: PngChecks,
    state: Mutex<MeasuresState>,
}

impl Measures {
    /// Loads cached measurements from `$XDG_CACHE_HOME/dux-icons/measures.json`
    /// when valid.
    pub fn new(dirs: Option<&Dirs>, assets: Option<Assets>, wants: &[&str]) -> Self {
        let mut measures = Self {
            path: String::new(),
            roots: Vec::new(),
            assets,
            png_checks: PngChecks::new(),
            state: Mutex::new(MeasuresState {
                wants: wants.iter().map(|w| (*w).to_string()).collect(),
                known: HashMap::new(),
                used: HashMap::new(),
                dirty: false,
                sources: HashMap::new(),
                listings: HashMap::new(),
            }),
        };
        if let Some(dirs) = dirs {
            measures.path = xdg::dirs::join_path(&[&dirs.cache_home, MEASURES_FILE]);
            measures.roots = dirs.icon_roots().to_vec();
            if let Ok(raw) = std::fs::read(&measures.path)
                && let Ok(disk) = serde_json::from_slice::<Value>(&raw)
                && disk.get("version").and_then(Value::as_u64) == Some(MEASURE_VERSION)
                && let Some(entries) = disk.get("entries").and_then(Value::as_object)
            {
                let mut state = measures.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                for (key, value) in entries {
                    state.known.insert(key.clone(), MeasureEntry::from_json(value));
                }
                if let Some(checked) = disk.get("checked").and_then(Value::as_object) {
                    measures.png_checks.restore(checked);
                }
            }
        }
        measures
    }

    pub fn png_checker(&self) -> &PngChecks {
        &self.png_checks
    }

    /// Replaces the set of cached measurement kinds requested on lookup.
    pub fn set_wants(&self, wants: &[&str]) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.wants = wants.iter().map(|w| (*w).to_string()).collect();
    }

    fn keyed_disk(source: &str) -> Option<ResolvedSource> {
        let info = std::fs::metadata(source).ok()?;
        #[cfg(unix)]
        let (size, mtime) = {
            use std::os::unix::fs::MetadataExt as _;
            (info.size(), info.mtime() * 1_000_000_000 + info.mtime_nsec())
        };
        #[cfg(not(unix))]
        let (size, mtime) = (info.len(), info.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as i64).unwrap_or(0));
        Some(ResolvedSource { sf: SourceFile { disk_path: Some(source.into()), ..Default::default() }, key: format!("{}\n{size}\n{mtime}", xdg::real_path(source)) })
    }

    fn keyed_src(&self, sf: &SourceFile) -> Option<ResolvedSource> {
        let assets = self.assets.as_ref()?;
        let data = super::read_source_bytes(assets, sf).ok()?;
        Some(ResolvedSource { sf: sf.clone(), key: format!("src:{}\n{}", sf.src_rel, hex(&sha256(&data))) })
    }

    fn cached(state: &MeasuresState, key: &str) -> MeasureEntry {
        if let Some(entry) = state.used.get(key) {
            return entry.clone();
        }
        state.known.get(key).cloned().unwrap_or_default()
    }

    /// Resolves a source and its cached entry, refreshing caches as it goes.
    fn lookup(&self, state: &mut MeasuresState, sf: &SourceFile) -> Option<(ResolvedSource, MeasureEntry)> {
        if sf.disk_path.is_none() {
            if !state.sources.contains_key(sf) {
                let resolved = self.keyed_src(sf);
                state.sources.insert(sf.clone(), resolved);
            }
            let resolved = state.sources.get(sf)?.clone()?;
            let entry = Self::cached(state, &resolved.key);
            return Some((resolved, entry));
        }
        if !state.sources.contains_key(sf) {
            let analysed = analysis_source(sf.disk_path.as_ref()?.to_str()?, &self.roots, &mut state.listings, &self.png_checks);
            let resolved = Self::keyed_disk(&analysed);
            state.sources.insert(sf.clone(), resolved);
        }
        let mut resolved = state.sources.get(sf)?.clone()?;
        let mut entry = Self::cached(state, &resolved.key);
        if resolved.sf.disk_path != sf.disk_path && !entry.is_empty() && entry.all_nil() {
            state.used.insert(resolved.key.clone(), entry);
            let refreshed = Self::keyed_disk(sf.disk_path.as_ref()?.to_str()?);
            state.sources.insert(sf.clone(), refreshed.clone());
            resolved = refreshed?;
            entry = Self::cached(state, &resolved.key);
        }
        Some((resolved, entry))
    }

    fn missing_wants(&self, state: &MeasuresState, entry: &MeasureEntry, want: &str, override_: Option<&HashSet<String>>) -> HashSet<String> {
        let target = override_.unwrap_or(&state.wants);
        let mut missing: HashSet<String> = target.iter().filter(|w| !entry.has_want(w)).cloned().collect();
        if !want.is_empty() && !entry.has_want(want) {
            missing.insert(want.to_string());
        }
        missing
    }

    fn entry(&self, sf: &SourceFile, want: &str, override_: Option<&HashSet<String>>) -> MeasureEntry {
        for _ in 0..2 {
            let (resolved, current, missing) = {
                let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let Some((resolved, current)) = self.lookup(&mut state, sf) else { return MeasureEntry::default() };
                let missing = self.missing_wants(&state, &current, want, override_);
                (resolved, current, missing)
            };
            let current = if missing.is_empty() {
                let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                state.used.insert(resolved.key.clone(), current.clone());
                current
            } else {
                let measured = measure(self.assets.as_ref(), &resolved.sf, &missing);
                let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let mut current = Self::cached(&state, &resolved.key);
                current.merge(&measured);
                state.used.insert(resolved.key.clone(), current.clone());
                state.dirty = true;
                current
            };
            if resolved.sf.disk_path == sf.disk_path || !current.all_nil() {
                return current;
            }
        }
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.lookup(&mut state, sf).map(|(_, entry)| entry).unwrap_or_default()
    }

    /// Measures all uncached products across `items` with a bounded worker pool.
    pub fn prefetch(&self, items: &[PrefetchItem]) {
        struct Job {
            key: String,
            source: SourceFile,
            missing: HashSet<String>,
            size: u64,
        }
        let mut jobs_map: HashMap<String, usize> = HashMap::new();
        let mut jobs: Vec<Job> = Vec::new();
        {
            let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for item in items {
                let Some((resolved, current)) = self.lookup(&mut state, &item.source) else { continue };
                let missing: HashSet<String> = item.wants.iter().filter(|w| !current.has_want(w)).cloned().collect();
                if let Some(&idx) = jobs_map.get(&resolved.key) {
                    jobs[idx].missing.extend(missing);
                } else if !missing.is_empty() {
                    let size = resolved.sf.disk_path.as_deref().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
                    jobs_map.insert(resolved.key.clone(), jobs.len());
                    jobs.push(Job { key: resolved.key.clone(), source: resolved.sf, missing, size });
                }
                if !current.is_empty() || !jobs_map.get(&resolved.key).is_some_and(|&idx| jobs[idx].missing.is_empty()) {
                    state.used.insert(resolved.key, current);
                }
            }
        }
        if jobs.is_empty() {
            return;
        }
        jobs.sort_by(|a, b| b.size.cmp(&a.size).then(a.key.cmp(&b.key)));
        let workers = MEASURE_WORKERS.min(std::thread::available_parallelism().map_or(1, |n| n.get())).min(jobs.len());
        let results: Vec<Mutex<Option<MeasureEntry>>> = jobs.iter().map(|_| Mutex::new(None)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if idx >= jobs.len() {
                        break;
                    }
                    let measured = measure(self.assets.as_ref(), &jobs[idx].source, &jobs[idx].missing);
                    *results[idx].lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(measured);
                });
            }
        });
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (job, result) in jobs.iter().zip(&results) {
            let mut current = Self::cached(&state, &job.key);
            if let Some(measured) = result.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
                current.merge(measured);
            }
            state.used.insert(job.key.clone(), current);
        }
        state.dirty = true;
    }

    fn drop_field(&self, sf: &SourceFile, want: &str) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((resolved, mut current)) = self.lookup(&mut state, sf) else { return };
        match want {
            "ink" => {
                current.has_ink = false;
                current.ink = None;
            }
            "tones" => {
                current.has_tones = false;
                current.tones = None;
            }
            "small" => {
                current.has_small = false;
                current.small = None;
            }
            "mark" => {
                current.has_mark = false;
                current.mark = None;
            }
            _ => {}
        }
        state.used.insert(resolved.key, current);
    }

    /// The measured ink summary for `sf`, re-measuring if cached data is
    /// invalid.
    pub fn ink(&self, sf: &SourceFile, wants: Option<&HashSet<String>>) -> Option<Ink> {
        for _ in 0..2 {
            let current = self.entry(sf, "ink", wants);
            let data = current.ink?;
            match ink::load_ink(data) {
                Ok(loaded) => return Some(loaded),
                Err(_) => self.drop_field(sf, "ink"),
            }
        }
        None
    }

    /// The dropped element indices and isolated mark ink for SVG `sf`.
    pub fn mark(&self, sf: &SourceFile) -> Option<(Vec<usize>, Ink)> {
        let wants = HashSet::from(["mark".to_string()]);
        for _ in 0..2 {
            let current = self.entry(sf, "mark", Some(&wants));
            let mark = current.mark?;
            if let Ok(loaded) = ink::load_ink(mark.ink.clone()) {
                return Some((mark.drop, loaded));
            }
            self.drop_field(sf, "mark");
        }
        None
    }

    /// The cached or freshly measured `(low, body, high)` luminance levels.
    pub fn levels(&self, sf: &SourceFile, wants: Option<&HashSet<String>>) -> Option<[f64; 3]> {
        self.tones(sf, wants).map(|(levels, _)| levels)
    }

    /// [`Measures::levels`] plus whether the art is a full-bleed raster.
    pub fn tones(&self, sf: &SourceFile, wants: Option<&HashSet<String>>) -> Option<([f64; 3], bool)> {
        let current = self.entry(sf, "tones", wants);
        current.tones.map(|tones| (tones, current.bleed))
    }

    /// PNG bytes for small-panel icons when `sf` is a PNG larger than twice
    /// [`raster::SMALL_RASTER_SIDE`].
    pub fn small(&self, sf: &SourceFile, outline: bool, levels: Option<[f64; 3]>) -> Option<Vec<u8>> {
        let path = sf.disk_path.as_ref()?.to_str()?;
        let (w, h) = raster::png_dims(Path::new(path))?;
        if w.max(h) <= 2 * raster::SMALL_RASTER_SIDE {
            return None;
        }
        let measured_ink = if outline { self.ink(sf, None) } else { None };
        let roots = self.roots.clone();
        let mut listings = self.listings_snapshot();
        for sibling in sibling_rasters(path, i64::from(raster::SMALL_RASTER_SIDE), &roots, &mut listings) {
            if let Some(data) = raster_copy(&sibling, [w, h], i64::from(raster::SMALL_RASTER_SIDE), false, &self.png_checks)
                && self.alike(&SourceFile { disk_path: Some(sibling.into()), ..Default::default() }, measured_ink.as_ref(), levels)
            {
                return Some(data);
            }
        }
        {
            let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for (key, value) in listings {
                state.listings.insert(key, value);
            }
        }
        for _ in 0..2 {
            let current = self.entry(sf, "small", None);
            let encoded = current.small?;
            use base64::Engine as _;
            if let Ok(data) = base64::engine::general_purpose::STANDARD.decode(&encoded)
                && self.png_checks.check(&data).is_ok()
            {
                return Some(data);
            }
            self.drop_field(sf, "small");
        }
        None
    }

    fn listings_snapshot(&self) -> HashMap<String, Option<Vec<String>>> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).listings.clone()
    }

    fn alike(&self, sibling: &SourceFile, measured_ink: Option<&Ink>, levels: Option<[f64; 3]>) -> bool {
        let mut wants: HashSet<String> = HashSet::new();
        if measured_ink.is_some() {
            wants.insert("ink".to_string());
        }
        if levels.is_some() {
            wants.insert("tones".to_string());
        }
        if let Some(measured) = measured_ink {
            let Some(other) = self.ink(sibling, Some(&wants)) else { return false };
            if !ink::same_outline(Some(measured), Some(&other)) {
                return false;
            }
        }
        if let Some(levels) = levels {
            let Some((other, _)) = self.tones(sibling, Some(&wants)) else { return false };
            for i in 0..3 {
                if (levels[i] - other[i]).abs() > ink::SMALL_ALIKE_TONE {
                    return false;
                }
            }
        }
        true
    }

    /// Writes `measures.json` atomically on a best-effort basis and removes
    /// retired cache files.
    pub fn save(&self, prune: bool) {
        let (entries, checked, dirty) = {
            let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let entries: HashMap<String, MeasureEntry> = if prune {
                state.used.clone()
            } else {
                state.known.iter().chain(state.used.iter()).map(|(k, v)| (k.clone(), v.clone())).collect()
            };
            (entries, self.png_checks.dump(prune), state.dirty)
        };
        if self.path.is_empty() {
            return;
        }
        let keys_same = {
            let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            entries.len() == state.known.len() && entries.keys().all(|k| state.known.contains_key(k))
        };
        if !dirty && !self.png_checks.is_dirty() && keys_same {
            return;
        }
        let payload = serde_json::json!({
            "version": MEASURE_VERSION,
            "entries": entries.iter().map(|(k, v)| (k.clone(), v.to_json())).collect::<Map<String, Value>>(),
            "checked": checked,
        });
        let Ok(mut encoded) = serde_json::to_vec(&payload) else { return };
        encoded.push(b'\n');
        let parent = xdg::dirs::dir_path(&self.path);
        if std::fs::create_dir_all(&parent).is_err() {
            return;
        }
        let tmp = format!("{parent}/.measures-{}.tmp", std::process::id());
        if std::fs::write(&tmp, &encoded).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
        if std::fs::rename(&tmp, &self.path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
        {
            let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            state.dirty = false;
        }
        for retired in ["tones.json", "ink.json"] {
            let _ = std::fs::remove_file(xdg::dirs::join_path(&[&parent, retired]));
        }
    }

    /// Measures the Ink summary of one disk icon without caching.
    pub fn vendor_ink(path: &str) -> Option<Ink> {
        let measures = Self::new(None, None, &["tones", "ink"]);
        measures.ink(&SourceFile { disk_path: Some(path.into()), ..Default::default() }, None)
    }

    /// The guessed one-colour glyph of `doc` drawn at `size`.
    pub fn glyph_guess(&self, sf: &SourceFile, doc: &Document, size: f64) -> Result<GlyphGuess> {
        let resolved = match &sf.disk_path {
            Some(path) => Self::keyed_disk(path.to_str().ok_or_else(|| DuxError::skip("unreadable"))?),
            None => self.keyed_src(sf),
        };
        let key = resolved.map(|resolved| format!("glyph-{}:{}\n{}", legibility_key(), size, resolved.key));
        if let Some(key) = &key {
            let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let entry = Self::cached(&state, key);
            if let Some(glyph) = entry.glyph.clone() {
                state.used.insert(key.clone(), entry);
                return Ok(glyph);
            }
        }
        let (stage, row) = svg::svg_tint(doc)?;
        let guess = GlyphGuess { stage: stage.to_string(), row, readable: legible(svg_glyph_legibility(doc, row, size)) };
        if let Some(key) = key {
            let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            state.used.insert(key, MeasureEntry { glyph: Some(guess.clone()), ..Default::default() });
            state.dirty = true;
        }
        Ok(guess)
    }

    /// Reads the supplied PNG once and measures it as a luminance mask.
    pub fn cutout_mask(&self, path: &str) -> Option<svg::CutoutMask> {
        if !Path::new(path).is_absolute() {
            return None;
        }
        let path = xdg::real_path(path);
        let state = xdg::file_state(Path::new(&path));
        if state == "-" {
            return None;
        }
        let data = raster::read_source(Path::new(&path)).ok()?;
        let (w, h) = self.png_checks.check(&data).ok()?;
        if !self.cutout_readable(&path, &state, &data) {
            return None;
        }
        Some(svg::CutoutMask::new(&data, w, h))
    }

    fn cutout_readable(&self, path: &str, state: &str, data: &[u8]) -> bool {
        let key = format!("cutout-{}:{path}\n{state}", legibility_key());
        // A source replaced during the read must not use or store a decision for the old file.
        let cacheable = xdg::file_state(Path::new(path)) == state;
        if cacheable {
            let mut locked = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let entry = Self::cached(&locked, &key);
            if let Some(readable) = entry.cutout_readable {
                locked.used.insert(key, entry);
                return readable;
            }
        }
        let readable = match raster::decode_raster(data) {
            Ok(r) => cutout_raster_legibility(&r).readable(),
            Err(_) => true,
        };
        if cacheable {
            let mut locked = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            locked.used.insert(key, MeasureEntry { cutout_readable: Some(readable), ..Default::default() });
            locked.dirty = true;
        }
        readable
    }
}

/// A glyph that could not be measured is kept, as before the check existed.
fn legible(l: Option<ink::Legibility>) -> bool {
    l.is_none_or(|l| l.readable())
}

/// Measures `doc` drawn as a glyph at `size` through the alpha row
/// [`color::glyph_wrap`] applies.
fn svg_glyph_legibility(doc: &Document, alpha_row: [f64; 5], size: f64) -> Option<ink::Legibility> {
    let scale = svg::glyph_scale_of(doc, size).ok()?;
    let grid = svg::svg_grid(doc).ok()?;
    if !grid.reliable {
        return None;
    }
    let mut alpha = Vec::with_capacity(grid.alpha.len());
    for (i, a) in grid.alpha.iter().enumerate() {
        if *a <= 0.0 || alpha_row == color::SOLID_ALPHA {
            alpha.push(*a);
            continue;
        }
        let c = grid.color(i);
        let v = alpha_row[0] * c[0] + alpha_row[1] * c[1] + alpha_row[2] * c[2] + alpha_row[3] * a + alpha_row[4];
        alpha.push(a * v.clamp(0.0, 1.0));
    }
    Some(ink::measure_legibility(&alpha, grid.n, ink::LEGIBLE_DOCK * scale))
}

/// The legibility of a cutout raster drawn as a glyph.
pub fn cutout_raster_legibility(r: &Raster) -> ink::Legibility {
    let grid = raster::raster_grid(r);
    let mut alpha = Vec::with_capacity(grid.alpha.len());
    for (i, a) in grid.alpha.iter().enumerate() {
        if *a > 0.0 {
            let c = grid.color(i);
            alpha.push(a * (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).clamp(0.0, 1.0));
        } else {
            alpha.push(0.0);
        }
    }
    let span = ink::LEGIBLE_DOCK * color::GLYPH_SIZE / (1.0 - 2.0 * color::CUTOUT_MARGIN);
    ink::measure_legibility(&alpha, grid.n, span)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_entries_round_trip_through_json() {
        let entry = MeasureEntry { has_tones: true, tones: Some([10.0, 20.0, 30.0]), bleed: true, has_ink: true, ..Default::default() };
        let back = MeasureEntry::from_json(&entry.to_json());
        assert!(back.has_tones && back.tones == entry.tones && back.bleed);
        assert!(back.has_ink && back.ink.is_none(), "a null measurement keeps its flag");

        let null = serde_json::json!({"tones": null, "small": 12});
        let parsed = MeasureEntry::from_json(&null);
        assert!(parsed.has_tones && parsed.tones.is_none());
        assert!(!parsed.has_small, "a value of the wrong type drops the flag");

        let glyph = serde_json::json!({"glyph": {"stage": "solid", "row": [0, 0, 0, 1, 0], "readable": true}});
        assert_eq!(MeasureEntry::from_json(&glyph).glyph.unwrap().stage, "solid");
        let tinted = serde_json::json!({"glyph": {"stage": "tinted", "row": [0, 0, 0, 1, 0], "readable": true}});
        assert!(MeasureEntry::from_json(&tinted).glyph.is_none(), "only guessed stages are kept");
    }

    #[test]
    fn png_checks_cache_hits_and_misses() {
        let checks = PngChecks::new();
        let pixels = [0u8, 0, 0, 255, 255, 255, 255, 255];
        let png = raster::encode_png(2, 1, &pixels).unwrap();
        assert_eq!(checks.check(&png).unwrap(), (2, 1));
        assert!(checks.is_dirty());
        assert_eq!(checks.check(&png).unwrap(), (2, 1), "second check is a cache hit");
        assert_eq!(checks.dump(true).len(), 1);
        assert!(checks.check(b"not a png").is_err());
        let checks = PngChecks::new();
        checks.restore(&serde_json::json!({"abc": "bad-png", "def": [32, 32]}).as_object().unwrap().clone());
        assert_eq!(checks.dump(false).len(), 2);
    }
}
